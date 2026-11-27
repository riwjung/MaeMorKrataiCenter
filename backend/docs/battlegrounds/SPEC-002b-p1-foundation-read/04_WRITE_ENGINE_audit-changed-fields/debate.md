# Battleground Debate Record

- **Plan**: `SPEC-002b-p1-foundation-read`
- **Task**: `04_WRITE_ENGINE` (estimate note 5: audit `changed_fields`)
- **Date**: 2026-11-27
- **Status**: RESOLVED

## 1. The conflict / decision point
`metadata_json.changed_fields` lists field names (never values): every field on create, none on delete, the fields that differ from the stored row on update (`[]` for an unchanged PUT). Map fields report per love-status key (`meanings.single`), nested daily objects with dotted names (`content.theme`). Where is the list computed?

## 2. Competing options

### Option A: read the stored record first, diff in Rust
- **Advocate**: Contender pair (sonnet/medium), advocate A.
- **Security (#1)**: names come from typed Rust values and are bound as one text parameter. The batch is still guarded atomically (see the error-mapping debate). The race is a name list stale by one concurrent edit, which D06 (last-write-wins, about 3 admins) accepts. Nothing leaks.
- **Technical debt (#2)**: one generic function over `serde_json::Value` serves every entity, host-unit-tested. The REAL binding trap (note 8a) never applies.
- **Speed (#3)**: one extra read batch per update. Budget: auth 2 + read 1 to 3 + batch about 10, far below 50.

### Option B: compute the list in SQL inside the batch
- **Advocate**: Contender pair, advocate B.
- **Security (#1)**: race-free, the audit names fields against the exact row the `UPDATE` sees.
- **Technical debt (#2)**: about 25 `CASE` arms plus 3 `json_each` diffs for a daily entry, only testable on local D1, each integer arm exposed to the REAL binding trap, and every new column edited in two places.
- **Speed (#3)**: no extra round trip, slow to write and review.

## 3. Outcome and winning rationale
- **Winner**: Option A.
- **Justification**: security ties under D06. Technical debt decides: one tested generic diff against 25 hand-written arms per entity. The pre-read also gives each store the stored row it needs for 404 and for rule checks before the batch.
- **Shape**: `changed_fields<T: Serialize>(stored: &T, new: &T, ignore: &[&str]) -> Vec<String>` and `all_fields<T: Serialize>(record: &T, ignore: &[&str]) -> Vec<String>` in `admin/src/master_data/write.rs`. A key missing on one side of an object counts as `null`, so an omitted love-status key equals `null`. Output order is the alphabetical order of `serde_json::Map` (the crate has no `preserve_order` feature), not declaration order. That is a deviation from the Shared Contract wording, recorded in the overview. Daily callers pass `ignore = &["missing_fields"]`.
- **Protecting test**: the stored and new daily-shaped values differ in one scalar and one love-status key, and one love-status key is `null` on one side and missing on the other. The result is exactly the two real paths, and the unchanged input gives `[]`.
- **Contract fix**: `AuditSpec.changed_fields` is `Vec<String>`, not `Vec<&'static str>`, because per-key names such as `meanings.widowed` are built at run time.
