# Engine A evaluation

The pure `backend-engine-a` crate evaluates a resolved reading against one validated release. It accepts the resolved category, intent and relationship status and explicit card keys in reading order.

Call `baseline` with the past, present and future cards. A ready baseline holds its three exact display texts, selected row keys and scores. Call `expand` with that baseline, the same release and card four. A successful follow-up preserves the baseline and includes the fourth-card explanation, conclusion and trace. The `display_parts` method returns the ordered follow-up text blocks. A turn places the first-three verdict before the fourth-card explanation. Advice carries a concrete action and its target position. It ends with the action. In verdict mode an emitted template slot replaces the corresponding separate text block. A turn keeps the verdict first and supplies the expansion condition when available.

Use `NeedsOwner` for a valid context whose required content is missing. The outcome supplies release record keys and field names for internal diagnosis. The displayed message is the Thai `UNAVAILABLE_ANSWER` constant. An unavailable follow-up carries the original baseline.

`cargo test --locked -p backend-engine-a` covers baseline and expansion display, the exact verdict thresholds and the reference vectors in `docs/reference/engine-a/`. Update rules at the reference source first and regenerate the vectors there. The parity projection follows the reference condition fallback. Display tests separately assert that a turn uses the expansion card's condition.
