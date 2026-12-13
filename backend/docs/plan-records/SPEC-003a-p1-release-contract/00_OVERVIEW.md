# SPEC-003a p1 · Release contract

- **Spec** [Engine A Core and Knowledge Data](../../specs/SPEC-003a-engine-a-knowledge-data.md)
- **Shared Contract** [SPEC-003a estimate, §3](../SPEC-003a/SPEC-003a-ESTIMATE.md#3-shared-contract)
- **Created** 2026-12-09
- **Status** Execution complete · Verification pending

## Objective

Create the pure host and wasm32 `backend-engine-a` library. Its knowledge module validates closed v1 JSON, exposes release-local metadata and whole-row fallback, normalizes typed data for repeat imports, and identifies which fields lack current reader confirmation. Structurally valid drafts may be incomplete. The readiness function applies the stricter publication rules to a chosen release and the evidence supplied for it.

## Battleground

[Closed JSON validation](../../battlegrounds/SPEC-003a-p1-release-contract/03-release-json-validation/debate.md) selects typed Serde validation with a streaming check for named objects and arrays. Type and structure errors map to record and field diagnostics without input contents.

## Interface Ledger

| Task | Writes | Exports | Consumes |
| --- | --- | --- | --- |
| [01](01_KNOWLEDGE_TYPES.md) | `Cargo.toml`, `Cargo.lock`, `engine-a/Cargo.toml`, `engine-a/src/lib.rs`, `engine-a/src/knowledge.rs`, `engine-a/src/knowledge/types.rs`, `engine-a/tests/types.rs` | `backend_engine_a::knowledge`; `ReleaseId`, `CardKey`, `StatusKey`, `Category`, `Intent`, `AnswerMode`, `Position`, `ExpansionRole`, `TemplateKey`, `TemplateField`; enum `ALL: &'static [Self]`, `as_str(self) -> &'static str`, and checked string `as_str(&self) -> &str`; all implement `FromStr<Err = &'static str>` and `Display`. `Level::new(u8) -> Option<Level>`, `Score::new(u8) -> Option<Score>`, each with `get(self) -> u8`; `ContextKey { category: Category, intent: Intent }`, `ReadingContext { key: ContextKey, status: Option<StatusKey> }`; `RowKey::Base(CardKey, Category)`, `RowKey::Override(CardKey, ContextKey)`, `record(&self) -> String` and `Display`; `Diagnostic { code: DiagnosticCode, record: String, field: String }` and `Diagnostic::new(DiagnosticCode, impl Into<String>, impl Into<String>) -> Diagnostic`. | Shared Contract §3.1 and the locked workspace toolchain. |
| [02](02_RULES_AND_TEMPLATE_GRAMMAR.md) | `engine-a/src/knowledge.rs`, `engine-a/src/knowledge/grammar.rs`, `engine-a/tests/grammar.rs` | `WeightSet<N> { numerators: [u32; N], denominator: u32 }` and `checked([u32; N], u32) -> Option<Self>`; `Fraction { numerator: u32, denominator: u32 }`; `Rules { four_weights: Option<WeightSet<4>>, turn_weights: Option<WeightSet<3>>, bounds: Option<[Fraction; 3]> }` and `checked_bounds([Fraction; 3]) -> Option<[Fraction; 3]>`; `Template { parts: Option<Vec<TemplatePart>>, advice_target: Option<Position> }`, `Template::parse(TemplateKey, Option<&str>, Option<Position>) -> Result<Template, &'static str>`; `TemplatePart::Literal(String)`, `Field(TemplateField)`, `Optional(Vec<TemplatePart>)`; `TemplateKey::is_expansion(self) -> bool`. | Task 01 positions and template enums. D18 and D31. |
| [03](03_RELEASE_IMPORT.md) | `Cargo.lock`, `engine-a/Cargo.toml`, `engine-a/src/knowledge.rs`, `engine-a/src/knowledge/{shape,snapshot,wire}.rs`, `engine-a/tests/import.rs` | `parse_release_json(&[u8]) -> Result<ReleaseSnapshot, Vec<Diagnostic>>`; `ReleaseSnapshot::id(&self) -> &ReleaseId`, `canonical_json(&self) -> Vec<u8>`, `card_name(&self, &CardKey) -> Option<&str>`, `supports_status(&self, &StatusKey) -> bool`, `status_label(&self, &StatusKey) -> Option<&str>`, `mode_for(&self, ContextKey) -> Option<AnswerMode>`, `effective_row(&self, &CardKey, ContextKey) -> Option<(&RowKey, &CardRow)>`, `template(&self, TemplateKey) -> Option<&Template>`, `verdict(&self, ContextKey, Level) -> Option<&str>`, `rules(&self) -> &Rules`; `CardRow::score(&self) -> Option<Score>`, `text(&self, Option<&StatusKey>) -> Option<&CardText>`; `CardText` with public `keyword`, `meaning`, `condition`, `person_trait`, `advice` fields of type `Option<String>`. | Tasks 01–02; `serde_json` and `serde_path_to_error` from the lockfile; D24, D29, D32, D33. |
| [04](04_FIELD_EVIDENCE.md) | `Cargo.lock`, `engine-a/Cargo.toml`, `engine-a/src/knowledge.rs`, `engine-a/src/knowledge/{evidence,snapshot}.rs`, `engine-a/tests/evidence.rs` | `FieldKey { record: String, field: String }`; `Evidence { field: FieldKey, value_digest: [u8; 32], actor_id: String, confirmed_at_unix_ms: i64, review_ref: String }`; `ReleaseSnapshot::field_digest(&self, &FieldKey) -> Option<[u8; 32]>`. | Task 03 validated normalized document, locked `sha2`; D25, D34. |
| [05](05_PUBLICATION_READINESS.md) | `engine-a/src/knowledge.rs`, `engine-a/src/knowledge/snapshot.rs`, `engine-a/src/knowledge/readiness.rs`, `engine-a/src/knowledge/readiness/launch_deck.rs`, `engine-a/tests/readiness.rs` | `publication_issues(snapshot: &ReleaseSnapshot, evidence: &[Evidence], first_publication: bool) -> Vec<Diagnostic>`. | Tasks 01–04 and checked-in `seed/cards.json` IDs for the frozen launch deck; D23–D27, D30–D34. |
| [06](06_DOCUMENTATION.md) | `docs/knowledges/features/engine-a-release-contract.md`, `docs/architectures/tech-stack.md`, `docs/knowledges/code-standards.md` | Release v1 format, API entry points, evidence framing and readiness rules. | Tasks 01–05 and documented Rust tooling. |

`DiagnosticCode` exports `InvalidValue`, `DuplicateKey`, `InvalidReference`, `Missing` and `Unconfirmed`. All public code in the ledger is re-exported through `backend_engine_a::knowledge`.

## Cross-Plan Assumptions

- p2 uses the `knowledge` types and snapshot accessors and registers `pub mod evaluation;` after p1. Templates expose parsed parts. Rendering substitutes strings as literal data. `advice` and `verdict` placeholders occur only inside optional expansion groups. Evaluation owns answer availability and exact totals, roles and ladder levels.
- p3 uses validated `canonical_json()` for byte identity and round-trip rehydration. It passes the current reviewed revision's evidence to `publication_issues`, determines the first-publication flag from storage, enforces revision and active generation atomically, and verifies D1 capacity for the 16 MiB input limit.
- A first-publication test that fills the deck uses the 78 IDs frozen from `seed/cards.json`. After first publication, readiness checks the selected release's 78-card deck and enabled pairs. Previously published release metadata stays in its own snapshot even when the catalog changes.
- `publication_issues(snapshot, &[], first_publication)` supplies `Unconfirmed` keys for all present fields requiring confirmation. Missing variants with no text record are reported by the first missing status key per effective row. Presence and evidence checks cover every supplied, selected variant.

## Proto-Spec Candidates

None.

## Task Manifest

1. [x] [01_KNOWLEDGE_TYPES.md](01_KNOWLEDGE_TYPES.md) `sonnet/medium`
2. [x] [02_RULES_AND_TEMPLATE_GRAMMAR.md](02_RULES_AND_TEMPLATE_GRAMMAR.md) `sonnet/medium`
3. [x] [03_RELEASE_IMPORT.md](03_RELEASE_IMPORT.md) `sonnet/medium`
4. [x] [04_FIELD_EVIDENCE.md](04_FIELD_EVIDENCE.md) `sonnet/medium`
5. [x] [05_PUBLICATION_READINESS.md](05_PUBLICATION_READINESS.md) `sonnet/medium`
6. [x] [06_DOCUMENTATION.md](06_DOCUMENTATION.md) `haiku/low`

Run the tasks in order after an `ALIGNED` plan audit. Each Executor reads this overview and applies one task. The documentation task hands off to the Verifier.
