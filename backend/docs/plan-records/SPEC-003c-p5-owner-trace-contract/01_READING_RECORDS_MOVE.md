---
model: sonnet
effort: medium
reason: "Exact new files and an exact patch are supplied; the patch was checked with git apply --check and the result compiled, linted and tested in a scratch copy."
---

# Task 01: Move the saved reading records into Engine A

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

This task has no dependency on other SPEC-003c plans. It must run before p3's port task, because p3's `ReadingAdminStore` block names `backend_engine_a::reading_records` types (overview, request R1).

The move follows D58: the record types and the stage part format move to `backend_engine_a::reading_records`; `backend_client::readings::store` re-exports the nine types, so every client path keeps compiling and the stored JSON stays byte-identical. The client keeps its SQL, its `trace_json` write check and its own `StoreError`.

## 1. Action Items
- [ ] Create `engine-a/tests/reading_records.rs` (tests).
- [ ] Run red.
- [ ] Create `engine-a/src/reading_records.rs`.
- [ ] Apply the patch to `engine-a/src/lib.rs`, `client/src/readings/store.rs` and `client/src/readings/store/saved.rs`.
- [ ] Run green, the client regression and the standards check.

## 2. Harness

None. The tests use literal JSON strings in the exact form the client writes today.

## 3. Tests

