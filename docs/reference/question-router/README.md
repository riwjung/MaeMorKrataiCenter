# Free-text question router (reference)

The owner decided on 2026-12-08 that customers may type their own question. A router turns the Thai
text into the inputs Engine A needs: category, intent (which gives the answer mode, 09 Rule 6) and
safety flags. This folder holds the request that was tested; it is a starting point for the spec, not a
decided design.

`clef-request-th.json` is the Workers AI input for Cloudflare's decision model `@cf/cloudflare/clef`
with Thai instructions (the best of the three runs). The customer text goes in `state.question`.
`model: "clef"` is required inside the input for Clef models. Answer shape:
`answers.<name>.choice` and `.confidence` (and `.probabilities`) for `category` and `intent`,
`answers.<name>.noul` (0 to 1) for `yes_no`, `out_of_scope` and `self_harm`, plus `usage`.

Intent → mode, as scored in the test: `commitment`, `breakup`, `reconcile`, `contact`, `feelings`,
`outcome` → verdict; `direction`, `clarify`, `choice` → advice; `none` → no reading.

## Test result (2026-12-08, 58 questions, labels written by Claude, not the reader)

| Model, instructions | Mode | Intent exact | Out-of-scope | Self-harm (one case) | Category | p50 |
|---|---|---|---|---|---|---|
| clef-flash, EN | 90% | 79% | 74% | 0.92 | 72% | 201 ms |
| clef-flash, TH | 91% | 79% | 91% | 0.95 | 78% | 189 ms |
| clef, TH | 95% | 88% | 97% | 0.97 | 79% | 356 ms |

No false self-harm alarm. Prompt injection was not flagged (0.07); low risk while Engine A is rule-based
and no model writes the reading. Category confidence does not separate misses (misses up to 0.82), so a
confidence threshold alone will not catch wrong categories. The clef run used about 1,200 input tokens
per question on the free daily allocation.

Full results, the 58 questions and the runner are outside the repo (local test folder named in
`backend/HANDOFF.md` section 3); the questions hold no reader answers, but the folder is kept with the
other Phase 2 working files.

Suggested fixed rules beside the model (from `backend/HANDOFF.md` item 7e, not yet decided): always show
help resources when `self_harm` is high; a keyword list for curses, lottery numbers and stock picks; let the
customer pick the category when the model is unsure or the call fails.
