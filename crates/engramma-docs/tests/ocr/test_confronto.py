import unittest

import ricevuta
from confronto import iou, numbers, summary, table


class EngineMetrics(unittest.TestCase):
    def test_page_policy_is_separate_from_search(self):
        def pair(expected, raw, action):
            return {
                "expected": expected,
                "queries": ["q"] if expected else [],
                "ink": None,
            }, {
                "raw": raw,
                "action": action,
                "cer": 0,
                "cite": {"q": "id"} if raw else {},
                "drafts": [],
            }

        s = summary(
            [
                pair("A 07", "A 7", "mantieni"),
                pair("B", "", "astieni"),
                pair("", "noise", "rivedi"),
                pair("", "7", "mantieni"),
            ]
        )
        self.assertEqual(
            [
                s[k]
                for k in (
                    "n",
                    "neg",
                    "silent",
                    "silentNum",
                    "fn",
                    "fp",
                    "review",
                    "hits",
                    "noise",
                )
            ],
            [2, 2, 1, 1, 1, 1, 1, 1, 2],
        )

    def test_numbers_keep_separators_and_repeats(self):
        self.assertEqual(
            numbers("01 01 14,25 17/09/2026"), ["01", "01", "14,25", "17/09/2026"]
        )

    def test_cells_in_place(self):
        text = "\n".join("| " + " | ".join(r) + " |" for r in ricevuta.TABLE)
        self.assertEqual(table(ricevuta.EXPECTED, [(text, None)]), (16, 16, True))
        self.assertEqual(
            table(ricevuta.EXPECTED, [(text.replace("36,90", "0,99"), None)]),
            (15, 16, False),
        )
        self.assertEqual(table(ricevuta.EXPECTED, []), (0, 16, False))

    def test_ink_iou(self):
        self.assertEqual(iou((0, 0, 1, 1), (0, 0, 0.5, 0.5)), 0.25)
        self.assertEqual(iou((0, 0, 0.5, 0.5), (0.5, 0.5, 1, 1)), 0)

    def test_holdout_cells_preserve_missing_quantity(self):
        from verifica import TABLE
        from confronto import queries

        self.assertEqual(queries(TABLE), ["Voce", "Sughero", "Canapa", "Zinco"])
        text = "\n".join(
            "| " + " | ".join(r.split()) + " |" for r in TABLE.splitlines()
        )
        self.assertEqual(table(TABLE, [(text, None)]), (12, 12, True))
        self.assertEqual(
            table(TABLE, [(text.replace(" 17 ", "  "), None)]), (11, 12, False)
        )

    def test_reserve_is_distinct_and_has_two_five_row_tables(self):
        from verifica import RESERVE, SAMPLES
        from confronto import queries

        self.assertEqual(len(RESERVE), 12)
        self.assertEqual(set(RESERVE) & set(SAMPLES), {""})
        self.assertEqual(sum(len(queries(s)) for s in RESERVE), 18)
        self.assertEqual(sum(table(s, [])[1] for s in RESERVE), 30)
