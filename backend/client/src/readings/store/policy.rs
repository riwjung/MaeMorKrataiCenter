use super::{
    sql::{one, MAX_INTEGER},
    CatalogRevision, CatalogText, PolicyAuthority, PolicyIdentity, PolicyRecord, PolicySwitch,
    PolicySwitchResult, SqlReadingStore, SqlStatement, StoreError,
};
use async_trait::async_trait;
use backend_engine_a::knowledge::{Category, ContextKey, Intent};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAX_MATERIAL: usize = 65_536;
const MAX_CATALOG_JSON: usize = 131_072;

const LOAD: &str = "
    SELECT json_object('version', v.version, 'generation', a.generation,
                       'digest', v.digest, 'material', v.material,
                       'catalog', a.catalog_json) AS row_json
    FROM reading_policy_activations a JOIN reading_policy_versions v USING (version)
    ORDER BY a.generation DESC LIMIT 1";

const INSERT_VERSION: &str = "
    INSERT INTO reading_policy_versions (version, digest, material)
    SELECT ?1, ?2, ?3
    WHERE COALESCE((SELECT MAX(generation) FROM reading_policy_activations), 0) = CAST(?4 AS INTEGER)
    ON CONFLICT(version) DO NOTHING";

const ACTIVATE: &str = "
    INSERT INTO reading_policy_activations (generation, version, catalog_json)
    SELECT CAST(?5 AS INTEGER), v.version, ?6
    FROM reading_policy_versions v
    WHERE v.version = ?1 AND v.digest = ?2 AND v.material = ?3
      AND COALESCE((SELECT MAX(generation) FROM reading_policy_activations), 0) = CAST(?4 AS INTEGER)";

const APPLIED: &str = "SELECT CAST(changes() AS TEXT) AS row_json";

#[derive(Deserialize)]
struct AuthorityRow {
    version: String,
    generation: u64,
    digest: String,
    material: String,
    catalog: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRevision {
    revision: u64,
    text_digest: Option<String>,
    category: Option<Category>,
    intent: Option<Intent>,
}

pub(super) fn protected_digest(value: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(value)
}

pub(super) fn parse_digest(value: &str) -> Result<[u8; 32], StoreError> {
    if value.len() != 43 {
        return Err(StoreError::Corrupt);
    }
    URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|_| StoreError::Corrupt)?
        .try_into()
        .map_err(|_| StoreError::Corrupt)
}