### File: `engine-a/tests/reading_records.rs`
```rust
//! Stored JSON of the saved reading records (SPEC-003b) and the stage part format, pinned
//! after their move from the client crate into Engine A (SPEC-003c, D58).

use backend_engine_a::evaluation::UNAVAILABLE_ANSWER;
use backend_engine_a::reading_records::{
    reassemble_stage, split_stage, stage_digest, valid_baseline, valid_expansion, BaselineRecord,
    ExpansionRecord, RecordError, Selection, StageManifest, StageText, TraceRecord,
    STAGE_PART_BYTES,
};

const SELECTION: &str =
    r#"{"category":"love","question_type":"feelings","relationship_status":"single"}"#;
const BASELINE_NEEDS_OWNER: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"needs_owner"}}"#;
const BASELINE_READY: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"ready","blocks":["one","two","three"]}}"#;
const EXPANSION: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"ready","blocks":["four"]},"advice_target":"future"}"#;
const TRACE: &str = r#"{"scores":[3,2],"row_keys":["base_rows/fool/love","overrides/magician/love/feelings"],"role":null,"weights":{"numerators":[1,1,1],"denominator":3},"verdict":{"total_numerator":7,"total_denominator":3,"rounded_hundredths":233,"level":2,"level_before_turn":null},"diagnostics":[{"record":"cards/fool","field":"display_name"}]}"#;

fn round_trip<T: serde::Serialize + serde::de::DeserializeOwned>(json: &str) -> T {
    let value: T = serde_json::from_str(json).expect("stored JSON parses");
    assert_eq!(
        serde_json::to_string(&value).unwrap(),
        json,
        "re-encoding changed"
    );
    value
}

#[test]
fn stored_record_json_is_byte_identical_after_the_move() {
    let selection: Selection = round_trip(SELECTION);
    assert!(selection.is_normalized());
    let needs_owner: BaselineRecord = round_trip(BASELINE_NEEDS_OWNER);
    assert_eq!(needs_owner.result, StageText::NeedsOwner);
    assert_eq!(
        needs_owner.result.unavailable_message(),
        Some(UNAVAILABLE_ANSWER)
    );
    let ready: BaselineRecord = round_trip(BASELINE_READY);
    assert_eq!(ready.result.unavailable_message(), None);
    let _: ExpansionRecord = round_trip(EXPANSION);
    let _: TraceRecord = round_trip(TRACE);
}

#[test]
fn records_reject_unknown_fields() {
    let extra = BASELINE_NEEDS_OWNER.replacen("{\"cards\"", "{\"intake_id\":\"x\",\"cards\"", 1);
    assert!(serde_json::from_str::<BaselineRecord>(&extra).is_err());
    let extra = TRACE.replacen("{\"scores\"", "{\"question\":\"x\",\"scores\"", 1);
    assert!(serde_json::from_str::<TraceRecord>(&extra).is_err());
}

#[test]
fn manifest_json_keeps_field_order_and_uppercase_digest() {
    let (manifest, parts) = split_stage("abc");
    assert_eq!(parts, vec!["abc"]);
    assert_eq!(
        serde_json::to_string(&manifest).unwrap(),
        r#"{"bytes":3,"parts":1,"digest":"BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"}"#
    );
    assert_eq!(stage_digest("abc"), manifest.digest);
}

#[test]
fn split_respects_utf8_boundaries_and_reassembles() {
    let text = format!("{}{}", "a".repeat(STAGE_PART_BYTES - 1), "ก".repeat(20_000));
    let (manifest, parts) = split_stage(&text);
    assert_eq!(manifest.bytes, text.len());
    assert_eq!(manifest.parts, parts.len());
    assert!(parts.len() >= 3);
    assert!(parts
        .iter()
        .all(|part| !part.is_empty() && part.len() <= STAGE_PART_BYTES));
    assert_eq!(
        parts[0].len(),
        STAGE_PART_BYTES - 1,
        "a 3-byte character never splits"
    );
    let owned: Vec<String> = parts.iter().map(|part| part.to_string()).collect();
    let manifest_json = serde_json::to_string(&manifest).unwrap();
    assert_eq!(reassemble_stage(&manifest_json, &owned), Ok(text));
}

#[test]
fn reassemble_rejects_any_mismatch() {
    let (manifest, parts) = split_stage(BASELINE_READY);
    let json = serde_json::to_string(&manifest).unwrap();
    let good: Vec<String> = parts.iter().map(|part| part.to_string()).collect();
    assert!(reassemble_stage(&json, &good).is_ok());

    let tampered = vec![good[0].replace("one", "ONE")];
    assert_eq!(reassemble_stage(&json, &tampered), Err(RecordError));
    assert_eq!(reassemble_stage(&json, &[]), Err(RecordError));
    let extra = vec![good[0].clone(), "x".to_string()];
    assert_eq!(reassemble_stage(&json, &extra), Err(RecordError));
    assert_eq!(reassemble_stage(&json, &[String::new()]), Err(RecordError));
    assert_eq!(reassemble_stage("not json", &good), Err(RecordError));
    let short = StageManifest {
        bytes: manifest.bytes - 1,
        ..manifest.clone()
    };
    assert_eq!(
        reassemble_stage(&serde_json::to_string(&short).unwrap(), &good),
        Err(RecordError)
    );
}

#[test]
fn needs_owner_record_always_fits_in_part_zero() {
    let long_name = "ก".repeat(64);
    let record = BASELINE_NEEDS_OWNER
        .replace("The Fool", &long_name)
        .replace("The Magician", &long_name)
        .replace("The Star", &long_name);
    let (manifest, _) = split_stage(&record);
    assert_eq!(manifest.parts, 1);
}

#[test]
fn validators_match_the_client_rules() {
    let ready: BaselineRecord = serde_json::from_str(BASELINE_READY).unwrap();
    let needs_owner: BaselineRecord = serde_json::from_str(BASELINE_NEEDS_OWNER).unwrap();
    let expansion: ExpansionRecord = serde_json::from_str(EXPANSION).unwrap();
    assert!(valid_baseline(&ready));
    assert!(valid_baseline(&needs_owner));
    assert!(valid_expansion(&expansion, &ready));
    assert!(!valid_expansion(&expansion, &needs_owner));
    let mut duplicate = ready.clone();
    duplicate.cards[1].card_key = duplicate.cards[0].card_key.clone();
    assert!(!valid_baseline(&duplicate));
}
```

What the tests prove:
- `stored_record_json_is_byte_identical_after_the_move` parses the stored encodings and re-encodes them to the same bytes (D58, client behavior unchanged).
- `manifest_json_keeps_field_order_and_uppercase_digest` pins the manifest key order and the uppercase hex digest that `client/src/readings/store/release.rs::hex_digest` produced.
- `needs_owner_record_always_fits_in_part_zero` pins the invariant that Task 02's `needs_owner` SQL filter relies on.

## 4. Red

```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-engine-a --test reading_records
```
Expected: FAIL to compile with `error[E0432]: unresolved import `backend_engine_a::reading_records``.

## 5. Implementation

