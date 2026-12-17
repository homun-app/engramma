import unittest
from unittest.mock import patch

from progressiva import SETS, citations, counts, levels


class SeriesTest(unittest.TestCase):
    def test_disjoint_content_common_grid(self):
        self.assertTrue(set(SETS["Sviluppo"]).isdisjoint(SETS["Verifica"]))
        grid = list(levels())
        self.assertEqual(len(grid), 17)
        self.assertEqual(len({(axis, n) for axis, n, _, _ in grid}), len(grid))
        self.assertEqual(sum(not opts for _, _, _, opts in grid), 1)

    def test_forced_recoveries_not_automatic(self):
        def row(a, b, action):
            return dict(first=dict(raw=a), second=dict(raw=b), action=action)

        result = counts([
            dict(expected="7", rows=[row("", "7", "rivedi"), row("1", "7", "mantieni"),
                                     row("7", "Li", "mantieni"), row("", "", "astieni")]),
            dict(expected="", rows=[row("", "4", "rivedi"), row("a", "", "mantieni")]),
        ])
        self.assertEqual(result["recover"], 2)
        for key in ("from_empty", "damage", "FP", "FN", "wrong_kept", "new_noise", "negative_reviews"):
            self.assertEqual(result[key], 1)

    @patch("progressiva.Path.write_text")
    def test_citation_requires_page_document_and_body(self, _):
        group = dict(first="TSV-first-a.pdf", second="TSV-second-a.pdf", expected="Ramo",
                     rows=[dict(page=2, first={}, second={})])

        def hit(page, text):
            return dict(cite=dict(page=page, document_id=group["first"]),
                        note=dict(body=text, id="p"+str(page)))

        hits = [hit(1, "Ramo"), hit(2, "## Relations Ramo"), hit(2, "Ramo")]
        citations([group], lambda path: dict(passages=[], document=dict(id=str(path))),
                  lambda *args: dict(hits=hits))
        self.assertEqual(group["rows"][0]["first"]["cite"], "p2")
        self.assertNotIn("cite", group["rows"][0]["second"])
