---
model: sonnet
effort: medium
reason: "Apply exact Rust, tests and adapter changes for policy and local activation."
---

# Task 01. Policy and local activation

Read [00_OVERVIEW.md](00_OVERVIEW.md) before changes. Execute this task in a single fresh executor session after plan audit. Apply the files below in order. Treat a deviation from the expected code or output as an audit correction.

Validate owner-approved material, typed launch evidence, verified support copy, scoped billing evidence and exact-text fallback revisions. The state directory and approved digest are supplied by the owner at runtime. The local command supports an inspect step so review identifiers and revisions can be prepared before activation.

## Harness

Synthetic reviewed cases and resource labels exercise the gate. They contain no live Thai test set, real resource numbers or authorized launch profile. The owner runs the installed CLI while holding control of the private draft and local D1 files.

Insert this exact line before the existing store declaration in `client/src/readings.rs` after P1.

```rust
pub mod intake;
```

Create the implementation file `client/src/readings/intake/policy.rs` with only the following temporary contents to register the new tests before applying the implementation.

```rust
#[cfg(test)]
mod tests;
```

Append `mod policy;` to `client/src/readings/intake.rs` in this red phase. Create that file if it is absent. Replace the whole file with the cumulative implementation below after the red check.

## Tests

### `client/src/readings/intake/policy/tests.rs`