### File: `engine-a/src/reading_records.rs` (new)
```rust
//! Saved customer reading records (SPEC-003b) shared by the client Worker, which writes them,
//! and the admin Worker, which reads them for the owner trace view (SPEC-003c, D58).
//!
//! The serde attributes fix the stored JSON. Changing a field name, order or attribute changes
//! rows already in D1; `tests/reading_records.rs` pins the encodings.

use crate::evaluation::UNAVAILABLE_ANSWER;
use crate::knowledge::{
    CardKey, Category, ContextKey, ExpansionRole, Intent, Level, Position, ReadingContext, Score,
    StatusKey,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Largest UTF-8 byte length of one `reading_stage_parts.text` row.
pub const STAGE_PART_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub category: Category,
    pub question_type: Intent,
    pub relationship_status: Option<StatusKey>,
}

impl Selection {
    pub fn context_key(&self) -> ContextKey {
        ContextKey {
            category: self.category,
            intent: self.question_type,
        }
    }

    pub fn context(&self) -> ReadingContext {
        ReadingContext {
            key: self.context_key(),
            status: self.relationship_status.clone(),
        }
    }

    pub fn is_normalized(&self) -> bool {
        (self.category == Category::Love) == self.relationship_status.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingCard {
    pub card_key: CardKey,
    pub position: Position,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "state",
    content = "blocks",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum StageText {
    Ready(Vec<String>),
    NeedsOwner,
}

impl StageText {
    pub fn unavailable_message(&self) -> Option<&'static str> {
        matches!(self, Self::NeedsOwner).then_some(UNAVAILABLE_ANSWER)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineRecord {
    pub cards: [ReadingCard; 3],
    pub result: StageText,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpansionRecord {
    pub card: ReadingCard,
    pub result: StageText,
    pub advice_target: Option<Position>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceWeights {
    pub numerators: Vec<u32>,
    pub denominator: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceVerdict {
    pub total_numerator: i64,
    pub total_denominator: u64,
    pub rounded_hundredths: u16,
    pub level: Level,
    pub level_before_turn: Option<Level>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceDiagnostic {
    pub record: String,
    pub field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceRecord {
    pub scores: Vec<Score>,
    pub row_keys: Vec<String>,
    pub role: Option<ExpansionRole>,
    pub weights: Option<TraceWeights>,
    pub verdict: Option<TraceVerdict>,
    pub diagnostics: Vec<TraceDiagnostic>,
}

/// `reading_sessions.baseline_json` and `expansion_json`: the byte length, part count and
/// uppercase hex SHA-256 of one stage record's JSON text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageManifest {
    pub bytes: usize,
    pub parts: usize,
    pub digest: String,
}

/// A stage manifest and its parts do not describe one well-formed record text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordError;

/// Uppercase hex SHA-256 of `text`, the `digest` of a [`StageManifest`].
pub fn stage_digest(text: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(64);
    for value in Sha256::digest(text.as_bytes()) {
        write!(encoded, "{value:02X}").expect("String write");
    }
    encoded
}

/// Splits a record's JSON text into parts of at most [`STAGE_PART_BYTES`] bytes, each ending
/// on a UTF-8 character boundary, and returns the manifest that describes them.
pub fn split_stage(text: &str) -> (StageManifest, Vec<&str>) {
    let mut parts = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = text.len().min(start + STAGE_PART_BYTES);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        parts.push(&text[start..end]);
        start = end;
    }
    let manifest = StageManifest {
        bytes: text.len(),
        parts: parts.len(),
        digest: stage_digest(text),
    };
    (manifest, parts)
}

/// Joins `parts` (in part order) and checks them against the manifest JSON: part count, no
/// empty or oversized part, total length and digest.
pub fn reassemble_stage(manifest: &str, parts: &[String]) -> Result<String, RecordError> {
    let expected: StageManifest = serde_json::from_str(manifest).map_err(|_| RecordError)?;
    if parts.len() != expected.parts {
        return Err(RecordError);
    }
    let mut text = String::new();
    for part in parts {
        if part.is_empty()
            || part.len() > STAGE_PART_BYTES
            || part.len() > expected.bytes.saturating_sub(text.len())
        {
            return Err(RecordError);
        }
        text.push_str(part);
    }
    if text.len() != expected.bytes || stage_digest(&text) != expected.digest {
        return Err(RecordError);
    }
    Ok(text)
}

pub fn valid_stage(stage: &StageText, min: usize, max: usize) -> bool {
    match stage {
        StageText::Ready(blocks) => {
            (min..=max).contains(&blocks.len())
                && blocks.iter().all(|block| !block.trim().is_empty())
        }
        StageText::NeedsOwner => true,
    }
}

pub fn valid_baseline(record: &BaselineRecord) -> bool {
    let [a, b, c] = &record.cards;
    a.card_key != b.card_key
        && a.card_key != c.card_key
        && b.card_key != c.card_key
        && record
            .cards
            .iter()
            .zip([Position::Past, Position::Present, Position::Future])
            .all(|(card, position)| {
                card.position == position && !card.display_name.trim().is_empty()
            })
        && valid_stage(&record.result, 3, 3)
}

pub fn valid_expansion(record: &ExpansionRecord, baseline: &BaselineRecord) -> bool {
    record.card.position == Position::Expansion
        && !record.card.display_name.trim().is_empty()
        && baseline
            .cards
            .iter()
            .all(|card| card.card_key != record.card.card_key)
        && matches!(baseline.result, StageText::Ready(_))
        && record.advice_target != Some(Position::Expansion)
        && (record.advice_target.is_none() || matches!(record.result, StageText::Ready(_)))
        && valid_stage(&record.result, 1, 3)
}
```

