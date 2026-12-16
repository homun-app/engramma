import unittest
from slanet import decode, restore


class TestCells(unittest.TestCase):
    def test_both(self):
        rows, heads, anchors = decode(
            '<thead><tr><td rowspan="2"></td><td colspan="2"></td></tr><tr><td></td><td></td></tr></thead>'
        )
        self.assertEqual(rows, [["", "", "*"], ["^", "", ""]])
        self.assertEqual(heads, 2)
        self.assertEqual(anchors, [(0, 0), (0, 1), (1, 1), (1, 2)])

    def test_inverse(self):
        self.assertEqual(
            restore([0, 0, 0.5, 0, 0.5, 0.25, 0, 0.25], 400, 100, 50, 1000, 500),
            [0.1, 0.1, 0.3, 0.3],
        )

    def test_bad_span(self):
        with self.assertRaises(ValueError):
            decode('<tr><td rowspan="2"></td></tr>')