pub(super) fn valid_key(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn indexed(entries: &[CatalogRevision]) -> Result<BTreeMap<&str, &CatalogRevision>, StoreError> {
    let mut index = BTreeMap::new();
    for entry in entries {
        if !valid_key(&entry.suggestion_id)
            || !(1..=MAX_INTEGER).contains(&entry.text_revision)
            || index.insert(entry.suggestion_id.as_str(), entry).is_some()
        {
            return Err(StoreError::InvalidInput);
        }
    }
    Ok(index)
}

fn encode_catalog(
    previous: &[CatalogRevision],
    next: &[CatalogRevision],
) -> Result<String, StoreError> {
    let old = indexed(previous)?;
    let next = indexed(next)?;
    if old.keys().any(|id| !next.contains_key(id)) {
        return Err(StoreError::InvalidInput);
    }
    let mut wire = BTreeMap::new();
    for (id, entry) in next {
        let new_digest = entry.current.as_ref().map(|text| text.text_digest);
        let expected_revision = match old.get(id) {
            Some(before) => {
                before.text_revision
                    + u64::from(before.current.as_ref().map(|text| text.text_digest) != new_digest)
            }
            None if entry.current.is_some() => 1,
            None => return Err(StoreError::InvalidInput),
        };
        if entry.text_revision != expected_revision {
            return Err(StoreError::InvalidInput);
        }
        let pair = entry.current.as_ref().map(|text| text.configured_pair);
        wire.insert(
            id,
            WireRevision {
                revision: entry.text_revision,
                text_digest: new_digest.as_ref().map(protected_digest),
                category: pair.map(|key| key.category),
                intent: pair.map(|key| key.intent),
            },
        );
    }
    let encoded = serde_json::to_string(&wire).map_err(|_| StoreError::InvalidInput)?;
    if encoded.len() > MAX_CATALOG_JSON {
        return Err(StoreError::InvalidInput);
    }
    Ok(encoded)
}

fn decode_catalog(encoded: &str) -> Result<Vec<CatalogRevision>, StoreError> {
    if encoded.len() > MAX_CATALOG_JSON {
        return Err(StoreError::Corrupt);
    }
    let wire: BTreeMap<String, WireRevision> =
        serde_json::from_str(encoded).map_err(|_| StoreError::Corrupt)?;
    let entries = wire
        .into_iter()
        .map(|(suggestion_id, wire)| {
            let current = match (wire.text_digest, wire.category, wire.intent) {
                (Some(digest), Some(category), Some(intent)) => Some(CatalogText {
                    text_digest: parse_digest(&digest)?,
                    configured_pair: ContextKey { category, intent },
                }),
                (None, None, None) => None,
                _ => return Err(StoreError::Corrupt),
            };
            Ok(CatalogRevision {
                suggestion_id,
                text_revision: wire.revision,
                current,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    indexed(&entries).map_err(|_| StoreError::Corrupt)?;
    Ok(entries)
}

impl SqlReadingStore {
    async fn load_authority(
        &self,
    ) -> Result<Option<(PolicyRecord, Vec<CatalogRevision>)>, StoreError> {
        let row = one(self
            .query::<AuthorityRow>(SqlStatement::new(LOAD, []))
            .await?)?;
        row.map(|row| {
            let material = URL_SAFE_NO_PAD
                .decode(&row.material)
                .map_err(|_| StoreError::Corrupt)?;
            let digest = parse_digest(&row.digest)?;
            if !valid_key(&row.version)
                || !(1..=MAX_INTEGER).contains(&row.generation)
                || !(1..=MAX_MATERIAL).contains(&material.len())
                || Sha256::digest(&material)[..] != digest
            {
                return Err(StoreError::Corrupt);
            }
            let record = PolicyRecord {
                identity: PolicyIdentity {
                    version: row.version,
                    generation: row.generation,
                    digest,
                },
                material,
            };
            Ok((record, decode_catalog(&row.catalog)?))
        })
        .transpose()
    }

    pub async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
        Ok(self.load_authority().await?.map(|(record, _)| record))
    }

    pub async fn load_catalog(
        &self,
        policy: &PolicyIdentity,
    ) -> Result<Option<Vec<CatalogRevision>>, StoreError> {
        Ok(self
            .load_authority()
            .await?
            .and_then(|(record, catalog)| (record.identity == *policy).then_some(catalog)))
    }
}

#[async_trait]
impl PolicyAuthority for SqlReadingStore {
    async fn switch_policy(&self, input: PolicySwitch) -> Result<PolicySwitchResult, StoreError> {
        let previous = self.load_authority().await?;
        let identity = previous.as_ref().map(|(record, _)| &record.identity);
        if identity != input.expected.as_ref() {
            return Ok(PolicySwitchResult::Conflict);
        }
        let prior = identity.map_or(0, |policy| policy.generation);
        let generation = prior + 1;
        if generation > MAX_INTEGER
            || !valid_key(&input.version)
            || !(1..=MAX_MATERIAL).contains(&input.material.len())
        {
            return Err(StoreError::InvalidInput);
        }
        let catalog = encode_catalog(
            previous
                .as_ref()
                .map_or(&[], |(_, catalog)| catalog.as_slice()),
            &input.catalog,
        )?;
        let digest = Sha256::digest(&input.material).into();
        let material = URL_SAFE_NO_PAD.encode(&input.material);
        let mut sets = self
            .run(vec![
                SqlStatement::new(
                    INSERT_VERSION,
                    [
                        input.version.as_str().into(),
                        protected_digest(&digest).into(),
                        material.as_str().into(),
                        prior.into(),
                    ],
                ),
                SqlStatement::new(
                    ACTIVATE,
                    [
                        input.version.as_str().into(),
                        protected_digest(&digest).into(),
                        material.into(),
                        prior.into(),
                        generation.into(),
                        catalog.into(),
                    ],
                ),
                SqlStatement::new(APPLIED, []),
            ])
            .await?;
        match sets.pop().ok_or(StoreError::Corrupt)?.as_slice() {
            [applied] if applied == "1" => Ok(PolicySwitchResult::Applied(PolicyIdentity {
                version: input.version,
                generation,
                digest,
            })),
            [applied] if applied == "0" => Ok(PolicySwitchResult::Conflict),
            _ => Err(StoreError::Corrupt),
        }
    }
}
