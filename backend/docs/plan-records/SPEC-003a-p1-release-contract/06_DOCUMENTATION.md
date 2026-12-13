---
model: haiku
effort: low
reason: "This task copies the final feature documentation and updates two existing documentation lists."
---

# Task 06 · Release contract documentation

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply this task after Task 05 passes.

## Harness

Use the existing Cargo workspace. This task writes documentation.

## Tests

The Markdown changes have no new behavioral tests. Check the relative links and the sample v1 document against the format in Task 03.

## Red

No red step for Markdown changes.

## Implementation

Write `docs/knowledges/features/engine-a-release-contract.md` with these exact contents.

````markdown
# Engine A release contract

`backend_engine_a::knowledge` validates versioned release data and checks its publication readiness. The pure Rust crate builds on the host and wasm32. Card names, relationship labels, contexts, scores and text come from the selected release snapshot.

## Import v1

Call `parse_release_json(&bytes)` with up to 16 MiB of UTF-8 JSON. A minimal synthetic draft can contain only its version and ID.

```json
{"schema_version":1,"release_id":"synthetic-draft"}
```

The version is the integer `1`. Release, card and status keys contain 1–64 bytes of lowercase ASCII letters, digits, underscores or hyphens. All records use named JSON members. The optional collections below are arrays. An omitted collection is empty. Optional content fields accept omission or null.

| Member | Record fields |
| --- | --- |
| `cards` | `card_key`, optional `display_name` |
| `statuses` | `status_key`, optional `label` |
| `contexts` | `category`, `intent`, `mode` |
| `base_rows` | `card_key`, `category`, optional `score` and `texts` |
| `overrides` | `card_key`, `category`, `intent`, optional `score` and `texts` |
| `templates` | `key`, optional `text` and `advice_target` |
| `verdicts` | `category`, `intent`, `level`, optional `text` |

Categories are `love`, `work`, `money`, and `life`. Intents are `direction`, `clarify`, `commitment`, `breakup`, `reconcile`, `contact`, `feelings`, and `outcome`. Modes are `advice` and `verdict`. Each override requires a declared context. Each verdict requires a declared verdict context. Scores are integers 1–10 and levels are integers 1–4.

Each `texts` record can contain `keyword`, `meaning`, `condition`, `person_trait`, and `advice`. Love text records also require their release-local `status_key`. Other categories have one unkeyed text variant. `effective_row` selects the whole override when it exists. An incomplete override can leave a score or text unavailable.

The `rules` object may supply `four_weights`, `turn_weights`, and `bounds`. Weight sets have a positive integer `denominator` and a `numerators` object with `past`, `present`, and `future`. Only `four_weights` also requires an `expansion` numerator. The nonnegative numerators sum to the denominator. The `bounds` object carries `low`, `middle`, and `high` as `{numerator, denominator}` fractions. Bounds are ordered and strictly between scores 1 and 10 so each level has an attainable interval. Integer fraction components are at most 1,000,000. Provisional B uses `[1,2,3,4]/10`, `[2,3,5]/10`, and the bounds `4/1, 11/2, 7/1`.

Template keys are `past`, `present`, `future`, `amplify`, `cap`, `confirm`, and `turn_after`. A template like `{card} — {meaning}[[ ({person_trait})]]` always substitutes the release display name and meaning. The optional phrase appears when its fields are available. Optional groups contain at least one field and cannot nest. Supply visible wording outside optional groups and use each condition, advice and verdict slot at most once. `condition` and `person_trait` placeholders belong inside optional groups. `advice` and `verdict` placeholders belong inside optional expansion groups. Expansion templates can supply `past`, `present`, or `future` as their advice target. The evaluation default is `future`. Substitution values stay literal.

Text and template fields accept up to 4 KiB each. Empty condition and person trait values normalize to absence. Other present strings must contain a non-whitespace character. Valid text keeps its original bytes. The parser rejects unknown and duplicate JSON members, duplicate record identities, invalid supplied references and malformed values. It reports the first validation problem as a diagnostic code, record path and field.

`ReleaseSnapshot::canonical_json()` emits compact v1 JSON. It orders collections by typed keys, reduces fractions, and normalizes omitted, empty and null optional content where the format treats these forms as equivalent. Canonical bytes carry the release ID and knowledge. They exclude review workflow and confirmation evidence.

## Publication readiness

Call `publication_issues(&snapshot, &evidence, first_publication)` on the reviewed snapshot. `Missing` identifies absent content. `Unconfirmed` identifies present required content whose current digest lacks matching evidence.

Readiness checks the selected 78-card deck, all 312 base scores, both weight sets, ladder bounds, release display metadata, and the seven templates. It checks each enabled context's effective rows for keyword and meaning, advice in advice contexts, and four verdict texts in verdict contexts. Love text uses all statuses supported by the release. Supplied expansion advice, turn conditions, and person traits available for template rendering require their own confirmation. An explicitly supplied advice target also needs confirmation.

The first publication checks the launch deck frozen from the checked-in card IDs. It requires `single`, `crush`, `talking`, `complicated`, `partnered`, and `ex_partner`. Its enabled pairs are exactly the eight advice and eight verdict pairs in D30. Later releases supply their own status and context sets.

`field_digest` returns a 32-byte SHA-256 digest for a supplied confirmable field. It hashes the ASCII domain string `engine-a/field/v1`, then the record key, field name and canonical typed JSON value. Each of these three parts starts with its byte length as an unsigned big-endian 64-bit integer. It excludes the release ID and workflow revision so identical fields can carry evidence into a new release. Evidence supplies the matching field and digest, recording staff actor, timestamp and a review reference of up to 128 bytes. Storage checks reviewed revision and authority, and activates the reviewed snapshot atomically.

Relevant decisions include [exact rules](../../decisions/D18.md), [publication policy](../../decisions/D23.md), [whole-row overrides](../../decisions/D24.md), [reader confirmation](../../decisions/D25.md), [required text](../../decisions/D26.md), [status coverage](../../decisions/D27.md), [local import](../../decisions/D29.md), [launch contexts](../../decisions/D30.md), [answer assembly](../../decisions/D31.md), [draft previews](../../decisions/D32.md), [pinned display metadata](../../decisions/D33.md), and [reviewed content evidence](../../decisions/D34.md).
````

In `docs/architectures/tech-stack.md`, insert this row immediately after `backend-master-data` in the workspace crate table.

```markdown
| `backend-engine-a` | `engine-a/` | host and wasm32 | Pure reading knowledge and evaluation library. [Release validation and readiness](../knowledges/features/engine-a-release-contract.md) use Serde, serde_json, serde_path_to_error and sha2. |
```

Append the following to `docs/knowledges/code-standards.md`.

```markdown
## Patterns from SPEC-003a p1 (reading release data)

- Validate release JSON against the closed typed format before storage. Diagnostics carry schema member paths and array indices. They exclude malformed values, raw unknown member names and file content.
- Use reduced integer fractions in release configuration. Keep record ordering and optional normalization stable when comparing imports or hashing reviewed fields.
- Test synthetic releases in the pure crate on the host. Release import and readiness use the same snapshot type across local and wasm32 callers.

The import, grammar, evidence and readiness tests enforce these patterns.
```

## Green

Verify the inserted documentation links resolve and run the existing crate and workspace checks.

```sh
cargo test --locked -p backend-engine-a
cargo fmt --all --check
```

Both checks exit 0. Send the plan to the Verifier.
