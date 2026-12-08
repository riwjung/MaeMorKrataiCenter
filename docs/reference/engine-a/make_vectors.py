"""Builds vectors.json: golden input/output pairs for porting Engine A (engine_a.py) to Rust.

Every vector is self-contained: its own config, its own card rows and one reading. The card ids
and scores are synthetic (no reader data, no real card scores); texts are placeholders that only
exercise which text is picked. Run from this folder: `python3 make_vectors.py` (no dependencies).
The output is deterministic, so a re-run must give a byte-identical file.
"""

from __future__ import annotations

import itertools
import json
import random
from fractions import Fraction
from pathlib import Path

from engine_a import CardRow, MasterData, Reading, run

OUT = Path(__file__).with_name("vectors.json")
THIRD = Fraction(1, 3)

# Weights and bounds as exact fractions written "num/den" in the JSON. Config A is the 09 default;
# B is the heavier-future proposal still waiting for the reader (11-phase-2-plan, progress item 4).
CONFIGS = {
    "A": {"weights": ("1/5", "1/5", "1/5", "2/5"), "turn_weights": ("1/3", "1/3", "1/3")},
    "B": {"weights": ("1/10", "1/5", "3/10", "2/5"), "turn_weights": ("1/5", "3/10", "1/2")},
}
LADDER = ("4", "11/2", "7")
DELTAS = {"amplify_delta": 2, "cap_delta": 2}
POS = ("p", "q", "r", "x")  # card ids in a vector: past, present, future, expansion


def master(cfg: str, rows: dict, overrides: dict | None = None) -> MasterData:
    c = CONFIGS[cfg]
    return MasterData(
        cards=rows,
        overrides=overrides or {},
        weights=tuple(Fraction(w) for w in c["weights"]),
        turn_weights=tuple(Fraction(w) for w in c["turn_weights"]),
        ladder=tuple(Fraction(b) for b in LADDER),
        **DELTAS,
    )


def row_json(r: CardRow) -> dict:
    return {"score": r.score, "condition": r.condition, "advice": r.advice}


def vector(vid: str, cfg: str, rows: dict, reading: Reading, overrides: dict | None = None, note: str = "") -> dict:
    res = run(master(cfg, rows, overrides), reading)
    expect = {"status": res.status}
    if res.status == "ok":
        expect |= {
            "scores": list(res.scores),
            "role": res.role,
            "advise": res.advise,
            "action": res.action,
            "condition": res.condition,
            "total": res.total,
            "level": res.level,
            "level_before_turn": res.level_before_turn,
        }
    else:
        expect["missing"] = list(res.missing)
    v = {
        "id": vid,
        "config": cfg,
        "cards": [{"card": k[0], "category": k[1], **row_json(r)} for k, r in rows.items()],
        "overrides": [{"card": k[0], "category": k[1], "intent": k[2], **row_json(r)} for k, r in (overrides or {}).items()],
        "reading": {"category": reading.category, "intent": reading.intent, "mode": reading.mode, "cards": list(reading.cards)},
        "expect": expect,
    }
    if note:
        v["note"] = note
    return v


def plain(scores, cat="love", texts=None) -> dict:
    texts = texts or {}
    return {(c, cat): CardRow(s, condition=texts.get((c, "condition"), ""), advice=texts.get((c, "advice"), ""))
            for c, s in zip(POS, scores)}


def exact_total(scores, cfg) -> Fraction:
    return sum((s * Fraction(w) for s, w in zip(scores, CONFIGS[cfg]["weights"])), Fraction(0))


