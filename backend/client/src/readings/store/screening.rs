use super::{
    policy::{parse_digest, protected_digest, valid_key},
    release::{decode_hex_digest, hex_digest},
    saved::{encode, encode_stage, parse_saved, saved, trace_json, valid_baseline, BY_INTAKE},
    sql::{decode, one},
    ActiveRelease, AuthorizedReading, Clearance, Confirmation, IntakeId, IssuedScreening,
    NewScreening, PolicyIdentity, ReadingId, RefreshResult, ReleaseIdentity, ScreenedSource,
    SessionBearer, SessionProof, SqlParameter, SqlReadingStore, SqlStatement, StartCommit,
    StartWrite, StoreError, SCREENING_TTL_SECS,
};
use backend_engine_a::knowledge::{Category, ContextKey, Intent, ReleaseId};
use serde::{Deserialize, Serialize};

macro_rules! now {
    () => {
        "COALESCE(CAST(?10 AS INTEGER), unixepoch())"
    };
}

macro_rules! current_policy {
    () => {
        "EXISTS (
           SELECT 1 FROM reading_policy_activations a JOIN reading_policy_versions v USING(version)
           WHERE a.generation = CAST(?4 AS INTEGER)
             AND a.generation = (SELECT MAX(generation) FROM reading_policy_activations)
             AND a.version = ?5 AND v.digest = ?6
             AND (json_extract(?3, '$.kind') = 'typed' OR EXISTS (
                 SELECT 1 FROM json_each(a.catalog_json) c
                 WHERE c.key = json_extract(?3, '$.suggestion_id')
                   AND json_extract(c.value, '$.revision') = json_extract(?3, '$.text_revision')
                   AND json_extract(c.value, '$.text_digest') = json_extract(?3, '$.text_digest')
                   AND json_extract(c.value, '$.category') = json_extract(?3, '$.category')
                   AND json_extract(c.value, '$.intent') = json_extract(?3, '$.intent')
             ))
        )"
    };
}

macro_rules! current_release {
    () => {
        "EXISTS (
           SELECT 1 FROM knowledge_active a JOIN knowledge_releases r USING(release_id)
           WHERE a.singleton = 1 AND a.release_id = ?7 AND a.generation = CAST(?8 AS INTEGER)
             AND r.state = 'published' AND hex(r.payload_digest) = ?9
        )"
    };
}

macro_rules! same_clearance {
    () => {
        "c.policy_generation = CAST(?4 AS INTEGER) AND c.source_json = ?3"
    };
}

const ISSUE: &str = concat!(
    "INSERT INTO reading_clearances
        (intake_id, verifier, source_json, policy_generation, release_id, release_generation,
         release_digest, completed_at, expires_at)
     SELECT ?1, ?2, ?3, CAST(?4 AS INTEGER), ?7, CAST(?8 AS INTEGER), ?9,
            CAST(?11 AS INTEGER), CAST(?11 AS INTEGER) + 600
     WHERE ",
    current_policy!(),
    " AND ",
    current_release!(),
    " AND CAST(?11 AS INTEGER) <= ",
    now!(),
    " AND CAST(?11 AS INTEGER) + 600 > ",
    now!()
);

const ISSUE_PROBE: &str = concat!(
    "SELECT json_object('applied', changes(), 'policy_current', ",
    current_policy!(),
    ", 'release_current', ",
    current_release!(),
    ", 'live', (CAST(?11 AS INTEGER) <= ",
    now!(),
    " AND CAST(?11 AS INTEGER) + 600 > ",
    now!(),
    ")) AS row_json WHERE ?1 IS NOT NULL AND ?2 IS NOT NULL",
);

const CLEARANCE: &str = "
    SELECT json_object('verifier', c.verifier, 'source', c.source_json, 'policy_version', a.version,
                       'policy_generation', c.policy_generation, 'policy_digest', v.digest,
                       'release_id', c.release_id, 'release_generation', c.release_generation,
                       'release_digest', c.release_digest, 'completed_at', c.completed_at,
                       'expires_at', c.expires_at, 'now', COALESCE(CAST(?2 AS INTEGER), unixepoch())) AS row_json
    FROM reading_clearances c JOIN reading_policy_activations a ON a.generation = c.policy_generation
    JOIN reading_policy_versions v USING(version)
    WHERE c.intake_id = ?1";

const REFRESH: &str = concat!(
    "UPDATE reading_clearances AS c
     SET release_id = ?7, release_generation = CAST(?8 AS INTEGER), release_digest = ?9
     WHERE c.intake_id = ?1 AND c.verifier = ?2 AND ",
    same_clearance!(),
    " AND c.expires_at > ",
    now!(),
    " AND c.release_generation = CAST(?11 AS INTEGER)
     AND c.release_generation <= CAST(?8 AS INTEGER)
     AND (c.release_generation < CAST(?8 AS INTEGER) OR (c.release_id = ?7 AND c.release_digest = ?9))
     AND ",
    current_policy!(),
    " AND ",
    current_release!()
);