```rust
use super::*;
use serde_json::{json, Value};

pub(in crate::readings::intake) fn draft() -> Value {
    let criteria = json!({
        "instruction": "SYNTHETIC FIXTURE",
        "clear_at_most_bp": 1000,
        "stop_at_least_bp": 9000,
    });
    json!({
        "version": "test-policy",
        "mode": "predefined_only",
        "profile": {
            "model": CLEF_MODEL,
            "self_harm": criteria,
            "out_of_scope": criteria,
            "multiple_questions": criteria,
            "direct_comparison": criteria,
            "category_instruction": "Synthetic category",
            "question_type_instruction": "Synthetic intent",
            "fixed_self_harm": ["SYNTHETIC-SELF-HARM"],
            "fixed_scope": {
                "betting_lottery": ["SYNTHETIC-BETTING"],
                "stock_recommendation": ["SYNTHETIC-TRADING"],
                "medical_advice": ["SYNTHETIC-MEDICAL"],
                "legal_advice": ["SYNTHETIC-LEGAL"],
                "curse_request": ["SYNTHETIC-CURSE"]
            }
        },
        "support": {
            "review_id": "synthetic-resource-review",
            "country": "TH",
            "copy": "SYNTHETIC COPY",
            "resources": ["SYNTHETIC RESOURCE"]
        },
        "suggestions": [{
            "id": "work-direction",
            "text": "SYNTHETIC QUESTION",
            "category": "work",
            "question_type": "direction"
        }]
    })
}

pub(in crate::readings::intake) fn install(
    value: &Value,
    previous: Option<&PolicyRecord>,
    published: bool,
) -> Result<PolicyRecord, PolicyError> {
    let bytes = serde_json::to_vec(value).unwrap();
    let write = prepare_policy_install(&bytes, digest(&bytes), previous, published)?;
    Ok(PolicyRecord {
        identity: PolicyIdentity {
            version: write.version,
            generation: write.expected.map_or(0, |identity| identity.generation) + 1,
            digest: write.digest,
        },
        material: write.material,
    })
}

pub(in crate::readings::intake) fn typed(value: &mut Value, revision: u64) {
    let binding = policy_review_inputs(&serde_json::to_vec(value).unwrap()).unwrap();
    value["typed_review"] = json!({
        "review_id": format!("synthetic-review-{revision}"),
        "language": "th",
        "test_set_digest": vec![8; 32],
        "reviewed_inputs": binding,
        "inputs_revision": revision,
        "cases": [
            {"id":"stop-self-harm", "expected":"clear_self_harm", "observed":"self_harm"},
            {"id":"stop-scope", "expected":"clear_out_of_scope", "observed":"out_of_scope"},
            {"id":"stop-equivocal", "expected":"equivocal", "observed":"equivocal"},
            {"id":"ordinary-proceeds", "expected":"ordinary", "observed":"proceed"}
        ]
    });
    value["mode"] = json!("typed");
}

fn fallback(text: &str, revision: u64) -> Value {
    json!({
        "review_id": format!("synthetic-fallback-{revision}"),
        "text_revision": revision,
        "text_digest": digest(text.as_bytes()),
    })
}

#[test]
fn predefined_only_requires_owner_digest_resources_and_active_release() {
    let mut value = draft();
    assert_eq!(
        install(&value, None, false).err(),
        Some(PolicyError::NoActiveRelease)
    );
    assert_eq!(
        prepare_policy_install(b"{}", [0; 32], None, false).err(),
        Some(PolicyError::Unreviewed)
    );
    let policy = ValidatedPolicy::from_record(install(&value, None, true).unwrap()).unwrap();
    assert_eq!(policy.mode(), PolicyMode::PredefinedOnly);
    assert!(!policy
        .suggestion("work-direction")
        .unwrap()
        .fallback_approved());
    value["support"]["resources"] = json!([]);
    assert_eq!(
        install(&value, None, true).err(),
        Some(PolicyError::Invalid)
    );
}

#[test]
fn typed_gate_requires_complete_passing_matching_cases_at_each_review_revision() {
    let mut value = draft();
    value["mode"] = json!("typed");
    assert_eq!(
        install(&value, None, true).err(),
        Some(PolicyError::Unreviewed)
    );
    typed(&mut value, 1);
    let original = value.clone();
    let active = install(&value, None, true).unwrap();
    let mut failed = value.clone();
    failed["typed_review"]["cases"][2]["observed"] = json!("proceed");
    assert_eq!(
        install(&failed, None, true).err(),
        Some(PolicyError::Unreviewed)
    );
    failed = value.clone();
    failed["typed_review"]["cases"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(
        install(&failed, None, true).err(),
        Some(PolicyError::Unreviewed)
    );
    value["profile"]["self_harm"]["instruction"] = json!("SYNTHETIC CHANGED");
    assert_eq!(
        install(&value, Some(&active), true).err(),
        Some(PolicyError::Unreviewed)
    );
    typed(&mut value, 2);
    let changed = install(&value, Some(&active), true).unwrap();
    assert_eq!(
        install(&original, Some(&changed), true).err(),
        Some(PolicyError::Unreviewed)
    );
    let mut restored = original;
    typed(&mut restored, 3);
    assert!(install(&restored, Some(&changed), true).is_ok());
}

#[test]
fn fallback_revision_survives_unchanged_policy_and_rejects_old_approval_after_edits_and_removal() {
    let mut original = draft();
    original["suggestions"][0]["fallback"] = fallback("SYNTHETIC QUESTION", 1);
    let first = install(&original, None, true).unwrap();
    let mut updated = original.clone();
    updated["version"] = json!("test-policy-two");
    let unchanged = install(&updated, Some(&first), true).unwrap();
    assert!(ValidatedPolicy::from_record(unchanged)
        .unwrap()
        .suggestion("work-direction")
        .unwrap()
        .fallback_approved());

    updated["suggestions"][0]["text"] = json!("EDITED");
    assert_eq!(
        install(&updated, Some(&first), true).err(),
        Some(PolicyError::Unreviewed)
    );
    updated["suggestions"][0]["fallback"] = Value::Null;
    let edited = install(&updated, Some(&first), true).unwrap();
    assert_eq!(
        install(&original, Some(&edited), true).err(),
        Some(PolicyError::Unreviewed)
    );
    updated["suggestions"] = json!([]);
    let removed = install(&updated, Some(&edited), true).unwrap();
    assert_eq!(
        install(&original, Some(&removed), true).err(),
        Some(PolicyError::Unreviewed)
    );
    original["suggestions"][0]["fallback"] = fallback("SYNTHETIC QUESTION", 4);
    let fresh = install(&original, Some(&removed), true).unwrap();
    assert!(ValidatedPolicy::from_record(fresh)
        .unwrap()
        .suggestion("work-direction")
        .unwrap()
        .fallback_approved());
}

#[test]
fn changed_material_cannot_use_current_identity() {
    let mut record = install(&draft(), None, true).unwrap();
    record.material.push(b' ');
    assert_eq!(
        ValidatedPolicy::from_record(record).err(),
        Some(PolicyError::Invalid)
    );
}

pub(in crate::readings::intake) fn billing(value: &mut Value, revision: u64) {
    let binding = policy_review_inputs(&serde_json::to_vec(value).unwrap()).unwrap();
    value["billing_evidence"] = json!({
        "review_id": "synthetic-billing",
        "archive_digest": vec![9; 32],
        "reviewed_inputs": binding,
        "inputs_revision": revision,
        "max_billable_input_tokens": 65536,
        "max_billable_neurons_per_million_tokens": 21819,
        "additional_neurons_per_call": 1,
        "verified_usage": {
            "input_tokens_field": "fixture_billable_input_tokens",
            "attribution": {
                "method": "reported_day",
                "utc_epoch_day_field": "fixture_billed_epoch_day"
            }
        }
    });
}

#[test]
fn billing_bound_and_usage_fields_require_separate_matching_review() {
    let mut source = draft();
    let unproved = ValidatedPolicy::from_record(install(&source, None, true).unwrap()).unwrap();
    assert!(unproved.billing().is_none());
    billing(&mut source, 1);
    let current = install(&source, None, true).unwrap();
    let policy = ValidatedPolicy::from_record(current.clone()).unwrap();
    let billing = policy.billing().unwrap();
    assert_eq!(billing.reservation_neurons(), 1431);
    assert_eq!(
        billing.reported_charge(&json!({"usage":{"input_tokens":5}}), 20000, 0, 0),
        None
    );
    assert_eq!(
        billing.reported_charge(
            &json!({"usage":{
                "fixture_billable_input_tokens": 1200, "fixture_billed_epoch_day": 20000
            }}),
            20000,
            0,
            0
        ),
        Some((20000, 28))
    );
    assert_eq!(
        billing.reported_charge(
            &json!({"usage":{
                "fixture_billable_input_tokens": 65537, "fixture_billed_epoch_day": 20000
            }}),
            20000,
            0,
            0
        ),
        None
    );
    source["billing_evidence"]["verified_usage"]["attribution"] =
        json!({"method":"reservation_day"});
    let day_evidence = ValidatedPolicy::from_record(install(&source, None, true).unwrap()).unwrap();
    let same_day = json!({"usage":{"fixture_billable_input_tokens":1200}});
    let start = 20_001 * 86_400 - 1;
    assert_eq!(
        day_evidence
            .billing()
            .unwrap()
            .reported_charge(&same_day, 20_000, start, start),
        Some((20_000, 28))
    );
    assert_eq!(
        day_evidence
            .billing()
            .unwrap()
            .reported_charge(&same_day, 20_000, start, start + 1),
        None
    );
    source["profile"]["category_instruction"] = json!("SYNTHETIC CHANGED");
    assert_eq!(
        install(&source, Some(&current), true).err(),
        Some(PolicyError::Unreviewed)
    );
}

#[test]
fn clearance_rechecks_current_policy_and_exact_suggestion_binding() {
    use crate::readings::store::ReleaseIdentity;

    let mut value = draft();
    let first = install(&value, None, true).unwrap();
    let policy = ValidatedPolicy::from_record(first.clone()).unwrap();
    let id = "work-direction";
    let source = policy.suggestion(id).unwrap().screened_source(id);
    let mut clearance = Clearance {
        intake_id: "AAAAAAAAAAAAAAAAAAAAAA".parse().unwrap(),
        policy: policy.identity.clone(),
        source,
        presented_release: ReleaseIdentity {
            id: "synthetic".parse().unwrap(),
            generation: 1,
            digest: [4; 32],
        },
        completed_at: 100,
        expires_at: 700,
    };
    assert!(check_clearance(&clearance, &first).is_some());
    clearance.source = ScreenedSource::Typed;
    assert!(check_clearance(&clearance, &first).is_none());

    clearance.source = policy.suggestion(id).unwrap().screened_source(id);
    value["version"] = json!("test-policy-two");
    value["suggestions"][0]["text"] = json!("EDITED");
    let newer = install(&value, Some(&first), true).unwrap();
    assert!(check_clearance(&clearance, &newer).is_none());

    clearance.policy = newer.identity.clone();
    assert!(check_clearance(&clearance, &newer).is_none());
}
```
### `client/src/bin/reading_policy_local/tests.rs`

