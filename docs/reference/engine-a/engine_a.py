"""Engine A: reference implementation of the 3+1 reading rules (docs/context/09-reading-rules-v0.md, v0.2).

Pure functions, no reader data inside. Inputs are the master data (card scores, intent overrides,
weights, ladder) and one reading (category, intent, mode, four cards). Output is the substance of
the answer plus a trace (09 Rule 5). The Rust port in backend/client must give the same outputs
on the same test vectors (Phase 2 plan item 7).
"""

from __future__ import annotations

from dataclasses import dataclass, field
from fractions import Fraction
from math import floor

NEUTRAL = 5
POSITIONS = ("past", "present", "future", "expansion")
DEFAULT_WEIGHTS = (0.20, 0.20, 0.20, 0.40)
# Arithmetic is exact (fractions): with binary floats, 7 x (0.2, 0.2, 0.2, 0.4) sums to 7.000000000000001
# and lands on the wrong side of a ladder bound (31 score combinations under the default weights).
# Generic 4-level ladder on "how good for the asker" (09 Rule 2 example for love/commitment).
# Lower bounds, inclusive: level 1 below 4.0, level 2 from 4.0, level 3 from 5.5, level 4 above 7.0.
DEFAULT_LADDER = (4.0, 5.5, 7.0)


@dataclass(frozen=True)
class CardRow:
    score: int
    meaning: str = ""
    condition: str = ""
    advice: str = ""
    trait: str = ""


@dataclass
class MasterData:
    cards: dict  # (card_id, category) -> CardRow
    overrides: dict = field(default_factory=dict)  # (card_id, category, intent) -> CardRow
    weights: tuple = DEFAULT_WEIGHTS
    # turn_after: level from the first three cards. 09 says equal weights; kept configurable.
    turn_weights: tuple = (Fraction(1, 3), Fraction(1, 3), Fraction(1, 3))
    ladder: tuple = DEFAULT_LADDER
    amplify_delta: int = 2
    cap_delta: int = 2


@dataclass
class Reading:
    category: str
    intent: str
    mode: str  # verdict | advice
    cards: tuple  # four card ids: past, present, future, expansion


@dataclass
class Result:
    status: str  # ok | needs_owner
    mode: str
    scores: tuple = ()
    role: str = ""  # amplify | confirm | cap | turn_after
    advise: bool = False  # the 4th card carries an action for this category
    total: float | None = None
    level: int | None = None  # verdict mode only
    level_before_turn: int | None = None  # turn_after: outcome of the first three cards
    action: str = ""
    condition: str = ""
    missing: tuple = ()


def row_for(md: MasterData, card: str, category: str, intent: str) -> CardRow | None:
    return md.overrides.get((card, category, intent)) or md.cards.get((card, category))


def side(score: float) -> int:
    return (score > NEUTRAL) - (score < NEUTRAL)


def expansion_role(md: MasterData, future: int, expansion: int) -> str:
    """09 Rule 3. Checked in order: crosses neutral first, then delta."""
    if side(future) * side(expansion) < 0:
        return "turn_after"
    delta = expansion - future
    if delta >= md.amplify_delta:
        return "amplify"
    if -delta >= md.cap_delta:
        return "cap"
    return "confirm"


def exact(x) -> Fraction:
    """A weight or bound as an exact fraction; floats are read by their decimal text (0.2 is 1/5)."""
    return x if isinstance(x, Fraction) else Fraction(str(x))


def weighted(scores, weights) -> Fraction:
    return sum((Fraction(s) * exact(w) for s, w in zip(scores, weights)), Fraction(0))


def shown(total: Fraction) -> float:
    """Trace value: two decimals, half up (totals are never negative)."""
    return float(Fraction(floor(total * 100 + Fraction(1, 2)), 100))


def ladder_level(md: MasterData, total: Fraction) -> int:
    low, mid, high = (exact(b) for b in md.ladder)
    if total < low:
        return 1
    if total < mid:
        return 2
    if total <= high:
        return 3
    return 4


def run(md: MasterData, reading: Reading) -> Result:
    rows = [row_for(md, c, reading.category, reading.intent) for c in reading.cards]
    missing = tuple(c for c, r in zip(reading.cards, rows) if r is None)
    if missing:  # 09 Rule 1: a missing score is never guessed
        return Result(status="needs_owner", mode=reading.mode, missing=missing)
    scores = tuple(r.score for r in rows)
    role = expansion_role(md, scores[2], scores[3])
    exp_row = rows[3]
    result = Result(
        status="ok",
        mode=reading.mode,
        scores=scores,
        role=role,
        advise=bool(exp_row.advice),
        action=exp_row.advice,
        condition=rows[2].condition or exp_row.condition,
    )
    if reading.mode != "verdict":
        return result
    if role == "turn_after":
        first_three = weighted(scores[:3], md.turn_weights)
        result.total = shown(first_three)
        result.level = ladder_level(md, first_three)
        result.level_before_turn = result.level
        return result
    total = weighted(scores, md.weights)
    level = ladder_level(md, total)
    if role == "amplify":
        level = min(4, level + 1)
    result.total = shown(total)
    result.level = level
    return result
