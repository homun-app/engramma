"""Small geometry checks without a Tesseract installation."""
import unittest

from diretto import original, parse, structure


class DirectTest(unittest.TestCase):
    def test_inverse_rotation(self):
        for angle, box in [(0, [.1, .2, .4, .6]), (90, [.2, .6, .6, .9]),
                           (180, [.6, .4, .9, .8]), (270, [.4, .1, .8, .4])]:
            self.assertEqual(original([.1, .2, .4, .6], angle), box)

    def test_repeated_line_number_and_non_square_page(self):
        tsv = """header
1 1 0 0 0 0 200 400 1000 500 -1 -
5 1 1 1 1 1 100 50 100 50 95 Nome
5 1 1 1 1 2 500 50 100 50 95 Ada
5 1 1 2 1 1 100 150 100 50 95 Fine"""
        scores = {}
        lines = parse(tsv.replace(" ", "\t"), scores)
        self.assertEqual(scores["Ada"], 95)
        scores = {}
        parse(tsv.replace("Fine", "Ada").replace(" ", "\t"), scores)
        self.assertIsNone(scores["Ada"])
        self.assertEqual(structure(lines, 90), [
            ("Nome: Ada", [.1, .4, .2, .9]), ("Fine", [.3, .8, .4, .9])])

    def test_column_alignment(self):
        lines = [[(word, x, y, x+.08, y+.05) for word, x in zip(row, [.1, .3, .6])]
                 for row, y in zip([["A", "B", "C"], ["a", "1", "3,40"], ["b", "2", "7,90"]],
                                   [.1, .2, .3])]
        table, = structure(lines, 0)
        self.assertIn("| b | 2 | 7,90 |", table[0])
        self.assertEqual(table[1], [.1, .1, .68, .35])
        lines[2][-1] = ("7,90", .8, .3, .88, .35)
        self.assertEqual(len(structure(lines, 0)), 3)


if __name__ == "__main__":
    unittest.main()