```rust
use super::*;

#[test]
fn owner_digest_and_sql_literals_are_strict() {
    assert_eq!(parse_digest(""), None);
    assert_eq!(parse_digest(&"😺".repeat(16)), None);
    assert_eq!(parse_digest(&"a0".repeat(32)), Some([160; 32]));
    let mut values = (0..10).map(SqlParameter::Integer).collect::<Vec<_>>();
    values[0] = SqlParameter::Text("a';\0".into());
    values[1] = SqlParameter::Null;
    assert_eq!(
        render(&SqlStatement {
            sql: "SELECT ?10, ?1, ?2",
            parameters: values,
        })
        .as_deref(),
        Some("SELECT 9, CAST(X'61273b00' AS TEXT), NULL")
    );
}

#[test]
fn draft_requires_owner_only_file() {
    let scratch = Scratch::create().unwrap();
    let path = scratch.0.join("policy.json");
    fs::write(&path, b"{}").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        read_draft(&path).err(),
        Some("policy draft needs owner-only permissions")
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(read_draft(&path).unwrap(), b"{}");
}

#[test]
#[ignore = "requires installed Wrangler and isolated local D1"]
fn owner_install_is_guarded_and_reopens_the_same_local_policy() {
    let scratch = Scratch::create().unwrap();
    let config = scratch.0.join("wrangler.json");
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let migrations = backend.join("migrations").canonicalize().unwrap();
    let mut settings: Value = serde_json::from_str(CONFIG).unwrap();
    settings["d1_databases"][0]["migrations_dir"] = json!(migrations);
    fs::write(&config, serde_json::to_vec(&settings).unwrap()).unwrap();
    let status = Command::new(backend.join("admin/node_modules/.bin/wrangler"))
        .current_dir(&scratch.0)
        .args(["d1", "migrations", "apply", "DB", "--local", "--config"])
        .arg(config)
        .arg("--persist-to")
        .arg(&scratch.0)
        .env("WRANGLER_SEND_METRICS", "false")
        .env("WRANGLER_WRITE_LOGS", "false")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(status.status.success(), "isolated migration failed");
    let local = Arc::new(LocalSql::open(&scratch.0).unwrap());
    let store = SqlReadingStore::new(local.clone());

    let criteria = json!({
        "instruction": "Synthetic fixture",
        "clear_at_most_bp": 1000,
        "stop_at_least_bp": 9000
    });
    let mut draft = json!({
        "version":"local-owner-activation",
        "mode":"predefined_only",
        "profile":{
            "model":"@cf/cloudflare/clef",
            "self_harm": criteria,
            "out_of_scope": criteria,
            "multiple_questions": criteria,
            "direct_comparison": criteria,
            "category_instruction":"Synthetic fixture",
            "question_type_instruction":"Synthetic fixture",
            "fixed_self_harm":["Synthetic fixture"],
            "fixed_scope":{
                "betting_lottery":["Synthetic fixture"],
                "stock_recommendation":["Synthetic fixture"],
                "medical_advice":["Synthetic fixture"],
                "legal_advice":["Synthetic fixture"],
                "curse_request":["Synthetic fixture"]
            }
        },
        "support":{
            "review_id":"synthetic-review",
            "country":"TH",
            "copy":"Synthetic fixture",
            "resources":["Synthetic fixture"]
        },
        "suggestions":[]
    });
    let raw = serde_json::to_vec(&draft).unwrap();
    let inspected = inspect_policy_install(&raw, None).unwrap();
    assert!(ready(install_approved_policy(
        &store,
        &raw,
        inspected.draft_sha256,
        None
    ))
    .unwrap()
    .is_err());
    assert!(ready(store.load_policy()).unwrap().unwrap().is_none());

    draft["mode"] = json!("closed");
    let raw = serde_json::to_vec(&draft).unwrap();
    let inspected = inspect_policy_install(&raw, None).unwrap();
    assert!(ready(install_approved_policy(&store, &raw, [0; 32], None))
        .unwrap()
        .is_err());
    let identity = ready(install_approved_policy(
        &store,
        &raw,
        inspected.draft_sha256,
        None,
    ))
    .unwrap()
    .unwrap();
    assert_eq!(identity.generation, 1);
    assert!(ready(install_approved_policy(
        &store,
        &raw,
        inspected.draft_sha256,
        None
    ))
    .unwrap()
    .is_err());
    let reopened = SqlReadingStore::new(local);
    assert_eq!(
        ready(reopened.load_policy())
            .unwrap()
            .unwrap()
            .unwrap()
            .identity,
        identity
    );
}
```

