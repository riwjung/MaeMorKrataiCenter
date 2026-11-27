# Battleground Debate Record

- **Plan**: `SPEC-002b-p2-taxonomy-writes`
- **Task**: `02-update-delete-write-shape` (estimate notes 3 and 5, applied to categories, situations, suggestions and positions)
- **Date**: 2026-11-26
- **Status**: RESOLVED

## 1. The Conflict / Decision Point
An update (PUT) must write `changed_fields` into the audit row and answer 404 without writing anything when the key is missing. A delete must also answer 404 and write nothing. The batch is atomic, but D1 cannot feed one statement's result into the next, and the audit row for a missing key must not exist.

## 2. Competing Options

### Option A: Read the stored row first, compare in Rust, guarded audit insert (advocate: contender on sonnet/medium)
Read the stored record through the existing `admin_reading_config()` read model (no new port). A pure function in `master_data/taxonomy_diff.rs` computes `changed_fields`; both adapters call it. Batch for update: `UPDATE ... WHERE key = ?1`, then `INSERT INTO audit_events ... SELECT ?1..?6 WHERE EXISTS (SELECT 1 FROM <table> WHERE key = ?4)`. Batch for delete: the same guarded insert, then `DELETE ... WHERE key = ?1`. The main statement's `changes` (0) decides 404. A missing key on the first read returns 404 without a batch.
- **Security (#1)**: The audit row exists only if the record exists. `metadata_json` is built from static field names, so no stored value can reach it. SQL stays parameterised and never depends on the integer-ness of a bound value. Residual risk: if another admin edits the record between the read and the batch, `changed_fields` describes a stale difference. D06 accepts last-write-wins and the estimate (note 5) accepts this window.
- **Technical Debt (#2)**: One Rust diff per entity, shared by both adapters, with ordinary unit tests. Uses `AuditSpec` unchanged, so the audit format has one definition.
- **Speed (#3)**: One extra read (up to 6 statements in one batch) per PUT; a delete needs no read.

### Option B: Compute `changed_fields` in SQL (advocate: contender on sonnet/medium)
An audit `INSERT ... SELECT json_object(..., json_group_array(f) over a UNION ALL of per-field `IS NOT ?n` comparisons) FROM <table> WHERE key = ?1`, then the `UPDATE`. No read, race-free diff.
- **Security (#1)**: Closes the stale-diff window. Compares bound parameters with stored columns in SQL, so integer-versus-REAL binding (note 8a) is on the comparison path, and the real binding differs from the literal rendering of the local test harness (note 8b), so the host harness cannot fully prove it.
- **Technical Debt (#2)**: A second implementation of the diff in SQL (four entities, one UNION ALL arm per field) next to the Rust diff the memory adapter needs. Drift is possible. It also contradicts the Shared Contract, which fixes `AuditSpec.changed_fields: Vec<&'static str>` and `metadata_json()` as the single audit builder.
- **Speed (#3)**: Saves one read; costs a verbose SQL template per entity and ordering care for `json_group_array`.

## 3. Outcome & Winning Rationale
- **Winner**: Option A.
- **Justification**: Security is a near tie. B closes a window that D06 and the estimate already accept, and B moves a comparison onto the REAL-binding path that the host harness cannot prove. A keeps one audit definition (the Shared Contract's `AuditSpec`) and gets its diff tested on the host. Technical debt decides it: B needs two implementations of the diff.
- **Details fixed by this outcome**:
  1. Every audit insert in p2 is guarded (`WHERE EXISTS` on the target row), also on create, where the guard is trivially true. This gives one SQL constant per entity and does not depend on the exact signature of p1's `audit_stmt`. p1's `AuditSpec`, `event_type()` and `metadata_json()` are used for the values.
  2. Update batch order is data statement then audit. Delete batch order is audit then data statement, because the guard reads the row the delete removes. The main statement's index is a named constant per entity.
  3. The read for the diff uses `admin_reading_config()` (Shared Contract name). A single-row read is a Proto-Spec (PS-P2-02).