const START: &str = concat!(
    "INSERT INTO reading_sessions (reading_id, intake_id, verifier, release_id,
        selection_json, baseline_json, started_at, expires_at)
     SELECT ?12, c.intake_id, c.verifier, ?7, ?13, ?14, ",
    now!(),
    ", ",
    now!(),
    " + 2592000
     FROM reading_clearances c
     WHERE c.intake_id = ?1 AND c.verifier = ?2 AND ",
    same_clearance!(),
    " AND c.expires_at > ",
    now!(),
    "
      AND c.release_generation = CAST(?11 AS INTEGER) AND c.release_generation = CAST(?8 AS INTEGER)
      AND c.release_id = ?7 AND c.release_digest = ?9 AND ",
    current_policy!(),
    " AND ",
    current_release!()
);

const START_TRACE: &str = "
    INSERT INTO reading_traces (reading_id, stage, trace_json)
    SELECT ?1, 1, ?2 WHERE changes() = 1";

const CONSUME: &str = "DELETE FROM reading_clearances WHERE intake_id = ?1 AND changes() = 1";

const APPLIED: &str = "SELECT CAST(changes() AS TEXT) AS row_json";

const UNAPPLIED: &str = concat!(
    "SELECT CASE
       WHEN c.expires_at <= ",
    now!(),
    " OR NOT (",
    same_clearance!(),
    ") OR NOT (",
    current_policy!(),
    ") THEN '\"screening_stale\"'
       WHEN c.release_generation <> CAST(?11 AS INTEGER) OR NOT (",
    current_release!(),
    ") THEN '\"release_stale\"'
       ELSE '\"unapplied\"' END AS row_json
     FROM reading_clearances c WHERE c.intake_id = ?1 AND c.verifier = ?2"
);

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum WireSource {
    Typed,
    Predefined {
        suggestion_id: String,
        text_revision: u64,
        text_digest: String,
        category: Category,
        intent: Intent,
    },
}

fn source_json(source: &ScreenedSource) -> Result<String, StoreError> {
    let wire = match source {
        ScreenedSource::Typed => WireSource::Typed,
        ScreenedSource::Predefined {
            suggestion_id,
            text_revision,
            text_digest,
            configured_pair,
        } if valid_key(suggestion_id) && (1..=super::sql::MAX_INTEGER).contains(text_revision) => {
            WireSource::Predefined {
                suggestion_id: suggestion_id.clone(),
                text_revision: *text_revision,
                text_digest: protected_digest(text_digest),
                category: configured_pair.category,
                intent: configured_pair.intent,
            }
        }
        ScreenedSource::Predefined { .. } => return Err(StoreError::InvalidInput),
    };
    encode(&wire)
}

fn parse_source(value: &str) -> Result<ScreenedSource, StoreError> {
    match parse_saved::<WireSource>(value)? {
        WireSource::Typed => Ok(ScreenedSource::Typed),
        WireSource::Predefined {
            suggestion_id,
            text_revision,
            text_digest,
            category,
            intent,
        } => Ok(ScreenedSource::Predefined {
            suggestion_id,
            text_revision,
            text_digest: parse_digest(&text_digest)?,
            configured_pair: ContextKey { category, intent },
        }),
    }
}

#[derive(Deserialize)]
struct ClearanceRow {
    verifier: String,
    source: String,
    policy_version: String,
    policy_generation: u64,
    policy_digest: String,
    release_id: ReleaseId,
    release_generation: u64,
    release_digest: String,
    completed_at: u64,
    expires_at: u64,
    now: u64,
}

#[derive(Deserialize)]
struct IssueProbe {
    applied: u8,
    policy_current: u8,
    release_current: u8,
    live: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Rejected {
    ScreeningStale,
    ReleaseStale,
    Unapplied,
}

enum Authenticated {
    Pending {
        clearance: Box<Clearance>,
        verifier: String,
    },
    ExpiredPending,
    Committed(Box<AuthorizedReading>),
    Inaccessible,
}

fn guarded_params(
    id: &IntakeId,
    verifier: &str,
    source: String,
    policy: &PolicyIdentity,
    active: &ReleaseIdentity,
    now: SqlParameter,
    transition: u64,
) -> Vec<SqlParameter> {
    vec![
        id.as_str().into(),
        verifier.into(),
        source.into(),
        policy.generation.into(),
        policy.version.as_str().into(),
        protected_digest(&policy.digest).into(),
        active.id.as_str().into(),
        active.generation.into(),
        hex_digest(&active.digest).into(),
        now,
        transition.into(),
    ]
}

fn applied(rows: Vec<String>) -> Result<bool, StoreError> {
    match rows.as_slice() {
        [value] if value == "1" => Ok(true),
        [value] if value == "0" => Ok(false),
        _ => Err(StoreError::Corrupt),
    }
}

fn replay(reading: AuthorizedReading, selection: &super::Selection) -> StartCommit {
    if reading.selection == *selection {
        StartCommit::Existing(Box::new(reading))
    } else {
        StartCommit::ChangedSelection
    }
}

impl SqlReadingStore {
    fn saved_by_intake(&self, id: &IntakeId, proof: &SessionProof) -> SqlStatement {
        SqlStatement::new(
            BY_INTAKE,
            [
                id.as_str().into(),
                self.now(),
                protected_digest(&proof.verifier(id)).into(),
            ],
        )
    }

    pub async fn issue_screening(
        &self,
        input: NewScreening,
    ) -> Result<IssuedScreening, StoreError> {
        let expires_at = input
            .completed_at
            .checked_add(SCREENING_TTL_SECS)
            .ok_or(StoreError::InvalidInput)?;
        let id = IntakeId::generate(self.entropy.as_ref())?;
        let bearer = SessionBearer::generate(self.entropy.as_ref())?;
        let verifier = protected_digest(&bearer.proof().verifier(&id));
        let params = guarded_params(
            &id,
            &verifier,
            source_json(&input.source)?,
            &input.policy,
            &input.presented_release,
            self.now(),
            input.completed_at,
        );
        let sets = self
            .run(vec![
                SqlStatement::new(ISSUE, params.clone()),
                SqlStatement::new(ISSUE_PROBE, params),
            ])
            .await?;
        let [_, probe]: [Vec<String>; 2] = sets.try_into().map_err(|_| StoreError::Corrupt)?;
        let state = one(decode::<IssueProbe>(probe)?)?.ok_or(StoreError::Corrupt)?;
        match (
            state.applied,
            state.policy_current,
            state.release_current,
            state.live,
        ) {
            (1, _, _, _) => Ok(IssuedScreening {
                intake_id: id,
                bearer,
                expires_at,
            }),
            (0, 0, _, _) | (0, _, _, 0) => Err(StoreError::ScreeningStale),
            (0, _, 0, _) => Err(StoreError::ReleaseChanged),
            _ => Err(StoreError::Corrupt),
        }
    }

    async fn authenticate_confirmation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
    ) -> Result<Authenticated, StoreError> {
        let sets = self
            .run(vec![
                self.saved_by_intake(id, proof),
                SqlStatement::new(CLEARANCE, [id.as_str().into(), self.now()]),
            ])
            .await?;
        let [committed, clear]: [Vec<String>; 2] =
            sets.try_into().map_err(|_| StoreError::Corrupt)?;
        if let Some(reading) = saved(committed, proof)? {
            return Ok(Authenticated::Committed(Box::new(reading.reading)));
        }
        let Some(row) = one(decode::<ClearanceRow>(clear)?)? else {
            return Ok(Authenticated::Inaccessible);
        };
        if !proof.matches(id, &parse_digest(&row.verifier)?) {
            return Ok(Authenticated::Inaccessible);
        }
        if row.expires_at <= row.now {
            return Ok(Authenticated::ExpiredPending);
        }
        let clearance = Clearance {
            intake_id: id.clone(),
            source: parse_source(&row.source)?,
            policy: PolicyIdentity {
                version: row.policy_version,
                generation: row.policy_generation,
                digest: parse_digest(&row.policy_digest)?,
            },
            presented_release: ReleaseIdentity {
                id: row.release_id,
                generation: row.release_generation,
                digest: decode_hex_digest(&row.release_digest)?,
            },
            completed_at: row.completed_at,
            expires_at: row.expires_at,
        };
        Ok(Authenticated::Pending {
            clearance: Box::new(clearance),
            verifier: row.verifier,
        })
    }

    pub async fn load_confirmation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
    ) -> Result<Confirmation, StoreError> {
        Ok(match self.authenticate_confirmation(id, proof).await? {
            Authenticated::Pending { clearance, .. } => Confirmation::Pending(clearance),
            Authenticated::ExpiredPending => Confirmation::ExpiredPending,
            Authenticated::Committed(reading) => Confirmation::Committed(reading),
            Authenticated::Inaccessible => Confirmation::Inaccessible,
        })
    }

    pub async fn refresh_presentation(
        &self,
        id: &IntakeId,
        proof: &SessionProof,
        policy: &PolicyIdentity,
        from_generation: u64,
        active_release: &ActiveRelease,
    ) -> Result<RefreshResult, StoreError> {
        let (clearance, verifier) = match self.authenticate_confirmation(id, proof).await? {
            Authenticated::Pending {
                clearance,
                verifier,
            } => (clearance, verifier),
            Authenticated::Committed(reading) => return Ok(RefreshResult::Committed(reading)),
            Authenticated::ExpiredPending => return Ok(RefreshResult::ScreeningStale),
            Authenticated::Inaccessible => return Ok(RefreshResult::Inaccessible),
        };
        let params = guarded_params(
            id,
            &verifier,
            source_json(&clearance.source)?,
            policy,
            &active_release.identity(),
            self.now(),
            from_generation,
        );
        let sets = self
            .run(vec![
                SqlStatement::new(REFRESH, params.clone()),
                SqlStatement::new(APPLIED, []),
                self.saved_by_intake(id, proof),
                SqlStatement::new(UNAPPLIED, params),
            ])
            .await?;
        let [_, changed, winner, denied]: [Vec<String>; 4] =
            sets.try_into().map_err(|_| StoreError::Corrupt)?;
        if let Some(reading) = saved(winner, proof)? {
            return Ok(RefreshResult::Committed(Box::new(reading.reading)));
        }
        if applied(changed)? {
            return Ok(RefreshResult::Refreshed);
        }
        Ok(match one(decode::<Rejected>(denied)?)? {
            Some(Rejected::ScreeningStale) => RefreshResult::ScreeningStale,
            Some(Rejected::ReleaseStale | Rejected::Unapplied) => RefreshResult::ReleaseStale,
            None => RefreshResult::Inaccessible,
        })
    }

    pub async fn commit_start(&self, input: StartWrite) -> Result<StartCommit, StoreError> {
        let id = &input.intake_id;
        let proof = &input.proof;
        let (clearance, verifier) = match self.authenticate_confirmation(id, &input.proof).await? {
            Authenticated::Pending {
                clearance,
                verifier,
            } => (clearance, verifier),
            Authenticated::Committed(reading) => return Ok(replay(*reading, &input.selection)),
            Authenticated::ExpiredPending => return Ok(StartCommit::ScreeningStale),
            Authenticated::Inaccessible => return Ok(StartCommit::Inaccessible),
        };
        if clearance.source != input.source || clearance.policy != input.policy {
            return Ok(StartCommit::ScreeningStale);
        }
        if !input.selection.is_normalized()
            || !valid_baseline(&input.baseline)
            || matches!(&input.source, ScreenedSource::Predefined { configured_pair, .. }
                    if *configured_pair != input.selection.context_key())
        {
            return Err(StoreError::InvalidInput);
        }
        let guard = guarded_params(
            id,
            &verifier,
            source_json(&input.source)?,
            &input.policy,
            &input.expected_release,
            self.now(),
            clearance.presented_release.generation,
        );
        let reading_id = ReadingId::generate(self.entropy.as_ref())?;
        let trace = trace_json(&input.trace, &input.baseline.cards, &input.selection)?;
        let (manifest, parts) = encode_stage(&input.baseline, &reading_id, 1)?;
        let mut params = guard.clone();
        params.extend([
            reading_id.as_str().into(),
            encode(&input.selection)?.into(),
            manifest.into(),
        ]);
        let mut statements = vec![SqlStatement::new(START, params)];
        statements.extend(parts);
        let tail = statements.len();
        statements.extend([
            SqlStatement::new(START_TRACE, [reading_id.as_str().into(), trace.into()]),
            SqlStatement::new(CONSUME, [id.as_str().into()]),
            SqlStatement::new(APPLIED, []),
            self.saved_by_intake(id, proof),
            SqlStatement::new(UNAPPLIED, guard),
        ]);
        let mut sets = self.run(statements).await?;
        let [_, _, changed, winner, denied]: [Vec<String>; 5] = sets
            .split_off(tail)
            .try_into()
            .map_err(|_| StoreError::Corrupt)?;
        let committed = saved(winner, proof)?.map(|row| row.reading);
        if applied(changed)? {
            let reading = committed
                .filter(|reading| reading.id == reading_id)
                .ok_or(StoreError::Corrupt)?;
            return Ok(StartCommit::Created(Box::new(reading)));
        }
        if let Some(reading) = committed {
            return Ok(replay(reading, &input.selection));
        }
        Ok(match one(decode::<Rejected>(denied)?)? {
            Some(Rejected::ScreeningStale) => StartCommit::ScreeningStale,
            Some(Rejected::ReleaseStale | Rejected::Unapplied) => StartCommit::ReleaseStale,
            None => StartCommit::Inaccessible,
        })
    }
}
