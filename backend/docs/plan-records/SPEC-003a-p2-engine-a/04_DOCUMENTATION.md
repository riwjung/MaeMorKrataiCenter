---
model: sonnet
effort: medium
reason: "Records the caller contract and exact arithmetic and parity verification commands."
---

# Document Engine A evaluation

Read [00_OVERVIEW.md](00_OVERVIEW.md) before applying this task. Run the listed commands from `backend/`.

## Deliverable

Create `docs/knowledges/features/engine-a-evaluation.md` with these exact contents.

```markdown
# Engine A evaluation

The pure `backend-engine-a` crate evaluates a resolved reading against one validated release. It accepts the resolved category, intent and relationship status and explicit card keys in reading order.

Call `baseline` with the past, present and future cards. A ready baseline holds its three exact display texts, selected row keys and scores. Call `expand` with that baseline, the same release and card four. A successful follow-up preserves the baseline and includes the fourth-card explanation, conclusion and trace. The `display_parts` method returns the ordered follow-up text blocks. A turn places the first-three verdict before the fourth-card explanation. Advice carries a concrete action and its target position. It ends with the action. In verdict mode an emitted template slot replaces the corresponding separate text block. A turn keeps the verdict first and supplies the expansion condition when available.

Use `NeedsOwner` for a valid context whose required content is missing. The outcome supplies release record keys and field names for internal diagnosis. The displayed message is the Thai `UNAVAILABLE_ANSWER` constant. An unavailable follow-up carries the original baseline.

`cargo test --locked -p backend-engine-a` covers baseline and expansion display, the exact verdict thresholds and the reference vectors in `docs/reference/engine-a/`. Update rules at the reference source first and regenerate the vectors there. The parity projection follows the reference condition fallback. Display tests separately assert that a turn uses the expansion card's condition.
```


Create `docs/architectures/engine-a-evaluation.md` with these exact contents.

```markdown
# Engine A architecture

- **Implementation** [engine-a/src/evaluation.rs](../../engine-a/src/evaluation.rs) evaluates a validated `ReleaseSnapshot` from the crate's knowledge module. It selects an entire override row or one base row and reads display names from the snapshot.
- **Arithmetic** [numerical.rs](../../engine-a/src/evaluation/numerical.rs) compares exact weights and scores to three rational boundaries. A strict crossing of neutral five selects the three-card turn weights first. Exact numerator and denominator go into the trace alongside the two-decimal rounded value.
- **Presentation** Evaluation substitutes checked template tokens. Values are literal text. An optional phrase is emitted when every field in the phrase is available. The function returns typed display and trace components. Customer API orchestration and trace persistence belong to SPEC-003b.
- **Reference checks** [parity.rs](../../engine-a/src/evaluation/parity.rs) exercises the same selection and arithmetic code for all four-card vectors. Presentation tests supply synthetic complete content and assert release pinning and display order.
```


## Verification

Run `git diff --check`. From `backend/`, verify the three paths referenced by the architecture document exist, then run `cargo test --locked -p backend-engine-a`. All checks pass.
