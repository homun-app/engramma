import unittest

from topologia import adjacency, score


class Topology(unittest.TestCase):
    def setUp(self):
        self.ref = {
            "rows": [["Zona", "Scorte", "*"], ["Mare", "_", "03"]],
            "box": [0, 0, 1, 1],
        }
        self.read = {
            "drafts": [
                (
                    "| Zona | Scorte |  |\n| --- | --- | --- |\n| Mare |  | 03 |",
                    self.ref["box"],
                )
            ]
        }

    def test_spanning_cell_is_not_a_blank(self):
        result = score(self.ref, self.read)
        self.assertEqual(
            (result["linked"], result["blanks"], result["structure"]), (1, 1, 0)
        )
        result = score(self.ref, dict(self.read, spans=[[0, 2]]))
        self.assertEqual((result["full"], result["cells"], result["adj"]), (1, 5, 6))
        self.assertEqual(len(adjacency([["A", "*"], ["B", "*"]])), 1)

    def test_header_loss_keeps_association(self):
        read = {"drafts": [("| Mare |  | 03 |", self.ref["box"])]}
        result = score(self.ref, read)
        self.assertEqual((result["header"], result["linked"]), (0, 1))
        for row in ["| Mare | 03 |  |", "| Luna |  | 03 |", "| Mare |  | 3 |"]:
            self.assertEqual(
                score(self.ref, {"drafts": [(row, self.ref["box"])]})["linked"], 0
            )

    def test_controls(self):
        self.assertEqual(score({"rows": []}, self.read)["tableFP"], 1)
        self.assertEqual(score(self.ref, {"drafts": []})["tableFN"], 1)


class Regions(unittest.TestCase):
    def test_vertical_merge(self):
        self.assertEqual(len(adjacency([["A", "B"], ["^", "C"]])), 3)
        ref = dict(rows=[["A", "B"], ["^", "C"]], heads=2, box=None)
        result = score(ref, {"drafts": [("| A | B |\n|  | C |", [])]})
        self.assertEqual(
            (result["header"], result["structure"], result["total"]), (0, 0, 3)
        )

    def test_match_once_and_count_form(self):
        from topologia import multiple

        a, b = [0, 0, 1, 0.4], [0, 0.5, 1, 1]
        table = "| A | B |\n| X | 12 |"
        ref = dict(rows=[["A", "B"], ["X", "12"]], box=a)
        s = multiple(
            [ref, dict(rows=[], box=b)],
            dict(drafts=[(table, a), (table, a), (table, b)]),
        )
        self.assertEqual(
            (s["full"], s["linked"], s["extraTables"], s["tableFP"]), (1, 1, 2, 1)
        )

    def test_no_loss_with_overlapping_regions(self):
        import numpy as np
        from regioni import split

        tokens = [("A", 0, 0, 0.2, 0.2), ("B", 0.7, 0.7, 0.9, 0.9)]
        drafts, _ = split(
            np.zeros((40, 40)), [tokens], [[0, 0, 0.5, 0.5]] * 2, lambda _: None
        )
        self.assertEqual([s for s, _ in drafts], ["A", "B"])

    def test_explicit_region(self):
        import numpy as np
        from seleziona import select

        page = np.zeros((2100, 1500, 3), dtype="uint8")
        self.assertEqual(select(page, lambda *_: []), [])
        self.assertEqual(
            select(page, lambda *_: [(50, 70, 400, 350)]), [[0.1, 0.1, 0.9, 0.6]]
        )

    def test_narrow_form_grid(self):
        from topologia import multiple

        result = multiple(
            [dict(rows=[], box=[0, 0, 1, 1])],
            dict(drafts=[("| A | B |", [0.1, 0.1, 0.4, 0.4])]),
        )
        self.assertEqual((result["formIoU"], result["tableFP"]), (0, 1))
