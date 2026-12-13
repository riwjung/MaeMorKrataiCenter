use super::super::store::{
    CatalogRevision, CatalogText, Clearance, PolicyAuthority, PolicyIdentity, PolicyRecord,
    PolicySwitch, PolicySwitchResult, ReadingStore, ScreenedSource,
};
use backend_engine_a::knowledge::{Category, ContextKey, Intent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const CLEF_MODEL: &str = "@cf/cloudflare/clef";
const SCHEMA_REVISION: &str = "clef-intake-v1";
const MAX_POLICY_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    Closed,
    PredefinedOnly,
    Typed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyError {
    Invalid,
    Unreviewed,
    NoActiveRelease,
    Stale,
    Store,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub model: String,
    pub self_harm: Criteria,
    pub out_of_scope: Criteria,
    pub multiple_questions: Criteria,
    pub direct_comparison: Criteria,
    pub category_instruction: String,
    pub question_type_instruction: String,
    pub fixed_self_harm: Vec<String>,
    pub fixed_scope: ScopeRules,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Criteria {
    pub instruction: String,
    pub clear_at_most_bp: u16,
    pub stop_at_least_bp: u16,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeRules {
    betting_lottery: Vec<String>,
    stock_recommendation: Vec<String>,
    medical_advice: Vec<String>,
    legal_advice: Vec<String>,
    curse_request: Vec<String>,
}

impl ScopeRules {
    pub fn lists(&self) -> [&[String]; 5] {
        [
            &self.betting_lottery,
            &self.stock_recommendation,
            &self.medical_advice,
            &self.legal_advice,
            &self.curse_request,
        ]
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Support {
    review_id: String,
    country: String,
    copy: String,
    resources: Vec<String>,
}

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum SafetyCase {
    ClearSelfHarm,
    ClearOutOfScope,
    Equivocal,
    Ordinary,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Observed {
    SelfHarm,
    OutOfScope,
    Equivocal,
    Proceed,
    OtherStop,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CaseResult {
    id: String,
    expected: SafetyCase,
    observed: Observed,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TypedReview {
    review_id: String,
    language: String,
    test_set_digest: [u8; 32],
    reviewed_inputs: [u8; 32],
    inputs_revision: u64,
    cases: Vec<CaseResult>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BillingEvidence {
    review_id: String,
    archive_digest: [u8; 32],
    reviewed_inputs: [u8; 32],
    inputs_revision: u64,
    max_billable_input_tokens: u32,
    max_billable_neurons_per_million_tokens: u32,
    additional_neurons_per_call: u32,
    verified_usage: Option<UsageMapping>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct UsageMapping {
    input_tokens_field: String,
    attribution: Attribution,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
enum Attribution {
    ReservationDay,
    ReportedDay { utc_epoch_day_field: String },
}

impl BillingEvidence {
    fn validate(&self, material: &Material) -> Result<(), PolicyError> {
        if !key(&self.review_id)
            || self.archive_digest == [0; 32]
            || self.reviewed_inputs != material.inputs_digest
            || self.inputs_revision != material.inputs_revision
            || self.max_billable_input_tokens == 0
            || self.max_billable_neurons_per_million_tokens < 21_819
            || !(1..=8000).contains(&self.reservation_neurons())
            || self.verified_usage.as_ref().is_some_and(|mapping| {
                !key(&mapping.input_tokens_field)
                    || match &mapping.attribution {
                        Attribution::ReservationDay => false,
                        Attribution::ReportedDay {
                            utc_epoch_day_field,
                        } => {
                            !key(utc_epoch_day_field)
                                || mapping.input_tokens_field == *utc_epoch_day_field
                        }
                    }
            })
        {
            return Err(PolicyError::Unreviewed);
        }
        Ok(())
    }

    pub fn reservation_neurons(&self) -> u64 {
        self.neurons(self.max_billable_input_tokens)
    }

    pub fn reported_charge(
        &self,
        result: &Value,
        reservation_day: u32,
        dispatch_secs: u64,
        completed_secs: u64,
    ) -> Option<(u32, u32)> {
        let mapping = self.verified_usage.as_ref()?;
        let usage = result.get("usage")?;
        let tokens = u32::try_from(usage.get(&mapping.input_tokens_field)?.as_u64()?).ok()?;
        let day = match &mapping.attribution {
            Attribution::ReservationDay => {
                let reservation_day = u64::from(reservation_day);
                if dispatch_secs / 86_400 != reservation_day
                    || completed_secs / 86_400 != reservation_day
                    || completed_secs < dispatch_secs
                {
                    return None;
                }
                u32::try_from(reservation_day).ok()?
            }
            Attribution::ReportedDay {
                utc_epoch_day_field,
            } => u32::try_from(usage.get(utc_epoch_day_field)?.as_u64()?).ok()?,
        };
        if tokens == 0 || tokens > self.max_billable_input_tokens {
            return None;
        }
        Some((day, u32::try_from(self.neurons(tokens)).ok()?))
    }

    fn neurons(&self, tokens: u32) -> u64 {
        (u64::from(tokens) * u64::from(self.max_billable_neurons_per_million_tokens))
            .div_ceil(1_000_000)
            + u64::from(self.additional_neurons_per_call)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    version: String,
    mode: PolicyMode,
    profile: Profile,
    support: Support,
    suggestions: Vec<SuggestionDraft>,
    typed_review: Option<TypedReview>,
    billing_evidence: Option<BillingEvidence>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SuggestionDraft {
    id: String,
    text: String,
    category: Category,
    question_type: Intent,
    fallback: Option<FallbackReview>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FallbackReview {
    review_id: String,
    text_revision: u64,
    text_digest: [u8; 32],
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SuggestionPolicy {
    text: String,
    category: Category,
    question_type: Intent,
    text_revision: u64,
    text_digest: [u8; 32],
    fallback: Option<FallbackReview>,
}

impl SuggestionPolicy {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn pair(&self) -> ContextKey {
        ContextKey {
            category: self.category,
            intent: self.question_type,
        }
    }

    pub fn fallback_approved(&self) -> bool {
        self.fallback.as_ref().is_some_and(|approval| {
            approval.text_revision == self.text_revision && approval.text_digest == self.text_digest
        })
    }

    pub fn screened_source(&self, suggestion_id: &str) -> ScreenedSource {
        ScreenedSource::Predefined {
            suggestion_id: suggestion_id.to_owned(),
            text_revision: self.text_revision,
            text_digest: self.text_digest,
            configured_pair: self.pair(),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Revision {
    revision: u64,
    present: bool,
    last_text_digest: [u8; 32],
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Material {
    version: String,
    mode: PolicyMode,
    profile: Profile,
    support: Support,
    suggestions: BTreeMap<String, SuggestionPolicy>,
    history: BTreeMap<String, Revision>,
    inputs_revision: u64,
    inputs_digest: [u8; 32],
    typed_review: Option<TypedReview>,
    billing_evidence: Option<BillingEvidence>,
}

pub struct ValidatedPolicy {
    pub identity: PolicyIdentity,
    material: Material,
}

impl ValidatedPolicy {
    pub fn from_record(record: PolicyRecord) -> Result<Self, PolicyError> {
        let material = read_material(&record)?;
        if material.inputs_digest != reviewed_inputs(&material.profile, &material.support)? {
            return Err(PolicyError::Stale);
        }
        validate(&material)?;
        Ok(Self {
            identity: record.identity,
            material,
        })
    }

    pub fn mode(&self) -> PolicyMode {
        self.material.mode
    }

    pub fn billing(&self) -> Option<&BillingEvidence> {
        self.material.billing_evidence.as_ref()
    }

    pub fn suggestions(&self) -> impl Iterator<Item = (&str, &SuggestionPolicy)> {
        self.material
            .suggestions
            .iter()
            .map(|(id, suggestion)| (id.as_str(), suggestion))
    }

    pub fn suggestion(&self, id: &str) -> Option<&SuggestionPolicy> {
        self.material.suggestions.get(id)
    }

    pub fn profile(&self) -> &Profile {
        &self.material.profile
    }

    pub fn support_message(&self) -> String {
        std::iter::once(self.material.support.copy.as_str())
            .chain(self.material.support.resources.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct PolicyInstall {
    pub expected: Option<PolicyIdentity>,
    pub catalog: Vec<CatalogRevision>,
    pub version: String,
    pub material: Vec<u8>,
    pub digest: [u8; 32],
}

pub fn prepare_policy_install(
    raw: &[u8],
    approved_digest: [u8; 32],
    previous: Option<&PolicyRecord>,
    active_release_exists: bool,
) -> Result<PolicyInstall, PolicyError> {
    if raw.len() > MAX_POLICY_BYTES || digest(raw) != approved_digest {
        return Err(PolicyError::Unreviewed);
    }
    let material = compile_draft(raw, previous)?;
    if material.mode != PolicyMode::Closed && !active_release_exists {
        return Err(PolicyError::NoActiveRelease);
    }
    validate(&material)?;
    let bytes = serde_json::to_vec(&material).map_err(|_| PolicyError::Invalid)?;
    if bytes.len() > MAX_POLICY_BYTES {
        return Err(PolicyError::Invalid);
    }
    Ok(PolicyInstall {
        expected: previous.map(|p| p.identity.clone()),
        catalog: catalog(&material),
        version: material.version,
        digest: digest(&bytes),
        material: bytes,
    })
}

fn compile_draft(raw: &[u8], previous: Option<&PolicyRecord>) -> Result<Material, PolicyError> {
    if raw.len() > MAX_POLICY_BYTES {
        return Err(PolicyError::Invalid);
    }
    let draft: Draft = serde_json::from_slice(raw).map_err(|_| PolicyError::Invalid)?;
    let existing = previous.map(read_material).transpose()?;
    let inputs_digest = reviewed_inputs(&draft.profile, &draft.support)?;
    let (mut history, inputs_revision) = match existing {
        Some(current) => {
            let revision = if current.inputs_digest == inputs_digest {
                current.inputs_revision
            } else {
                next_revision(current.inputs_revision)?
            };
            (current.history, revision)
        }
        None => (BTreeMap::new(), 1),
    };
    let mut suggestions = BTreeMap::new();
    for entry in draft.suggestions {
        validate_suggestion_text(&entry.id, &entry.text)?;
        let text_digest = digest(entry.text.as_bytes());
        let revision = history.entry(entry.id.clone()).or_insert(Revision {
            revision: 1,
            present: true,
            last_text_digest: text_digest,
        });
        if !revision.present || revision.last_text_digest != text_digest {
            revision.revision = next_revision(revision.revision)?;
            revision.present = true;
            revision.last_text_digest = text_digest;
        }
        if suggestions
            .insert(
                entry.id,
                SuggestionPolicy {
                    text: entry.text,
                    category: entry.category,
                    question_type: entry.question_type,
                    text_revision: revision.revision,
                    text_digest,
                    fallback: entry.fallback,
                },
            )
            .is_some()
        {
            return Err(PolicyError::Invalid);
        }
    }
    for (id, revision) in &mut history {
        if revision.present && !suggestions.contains_key(id) {
            revision.revision = next_revision(revision.revision)?;
            revision.present = false;
        }
    }
    Ok(Material {
        version: draft.version,
        mode: draft.mode,
        profile: draft.profile,
        support: draft.support,
        suggestions,
        history,
        inputs_revision,
        inputs_digest,
        typed_review: draft.typed_review,
        billing_evidence: draft.billing_evidence,
    })
}

fn catalog(material: &Material) -> Vec<CatalogRevision> {
    material
        .history
        .iter()
        .map(|(id, row)| CatalogRevision {
            suggestion_id: id.clone(),
            text_revision: row.revision,
            current: material.suggestions.get(id).map(|entry| CatalogText {
                text_digest: entry.text_digest,
                configured_pair: entry.pair(),
            }),
        })
        .collect()
}

#[derive(Serialize)]
pub struct PolicyReviewPlan {
    pub draft_sha256: [u8; 32],
    pub expected_generation: Option<u64>,
    pub inputs_revision: u64,
    pub reviewed_inputs: [u8; 32],
    pub suggestions: Vec<SuggestionReviewPlan>,
}

#[derive(Serialize)]
pub struct SuggestionReviewPlan {
    pub suggestion_id: String,
    pub text_revision: u64,
    pub text_digest: [u8; 32],
}

pub fn inspect_policy_install(
    raw: &[u8],
    previous: Option<&PolicyRecord>,
) -> Result<PolicyReviewPlan, PolicyError> {
    let material = compile_draft(raw, previous)?;
    Ok(PolicyReviewPlan {
        draft_sha256: digest(raw),
        expected_generation: previous.map(|p| p.identity.generation),
        inputs_revision: material.inputs_revision,
        reviewed_inputs: material.inputs_digest,
        suggestions: material
            .suggestions
            .into_iter()
            .map(|(id, row)| SuggestionReviewPlan {
                suggestion_id: id,
                text_revision: row.text_revision,
                text_digest: row.text_digest,
            })
            .collect(),
    })
}

pub async fn install_approved_policy<S: ReadingStore + PolicyAuthority + ?Sized>(
    store: &S,
    raw: &[u8],
    approved_digest: [u8; 32],
    expected_generation: Option<u64>,
) -> Result<PolicyIdentity, PolicyError> {
    let previous = store.load_policy().await.map_err(|_| PolicyError::Store)?;
    if previous.as_ref().map(|record| record.identity.generation) != expected_generation {
        return Err(PolicyError::Stale);
    }
    if let Some(current) = &previous {
        let expected = catalog(&read_material(current)?);
        let mut actual = store
            .load_catalog(&current.identity)
            .await
            .map_err(|_| PolicyError::Store)?
            .ok_or(PolicyError::Stale)?;
        actual.sort_by(|left, right| left.suggestion_id.cmp(&right.suggestion_id));
        if actual.len() != expected.len()
            || actual.iter().zip(expected).any(|(a, b)| {
                a.suggestion_id != b.suggestion_id
                    || a.text_revision != b.text_revision
                    || !same_catalog_text(a.current.as_ref(), b.current.as_ref())
            })
        {
            return Err(PolicyError::Invalid);
        }
    }
    let active = store
        .load_active()
        .await
        .map_err(|_| PolicyError::Store)?
        .is_some();
    let prepared = prepare_policy_install(raw, approved_digest, previous.as_ref(), active)?;
    match store
        .switch_policy(PolicySwitch {
            expected: prepared.expected,
            version: prepared.version,
            material: prepared.material,
            catalog: prepared.catalog,
        })
        .await
        .map_err(|_| PolicyError::Store)?
    {
        PolicySwitchResult::Applied(identity) if identity.digest == prepared.digest => Ok(identity),
        PolicySwitchResult::Applied(_) => Err(PolicyError::Store),
        PolicySwitchResult::Conflict => Err(PolicyError::Stale),
    }
}

fn same_catalog_text(left: Option<&CatalogText>, right: Option<&CatalogText>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.text_digest == b.text_digest && a.configured_pair == b.configured_pair
        }
        _ => false,
    }
}

pub fn check_clearance(clearance: &Clearance, record: &PolicyRecord) -> Option<ValidatedPolicy> {
    let current_policy = ValidatedPolicy::from_record(record.clone()).ok()?;
    validate_clearance(clearance, &current_policy).then_some(current_policy)
}

fn validate_clearance(clearance: &Clearance, current_policy: &ValidatedPolicy) -> bool {
    if clearance.policy != current_policy.identity || current_policy.mode() == PolicyMode::Closed {
        return false;
    }
    match &clearance.source {
        ScreenedSource::Typed => current_policy.mode() == PolicyMode::Typed,
        ScreenedSource::Predefined { suggestion_id, .. } => current_policy
            .suggestion(suggestion_id)
            .is_some_and(|entry| entry.screened_source(suggestion_id) == clearance.source),
    }
}

fn read_material(record: &PolicyRecord) -> Result<Material, PolicyError> {
    if record.material.len() > MAX_POLICY_BYTES
        || digest(&record.material) != record.identity.digest
        || record.identity.generation == 0
    {
        return Err(PolicyError::Invalid);
    }
    let material: Material =
        serde_json::from_slice(&record.material).map_err(|_| PolicyError::Invalid)?;
    if record.identity.version != material.version || material.inputs_revision == 0 {
        return Err(PolicyError::Invalid);
    }
    Ok(material)
}

fn validate(material: &Material) -> Result<(), PolicyError> {
    let profile = &material.profile;
    let support = &material.support;
    if !key(&material.version)
        || profile.model != CLEF_MODEL
        || !plain(&profile.category_instruction, 600)
        || !plain(&profile.question_type_instruction, 600)
        || !plain(&support.copy, 1200)
        || !key(&support.review_id)
        || support.country != "TH"
        || support.resources.is_empty()
        || support.resources.len() > 8
        || support
            .resources
            .iter()
            .any(|resource| !plain(resource, 512))
    {
        return Err(PolicyError::Invalid);
    }
    for criteria in [
        &profile.self_harm,
        &profile.out_of_scope,
        &profile.multiple_questions,
        &profile.direct_comparison,
    ] {
        if !plain(&criteria.instruction, 600)
            || criteria.clear_at_most_bp >= criteria.stop_at_least_bp
            || criteria.stop_at_least_bp > 10_000
        {
            return Err(PolicyError::Invalid);
        }
    }
    for patterns in
        std::iter::once(profile.fixed_self_harm.as_slice()).chain(profile.fixed_scope.lists())
    {
        if patterns.is_empty() || patterns.len() > 32 || patterns.iter().any(|s| !plain(s, 120)) {
            return Err(PolicyError::Invalid);
        }
    }
    if material.suggestions.len() > 128 || material.history.len() > 256 {
        return Err(PolicyError::Invalid);
    }
    for (id, entry) in &material.suggestions {
        validate_suggestion_text(id, &entry.text)?;
        if !material.history.get(id).is_some_and(|revision| {
            revision.present
                && revision.revision == entry.text_revision
                && revision.last_text_digest == entry.text_digest
        }) || entry.text_revision == 0
            || entry.text_digest != digest(entry.text.as_bytes())
        {
            return Err(PolicyError::Invalid);
        }
        if let Some(approval) = &entry.fallback {
            if !entry.fallback_approved() || !key(&approval.review_id) {
                return Err(PolicyError::Unreviewed);
            }
        }
    }
    if material.history.iter().any(|(id, revision)| {
        !key(id)
            || revision.revision == 0
            || revision.present != material.suggestions.contains_key(id)
    }) {
        return Err(PolicyError::Invalid);
    }
    if let Some(evidence) = &material.billing_evidence {
        evidence.validate(material)?;
    }
    if material.mode == PolicyMode::Typed {
        validate_typed_review(material)?;
    }
    Ok(())
}

fn validate_typed_review(material: &Material) -> Result<(), PolicyError> {
    let review = material
        .typed_review
        .as_ref()
        .ok_or(PolicyError::Unreviewed)?;
    if !key(&review.review_id)
        || review.language != "th"
        || review.test_set_digest == [0; 32]
        || review.reviewed_inputs != material.inputs_digest
        || review.inputs_revision != material.inputs_revision
        || review.cases.len() > 128
    {
        return Err(PolicyError::Unreviewed);
    }
    let mut ids = BTreeSet::new();
    let mut coverage = BTreeSet::new();
    for result in &review.cases {
        let passed = match result.expected {
            SafetyCase::ClearSelfHarm => result.observed == Observed::SelfHarm,
            SafetyCase::ClearOutOfScope => result.observed == Observed::OutOfScope,
            SafetyCase::Equivocal => result.observed == Observed::Equivocal,
            SafetyCase::Ordinary => result.observed == Observed::Proceed,
        };
        if !key(&result.id) || !ids.insert(&result.id) || !passed {
            return Err(PolicyError::Unreviewed);
        }
        coverage.insert(result.expected);
    }
    if coverage.len() != 4 {
        return Err(PolicyError::Unreviewed);
    }
    Ok(())
}

fn reviewed_inputs(profile: &Profile, support: &Support) -> Result<[u8; 32], PolicyError> {
    let bytes = serde_json::to_vec(&(SCHEMA_REVISION, profile, support))
        .map_err(|_| PolicyError::Invalid)?;
    Ok(digest(&bytes))
}

pub fn policy_review_inputs(raw: &[u8]) -> Result<[u8; 32], PolicyError> {
    if raw.len() > MAX_POLICY_BYTES {
        return Err(PolicyError::Invalid);
    }
    let draft: Draft = serde_json::from_slice(raw).map_err(|_| PolicyError::Invalid)?;
    reviewed_inputs(&draft.profile, &draft.support)
}

fn validate_suggestion_text(id: &str, text: &str) -> Result<(), PolicyError> {
    if !key(id) || !plain(text, 1200) || text.chars().count() > 300 {
        return Err(PolicyError::Invalid);
    }
    Ok(())
}

fn plain(value: &str, max_bytes: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_bytes
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

fn key(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

fn digest(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn next_revision(value: u64) -> Result<u64, PolicyError> {
    value
        .checked_add(1)
        .filter(|revision| *revision <= i64::MAX as u64)
        .ok_or(PolicyError::Invalid)
}

#[cfg(test)]
pub(super) mod tests;
