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