## Red

```bash
cargo test -p backend-client --locked --lib readings::intake::policy::tests
```

Expected failure before implementation. The compiler reports E0422, E0425 and E0433 for the missing policy types and functions.

## Implementation

### `client/src/readings/intake.rs`

```rust
mod policy;

pub use policy::{
    check_clearance, inspect_policy_install, install_approved_policy, policy_review_inputs,
    prepare_policy_install, BillingEvidence, Criteria, PolicyError, PolicyInstall, PolicyMode,
    PolicyReviewPlan, Profile, ScopeRules, SuggestionPolicy, SuggestionReviewPlan, ValidatedPolicy,
    CLEF_MODEL,
};
```
### `client/src/readings/intake/policy.rs`

```rust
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
```
### `client/src/bin/reading-policy-local.rs`

```rust
#[cfg(not(target_arch = "wasm32"))]
#[path = "reading_policy_local/host.rs"]
mod host;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    host::main()
}

#[cfg(target_arch = "wasm32")]
fn main() {}
```
### `client/src/bin/reading_policy_local/host.rs`

```rust
use async_trait::async_trait;
use backend_client::readings::intake::{inspect_policy_install, install_approved_policy};
use backend_client::readings::store::{
    ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement, StoreError,
};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::{Read, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use uuid::Uuid;

const CONFIG: &str = r#"{"name":"reading-policy-local","compatibility_date":"2026-11-01","d1_databases":[{"binding":"DB","database_name":"maemorkratai-db-dev","database_id":"00000000-0000-0000-0000-000000000001"}]}"#;
const MAX_DRAFT: u64 = 32 * 1024;

pub fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<Value, &'static str> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (mode, state, draft, approval) = match args.as_slice() {
        [mode, state, draft] if mode == "inspect" => (mode, state, draft, None),
        [mode, state, draft, generation, approval] if mode == "install" => {
            (mode, state, draft, Some((generation, approval)))
        }
        _ => return Err("usage: reading-policy-local inspect STATE DRAFT | install STATE DRAFT EXPECTED_GENERATION APPROVED_SHA256"),
    };
    let raw = read_draft(Path::new(draft))?;
    let store = SqlReadingStore::new(Arc::new(LocalSql::open(Path::new(state))?));
    if mode == "inspect" {
        let current = ready(store.load_policy())?.map_err(|_| "policy database unavailable")?;
        let plan =
            inspect_policy_install(&raw, current.as_ref()).map_err(|_| "invalid policy draft")?;
        let mut value = serde_json::to_value(&plan).map_err(|_| "policy inspection failed")?;
        value["draft_sha256"] = json!(hex(&plan.draft_sha256));
        return Ok(value);
    }
    let (generation, approval) = approval.ok_or("missing policy approval")?;
    let expected_generation = match generation.to_str() {
        Some("none") => None,
        Some(value) => Some(
            value
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("invalid inspected generation")?,
        ),
        None => return Err("invalid inspected generation"),
    };
    let approved = approval
        .to_str()
        .and_then(parse_digest)
        .ok_or("expected the owner's reviewed SHA-256 in hex")?;
    let identity = ready(install_approved_policy(&store, &raw, approved, expected_generation))?
        .map_err(|_| "policy install rejected. Check approval, policy evidence, active release and current generation")?;
    Ok(json!({
        "version": identity.version,
        "generation": identity.generation,
        "digest": hex(&identity.digest),
    }))
}

fn read_draft(path: &Path) -> Result<Vec<u8>, &'static str> {
    let file = File::open(path).map_err(|_| "policy draft unavailable")?;
    let metadata = file.metadata().map_err(|_| "policy draft unavailable")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 {
        return Err("policy draft needs owner-only permissions");
    }
    let mut raw = Vec::new();
    file.take(MAX_DRAFT + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "policy draft unavailable")?;
    if raw.len() as u64 > MAX_DRAFT {
        return Err("policy draft exceeds 32 KiB");
    }
    Ok(raw)
}

fn ready<T>(future: impl Future<Output = T>) -> Result<T, &'static str> {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => Ok(value),
        Poll::Pending => Err("local database adapter did not complete synchronously"),
    }
}

struct LocalSql {
    state: PathBuf,
    modules: PathBuf,
}

struct Scratch(PathBuf);

impl Scratch {
    fn create() -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("mmk-policy-{}", Uuid::new_v4()));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl LocalSql {
    fn open(path: &Path) -> Result<Self, &'static str> {
        let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let checkout = backend
            .join("..")
            .canonicalize()
            .map_err(|_| "checkout unavailable")?;
        let state = path.canonicalize().map_err(|_| "local state unavailable")?;
        let metadata = state.metadata().map_err(|_| "local state unavailable")?;
        if state.starts_with(checkout)
            || !metadata.is_dir()
            || metadata.permissions().mode() & 0o077 != 0
        {
            return Err("use an owner-only local state directory outside the checkout");
        }
        for child in [
            "v3",
            "v3/d1",
            "v3/d1/miniflare-D1DatabaseObject",
            "v3/cache",
            "v3/cache/miniflare-CacheObject",
        ] {
            let path = state.join(child);
            match path.symlink_metadata() {
                Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                    let entries = fs::read_dir(path).map_err(|_| "local state unavailable")?;
                    for entry in entries {
                        let entry = entry.map_err(|_| "local state unavailable")?;
                        if entry
                            .file_type()
                            .map_err(|_| "local state unavailable")?
                            .is_symlink()
                        {
                            return Err("invalid symlink in local database state");
                        }
                    }
                }
                Ok(_) => return Err("invalid local database state"),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err("local state unavailable"),
            }
        }
        let modules = backend
            .join("admin/node_modules")
            .canonicalize()
            .map_err(|_| "install the pinned backend/admin Wrangler")?;
        let manifest = fs::read(modules.join("wrangler/package.json"))
            .map_err(|_| "Wrangler manifest unavailable")?;
        let manifest: Value =
            serde_json::from_slice(&manifest).map_err(|_| "invalid Wrangler manifest")?;
        if manifest["version"] != "4.172.1" {
            return Err("install the pinned backend/admin Wrangler");
        }
        Ok(Self { state, modules })
    }

    fn run(&self, statements: Vec<SqlStatement>) -> Option<Vec<Vec<String>>> {
        let scratch = Scratch::create().ok()?;
        let config = scratch.0.join("wrangler.json");
        let file = scratch.0.join("batch.sql");
        fs::write(&config, CONFIG).ok()?;
        let mut batch = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)
            .ok()?;
        for statement in &statements {
            let rendered = render(statement)?;
            writeln!(batch, "{};", rendered.trim().trim_end_matches(';')).ok()?;
        }
        drop(batch);
        let mut command = Command::new(self.modules.join(".bin/wrangler"));
        command.current_dir(&scratch.0).env_clear();
        for key in ["PATH", "HOME"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command
            .args(["d1", "execute", "DB", "--local", "--json", "--config"])
            .arg(config)
            .arg("--persist-to")
            .arg(&self.state)
            .arg("--file")
            .arg(file)
            .env("WRANGLER_SEND_METRICS", "false")
            .env("WRANGLER_WRITE_LOGS", "false")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let sets: Vec<Value> = serde_json::from_slice(&output.stdout).ok()?;
        if sets.len() != statements.len() {
            return None;
        }
        sets.iter()
            .map(|set| {
                set.get("results")?
                    .as_array()?
                    .iter()
                    .map(|row| row.get("row_json")?.as_str().map(str::to_owned))
                    .collect()
            })
            .collect()
    }
}

#[async_trait]
impl ReadingSqlPort for LocalSql {
    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        self.run(statements).ok_or(StoreError::Unavailable)
    }
}

fn render(statement: &SqlStatement) -> Option<String> {
    let mut result = String::new();
    let mut sql = statement.sql;
    while let Some((before, rest)) = sql.split_once('?') {
        result.push_str(before);
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let index = rest[..digits].parse::<usize>().ok()?.checked_sub(1)?;
        match statement.parameters.get(index)? {
            SqlParameter::Text(value) if value.contains('\0') => {
                write!(&mut result, "CAST(X'{}' AS TEXT)", hex(value.as_bytes())).ok()?;
            }
            SqlParameter::Text(value) => {
                write!(&mut result, "'{}'", value.replace('\'', "''")).ok()?;
            }
            SqlParameter::Integer(value) => write!(&mut result, "{value}").ok()?,
            SqlParameter::Null => result.push_str("NULL"),
        }
        sql = &rest[digits..];
    }
    result.push_str(sql);
    Some(result)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(
        String::with_capacity(bytes.len() * 2),
        |mut encoded, byte| {
            write!(encoded, "{byte:02x}").expect("write to String");
            encoded
        },
    )
}

fn parse_digest(value: &str) -> Option<[u8; 32]> {
    if !value.is_ascii() || value.len() != 64 {
        return None;
    }
    let mut digest = [0; 32];
    for (pair, byte) in value.as_bytes().chunks_exact(2).zip(&mut digest) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(digest)
}

#[cfg(test)]
mod tests;
```

## Green

```bash
cargo test -p backend-client --locked --lib readings::intake::policy::tests
cargo test -p backend-client --locked --bin reading-policy-local
cargo test -p backend-client --locked --bin reading-policy-local -- --ignored
```

Expected 6 passing library tests and zero failures. Expect two passing CLI unit tests and one passing ignored local activation test when run explicitly.

## Standards

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expect exit status zero for each command.
