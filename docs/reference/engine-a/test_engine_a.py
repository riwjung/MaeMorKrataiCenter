"""Test vectors for Engine A: the worked examples of docs/context/09 (public, no reader answers)."""

import unittest

from engine_a import CardRow, MasterData, Reading, run

MD = MasterData(
    cards={
        ("the-fool", "love"): CardRow(3, trait="free-spirited"),
        ("seven-of-cups", "love"): CardRow(3),
        ("knight-of-wands", "love"): CardRow(7, condition="if goals and passion match"),
        ("justice", "love"): CardRow(6),
        ("the-emperor", "love"): CardRow(9),
        ("the-tower", "love"): CardRow(2),
        ("the-moon", "love"): CardRow(3),
        ("eight-of-cups", "love"): CardRow(2),
        ("temperance", "love"): CardRow(7, condition="if the recurring fights are resolved"),
        ("ace-of-swords", "love"): CardRow(6, advice="say it directly"),
    },
    overrides={("justice", "love", "commitment"): CardRow(5)},
)


class WorkedExamples(unittest.TestCase):
    def test_case_01_justice_override_caps_at_level_2(self):
        r = run(MD, Reading("love", "commitment", "verdict", ("the-fool", "seven-of-cups", "knight-of-wands", "justice")))
        self.assertEqual((r.scores, r.total, r.role, r.level), ((3, 3, 7, 5), 4.6, "cap", 2))

    def test_case_02_emperor_amplifies_to_level_4(self):
        r = run(MD, Reading("love", "commitment", "verdict", ("the-fool", "seven-of-cups", "knight-of-wands", "the-emperor")))
        self.assertEqual((r.total, r.role, r.level), (6.2, "amplify", 4))

    def test_case_03_temperance_turns_after_a_breakup(self):
        r = run(MD, Reading("love", "breakup", "verdict", ("the-tower", "the-moon", "eight-of-cups", "temperance")))
        self.assertEqual((r.role, r.total, r.level, r.level_before_turn), ("turn_after", 2.33, 1, 1))
        self.assertEqual(r.condition, "if the recurring fights are resolved")

    def test_override_applies_only_to_its_intent(self):
        r = run(MD, Reading("love", "reconcile", "verdict", ("the-fool", "seven-of-cups", "knight-of-wands", "justice")))
        self.assertEqual(r.scores[3], 6)

    def test_missing_score_goes_to_the_owner(self):
        r = run(MD, Reading("love", "commitment", "verdict", ("the-fool", "the-star", "knight-of-wands", "justice")))
        self.assertEqual((r.status, r.missing), ("needs_owner", ("the-star",)))

    def test_advice_mode_has_no_level_and_carries_the_action(self):
        r = run(MD, Reading("love", "direction", "advice", ("the-fool", "seven-of-cups", "knight-of-wands", "ace-of-swords")))
        self.assertEqual((r.level, r.advise, r.action), (None, True, "say it directly"))

    def test_same_input_same_output(self):
        a = Reading("love", "commitment", "verdict", ("the-fool", "seven-of-cups", "knight-of-wands", "the-emperor"))
        self.assertEqual(run(MD, a), run(MD, a))


if __name__ == "__main__":
    unittest.main()