def build() -> list[dict]:
    out: list[dict] = []
    bounds = [Fraction(b) for b in LADDER]

    # 1. The 09 worked examples (same numbers as test_engine_a.py), config A.
    we = {
        ("the-fool", "love"): CardRow(3), ("seven-of-cups", "love"): CardRow(3),
        ("knight-of-wands", "love"): CardRow(7, condition="C-future"), ("justice", "love"): CardRow(6),
        ("the-emperor", "love"): CardRow(9), ("the-tower", "love"): CardRow(2), ("the-moon", "love"): CardRow(3),
        ("eight-of-cups", "love"): CardRow(2), ("temperance", "love"): CardRow(7, condition="C-expansion"),
        ("ace-of-swords", "love"): CardRow(6, advice="A-expansion"),
    }
    ov = {("justice", "love", "commitment"): CardRow(5)}
    trio = ("the-fool", "seven-of-cups", "knight-of-wands")
    out += [
        vector("worked-01-cap", "A", we, Reading("love", "commitment", "verdict", trio + ("justice",)), ov),
        vector("worked-02-amplify", "A", we, Reading("love", "commitment", "verdict", trio + ("the-emperor",)), ov),
        vector("worked-03-turn-after", "A", we, Reading("love", "breakup", "verdict", ("the-tower", "the-moon", "eight-of-cups", "temperance")), ov),
        vector("override-other-intent", "A", we, Reading("love", "reconcile", "verdict", trio + ("justice",)), ov,
               "the override is for commitment only, so the base row (6) applies"),
        vector("missing-score", "A", we, Reading("love", "commitment", "verdict", ("the-fool", "the-star", "knight-of-wands", "justice")), ov),
        vector("advice-mode", "A", we, Reading("love", "direction", "advice", trio + ("ace-of-swords",)), ov),
    ]

    # 2. Edge cases on the role rule and texts, both configs.
    for cfg in CONFIGS:
        cases = {
            "neutral-future-never-turns": (6, 6, 5, 1),
            "neutral-expansion-never-turns": (6, 6, 9, 5),
            "delta-plus-2-amplifies": (5, 5, 6, 8),
            "delta-plus-1-confirms": (5, 5, 6, 7),
            "delta-minus-2-caps": (5, 5, 9, 7),
            "delta-minus-1-confirms": (5, 5, 9, 8),
            "crossing-beats-delta": (5, 5, 6, 4),
            "amplify-at-level-4-stays-4": (10, 10, 8, 10),
            "all-ones": (1, 1, 1, 1),
            "all-tens": (10, 10, 10, 10),
        }
        for name, s in cases.items():
            out.append(vector(f"{cfg}-{name}", cfg, plain(s), Reading("love", "commitment", "verdict", POS)))
        texts = {("r", "condition"): "C-future", ("x", "condition"): "C-expansion", ("x", "advice"): "A-expansion"}
        out.append(vector(f"{cfg}-future-condition-wins", cfg, plain((4, 6, 7, 7), texts=texts), Reading("love", "commitment", "verdict", POS)))
        texts = {("x", "condition"): "C-expansion"}
        out.append(vector(f"{cfg}-expansion-condition-fallback", cfg, plain((4, 6, 7, 7), texts=texts), Reading("love", "commitment", "verdict", POS),
                          note="no future condition, so the expansion condition is used; no advice, so advise is false"))
        out.append(vector(f"{cfg}-advice-without-action", cfg, plain((4, 6, 7, 2)), Reading("love", "direction", "advice", POS)))
        # An intent override on the expansion card, and the same card id in two positions (the draw never
        # does this; the engine does not forbid it).
        rows = {("p", "money"): CardRow(8), ("q", "money"): CardRow(3)}
        out.append(vector(f"{cfg}-override-on-expansion", cfg, rows | {("x", "money"): CardRow(4)},
                          Reading("money", "outcome", "verdict", ("p", "q", "p", "x")),
                          {("x", "money", "outcome"): CardRow(9, advice="A-override")}))

    # 3. Every score combination whose exact total is exactly a ladder bound (the cases binary floats
    #    get wrong), both configs, verdict mode. Totals next to a bound are covered by the random sample.
    for cfg in CONFIGS:
        for s in itertools.product(range(1, 11), repeat=4):
            t = exact_total(s, cfg)
            if t in bounds:
                role_cross = (s[2] - 5) * (s[3] - 5) < 0
                if not role_cross:  # turn_after uses the first three cards only; covered below
                    out.append(vector(f"{cfg}-bound-{''.join(map(str, s))}".replace("10", "T"), cfg, plain(s),
                                      Reading("love", "commitment", "verdict", POS)))
    # turn_after on a bound: first-three total exactly 4, 5.5 or 7 under each config's turn weights.
    for cfg in CONFIGS:
        tw = [Fraction(w) for w in CONFIGS[cfg]["turn_weights"]]
        for s3 in itertools.product(range(1, 11), repeat=3):
            t = sum((a * w for a, w in zip(s3, tw)), Fraction(0))
            if t in bounds and s3[2] != 5:
                x = 1 if s3[2] > 5 else 10
                s = s3 + (x,)
                out.append(vector(f"{cfg}-turn-bound-{''.join(map(str, s))}".replace("10", "T"), cfg, plain(s),
                                  Reading("love", "breakup", "verdict", POS)))

    # 4. A fixed random sample over the whole space, both modes.
    rnd = random.Random(20261208)
    for i in range(300):
        cfg = "A" if i % 2 == 0 else "B"
        s = tuple(rnd.randint(1, 10) for _ in range(4))
        mode = "verdict" if i % 3 else "advice"
        texts = {("x", "advice"): "A-expansion"} if i % 4 == 0 else {}
        out.append(vector(f"{cfg}-random-{i:03d}", cfg, plain(s, texts=texts), Reading("love", "commitment" if mode == "verdict" else "direction", mode, POS)))
    return out


def main() -> None:
    vectors = build()
    ids = [v["id"] for v in vectors]
    assert len(ids) == len(set(ids)), "duplicate vector id"
    doc = {
        "engine": "Engine A reference (engine_a.py), rules v0.2 (docs/context/09-reading-rules-v0.md)",
        "generator": "docs/reference/engine-a/make_vectors.py",
        "arithmetic": "exact: total = sum(score * weight) as a fraction; level from the exact total "
                      "(1 if < 4, 2 if < 11/2, 3 if <= 7, else 4; amplify adds 1 up to 4); "
                      "`total` in expect is that fraction rounded to 2 decimals half up, for display and trace only",
        "configs": {k: {**v, "ladder": LADDER, **DELTAS} for k, v in CONFIGS.items()},
        "count": len(vectors),
        "vectors": vectors,
    }
    # One vector per line keeps the file small and its diffs readable; it is still plain JSON.
    head = json.dumps({k: v for k, v in doc.items() if k != "vectors"}, ensure_ascii=False, indent=1)[:-2]
    body = ",\n".join(json.dumps(v, ensure_ascii=False, separators=(",", ":")) for v in vectors)
    OUT.write_text(f'{head},\n "vectors": [\n{body}\n ]\n}}\n', encoding="utf-8")
    print(f"wrote {OUT.name}: {len(vectors)} vectors")


if __name__ == "__main__":
    main()