### Patch: `engine-a/src/lib.rs`, `client/src/readings/store.rs`, `client/src/readings/store/saved.rs`

Save the block below (without the fence) as `/private/tmp/p5-01.patch`, then from the repository root `mmk-platform/` run `git apply --check /private/tmp/p5-01.patch` and `git apply /private/tmp/p5-01.patch`. If `--check` fails because a file changed since this plan was written, stop and report; do not hand-merge.

```diff
--- a/backend/client/src/readings/store.rs
+++ b/backend/client/src/readings/store.rs
@@ -1,10 +1,5 @@
 use async_trait::async_trait;
-use backend_engine_a::evaluation::UNAVAILABLE_ANSWER;
-use backend_engine_a::knowledge::{
-    CardKey, Category, ContextKey, ExpansionRole, Intent, Level, Position, ReadingContext,
-    ReleaseId, ReleaseSnapshot, Score, StatusKey,
-};
-use serde::{Deserialize, Serialize};
+use backend_engine_a::knowledge::{ContextKey, ReleaseId, ReleaseSnapshot};
 use std::sync::Arc;
 
 mod cleanup;
@@ -20,6 +15,11 @@
     IntakeId, ReadingEntropy, ReadingId, SecureReadingEntropy, SessionBearer, SessionProof,
 };
 pub use sql::{ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement};
+// The saved record types live in Engine A so the admin trace view decodes the same JSON (D58).
+pub use backend_engine_a::reading_records::{
+    BaselineRecord, ExpansionRecord, ReadingCard, Selection, StageText, TraceDiagnostic,
+    TraceRecord, TraceVerdict, TraceWeights,
+};
 
 pub const SCREENING_TTL_SECS: u64 = 600;
 pub const READING_TTL_SECS: u64 = 30 * 24 * 60 * 60;
@@ -102,34 +102,6 @@
     Conflict,
 }
 
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct Selection {
-    pub category: Category,
-    pub question_type: Intent,
-    pub relationship_status: Option<StatusKey>,
-}
-
-impl Selection {
-    pub fn context_key(&self) -> ContextKey {
-        ContextKey {
-            category: self.category,
-            intent: self.question_type,
-        }
-    }
-
-    pub fn context(&self) -> ReadingContext {
-        ReadingContext {
-            key: self.context_key(),
-            status: self.relationship_status.clone(),
-        }
-    }
-
-    pub fn is_normalized(&self) -> bool {
-        (self.category == Category::Love) == self.relationship_status.is_some()
-    }
-}
-
 #[derive(Debug, Clone, PartialEq, Eq)]
 pub enum ScreenedSource {
     Typed,
@@ -164,49 +136,8 @@
     pub presented_release: ReleaseIdentity,
     pub completed_at: u64,
     pub expires_at: u64,
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct ReadingCard {
-    pub card_key: CardKey,
-    pub position: Position,
-    pub display_name: String,
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(
-    tag = "state",
-    content = "blocks",
-    rename_all = "snake_case",
-    deny_unknown_fields
-)]
-pub enum StageText {
-    Ready(Vec<String>),
-    NeedsOwner,
 }
 
-impl StageText {
-    pub fn unavailable_message(&self) -> Option<&'static str> {
-        matches!(self, Self::NeedsOwner).then_some(UNAVAILABLE_ANSWER)
-    }
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct BaselineRecord {
-    pub cards: [ReadingCard; 3],
-    pub result: StageText,
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct ExpansionRecord {
-    pub card: ReadingCard,
-    pub result: StageText,
-    pub advice_target: Option<Position>,
-}
-
 #[derive(Debug, Clone, PartialEq, Eq)]
 pub struct AuthorizedReading {
     pub id: ReadingId,
@@ -218,41 +149,6 @@
     pub expansion: Option<ExpansionRecord>,
 }
 
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct TraceWeights {
-    pub numerators: Vec<u32>,
-    pub denominator: u32,
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct TraceVerdict {
-    pub total_numerator: i64,
-    pub total_denominator: u64,
-    pub rounded_hundredths: u16,
-    pub level: Level,
-    pub level_before_turn: Option<Level>,
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct TraceDiagnostic {
-    pub record: String,
-    pub field: String,
-}
-
-#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
-#[serde(deny_unknown_fields)]
-pub struct TraceRecord {
-    pub scores: Vec<Score>,
-    pub row_keys: Vec<String>,
-    pub role: Option<ExpansionRole>,
-    pub weights: Option<TraceWeights>,
-    pub verdict: Option<TraceVerdict>,
-    pub diagnostics: Vec<TraceDiagnostic>,
-}
-
 #[derive(Debug, Clone)]
 pub enum Confirmation {
     Pending(Box<Clearance>),
--- a/backend/client/src/readings/store/saved.rs
+++ b/backend/client/src/readings/store/saved.rs
@@ -1,14 +1,12 @@
 use super::{
-    policy::parse_digest, release::hex_digest, AuthorizedReading, BaselineRecord, ExpansionRecord,
-    IntakeId, ReadingId, Selection, SessionProof, SqlStatement, StageText, StoreError, TraceRecord,
-    READING_TTL_SECS,
+    policy::parse_digest, AuthorizedReading, ExpansionRecord, IntakeId, ReadingId, Selection,
+    SessionProof, SqlStatement, StoreError, TraceRecord, READING_TTL_SECS,
 };
-use backend_engine_a::knowledge::{Position, ReleaseId, RowKey};
+use backend_engine_a::knowledge::{ReleaseId, RowKey};
+use backend_engine_a::reading_records::{reassemble_stage, split_stage, StageManifest};
+pub(super) use backend_engine_a::reading_records::{valid_baseline, valid_expansion};
 use serde::{Deserialize, Serialize};
-use sha2::{Digest, Sha256};
 
-const PART_BYTES: usize = 32 * 1024;
-
 macro_rules! saved_query {
     ($key:literal) => {
         concat!(
@@ -113,13 +111,6 @@
     INSERT INTO reading_stage_parts (reading_id, stage, part, text)
     SELECT ?1, CAST(?2 AS INTEGER), CAST(?3 AS INTEGER), ?4 WHERE changes() = 1";
 
-#[derive(Serialize, Deserialize)]
-struct StageManifest {
-    bytes: usize,
-    parts: usize,
-    digest: String,
-}
-
 #[derive(Deserialize)]
 struct SavedPart {
     stage: u64,
@@ -133,87 +124,44 @@
     stage: u64,
 ) -> Result<(String, Vec<SqlStatement>), StoreError> {
     let text = encode(record)?;
-    let mut parts = Vec::new();
-    let mut start = 0;
-    while start < text.len() {
-        let mut end = text.len().min(start + PART_BYTES);
-        while !text.is_char_boundary(end) {
-            end -= 1;
-        }
-        parts.push(SqlStatement::new(
-            INSERT_PART,
-            [
-                id.as_str().into(),
-                stage.into(),
-                (parts.len() as u64).into(),
-                text[start..end].into(),
-            ],
-        ));
-        start = end;
-    }
-    let manifest = StageManifest {
-        bytes: text.len(),
-        parts: parts.len(),
-        digest: stage_digest(&text),
-    };
+    let (manifest, texts) = split_stage(&text);
+    let parts = texts
+        .into_iter()
+        .enumerate()
+        .map(|(part, slice)| {
+            SqlStatement::new(
+                INSERT_PART,
+                [
+                    id.as_str().into(),
+                    stage.into(),
+                    (part as u64).into(),
+                    slice.into(),
+                ],
+            )
+        })
+        .collect();
     Ok((encode(&manifest)?, parts))
 }
 
-fn stage_digest(text: &str) -> String {
-    hex_digest(&Sha256::digest(text.as_bytes()).into())
-}
-
 fn decode_stage<T: serde::de::DeserializeOwned>(
     manifest: &str,
     stage: u64,
     rows: &mut impl Iterator<Item = String>,
 ) -> Result<T, StoreError> {
     let expected: StageManifest = parse_saved(manifest)?;
-    let mut text = String::new();
+    let mut texts = Vec::with_capacity(expected.parts);
     for part in 0..expected.parts {
         let part_json = rows.next().ok_or(StoreError::Corrupt)?;
         let row: SavedPart = parse_saved(&part_json)?;
-        if row.stage != stage
-            || row.part != part
-            || row.text.is_empty()
-            || row.text.len() > PART_BYTES
-            || row.text.len() > expected.bytes.saturating_sub(text.len())
-        {
+        if row.stage != stage || row.part != part {
             return Err(StoreError::Corrupt);
         }
-        text.push_str(&row.text);
+        texts.push(row.text);
     }
-    if text.len() != expected.bytes || stage_digest(&text) != expected.digest {
-        return Err(StoreError::Corrupt);
-    }
+    let text = reassemble_stage(manifest, &texts).map_err(|_| StoreError::Corrupt)?;
     parse_saved(&text)
 }
 
-pub(super) fn valid_stage(stage: &StageText, min: usize, max: usize) -> bool {
-    match stage {
-        StageText::Ready(blocks) => {
-            (min..=max).contains(&blocks.len())
-                && blocks.iter().all(|block| !block.trim().is_empty())
-        }
-        StageText::NeedsOwner => true,
-    }
-}
-
-pub(super) fn valid_baseline(record: &BaselineRecord) -> bool {
-    let [a, b, c] = &record.cards;
-    a.card_key != b.card_key
-        && a.card_key != c.card_key
-        && b.card_key != c.card_key
-        && record
-            .cards
-            .iter()
-            .zip([Position::Past, Position::Present, Position::Future])
-            .all(|(card, position)| {
-                card.position == position && !card.display_name.trim().is_empty()
-            })
-        && valid_stage(&record.result, 3, 3)
-}
-
 pub(super) fn trace_json(
     trace: &TraceRecord,
     cards: &[super::ReadingCard],
@@ -262,16 +210,3 @@
     }
     encode(trace)
 }
-
-pub(super) fn valid_expansion(record: &ExpansionRecord, baseline: &BaselineRecord) -> bool {
-    record.card.position == Position::Expansion
-        && !record.card.display_name.trim().is_empty()
-        && baseline
-            .cards
-            .iter()
-            .all(|card| card.card_key != record.card.card_key)
-        && matches!(baseline.result, StageText::Ready(_))
-        && record.advice_target != Some(Position::Expansion)
-        && (record.advice_target.is_none() || matches!(record.result, StageText::Ready(_)))
-        && valid_stage(&record.result, 1, 3)
-}
--- a/backend/engine-a/src/lib.rs
+++ b/backend/engine-a/src/lib.rs
@@ -1,2 +1,3 @@
 pub mod evaluation;
 pub mod knowledge;
+pub mod reading_records;
```

Result of the patch:
- `store.rs` drops the nine type definitions, their `impl` blocks and the imports only they used, and adds the `pub use backend_engine_a::reading_records::{...}` line.
- `saved.rs` builds parts with `split_stage`, checks them with `reassemble_stage` after its own stage and part number checks, and re-exports `valid_baseline` and `valid_expansion` as `pub(super)` so `screening.rs` and `expansion.rs` keep their imports. Its local `StageManifest`, `PART_BYTES`, `stage_digest`, `valid_stage`, `valid_baseline` and `valid_expansion` are deleted.

## 6. Green + Standards Check

```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-engine-a
cargo test --locked -p backend-client
make test-d1-reading
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: `reading_records` 7 passed; every `backend-client` suite passes unchanged (SPEC-003b regression, including `spec_003b_http` and the lifecycle unit tests); `make test-d1-reading` passes on local D1 (the stored stage format is unchanged); fmt and both clippy runs report no errors. `Cargo.lock` does not change (Engine A already depends on `serde`, `serde_json` and `sha2`).
