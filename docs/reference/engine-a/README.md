# Engine A reference and test vectors

The reference implementation of the 3+1 reading rules v0.2 ([09](../../context/09-reading-rules-v0.md)),
and golden test vectors for the Rust port in `backend/` (Phase 2 plan item 7, [11](../../context/11-phase-2-plan.md)).
This folder holds no reader data: the engine is pure, the vectors use synthetic card ids and scores, and
the texts in them are placeholders.

| File | What it is |
|---|---|
| `engine_a.py` | Reference Engine A: master data + one reading → scores, 4th-card role, total, ladder level, action, condition, or `needs_owner` for a missing score |
| `test_engine_a.py` | The 09 worked examples as unit tests: `python3 test_engine_a.py` |
| `make_vectors.py` | Builds `vectors.json` from `engine_a.py`: `python3 make_vectors.py` (standard library only, deterministic) |
| `vectors.json` | 1,211 self-contained vectors: the 09 worked examples, role and text edge cases, every score combination whose total is exactly a ladder bound under config A or B, and 300 seeded random readings in both modes |

## Exact arithmetic

Totals are compared with the ladder bounds as exact fractions. With binary floats,
7 × (0.2, 0.2, 0.2, 0.4) sums to 7.000000000000001 and lands on level 4 instead of level 3. Scores are whole
numbers and weights are tenths, so totals land exactly on a bound often: 31 score combinations under
config A, 6 under config B and 18 first-three combinations under equal turn weights flip with floats.
A float version of this engine fails 53 of the 1,211 vectors.

For the port: store each weight set as whole numbers over one denominator (for example `20, 20, 20, 40 / 100`
or `1, 1, 1 / 3`) and compare `sum(score × weight) × bound_den` with `bound_num × weight_den` in integers.
`expect.total` is the exact total rounded to two decimals, half up; it is for the trace only, never for the level.

## Vector format

```json
{"id": "B-bound-7777", "config": "B",
 "cards": [{"card": "p", "category": "love", "score": 7, "condition": "", "advice": ""}, ...],
 "overrides": [{"card": "x", "category": "money", "intent": "outcome", "score": 9, "condition": "", "advice": "A-override"}],
 "reading": {"category": "love", "intent": "commitment", "mode": "verdict", "cards": ["p", "q", "r", "x"]},
 "expect": {"status": "ok", "scores": [7, 7, 7, 7], "role": "confirm", "advise": false, "action": "",
            "condition": "", "total": 7.0, "level": 3, "level_before_turn": null}}
```

`config` names an entry of the top-level `configs` (weights, turn weights, ladder bounds as `"num/den"`
strings, amplify and cap deltas). A `needs_owner` vector has `expect: {"status": "needs_owner", "missing": [...]}`.

## Changing the rules

Change `engine_a.py` first, run `test_engine_a.py`, re-run `make_vectors.py`, and explain the `vectors.json`
diff in the commit. The Rust port then follows the vectors, never the other way round. The development
evaluator that runs this engine on the reader's 40 cases stays outside the repo (reader data); its copy of
`engine_a.py` must match this one.

Not covered here: per-category ladders and per-intent weights (proposed in [10](../../context/10-reading-master-data.md),
not yet in the reference), answer text assembly (templates, love texts per situation), and the question router.
