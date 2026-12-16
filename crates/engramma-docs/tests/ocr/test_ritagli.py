import unittest
from pathlib import Path
from unittest.mock import Mock

from verifica import BLIND, RESERVE, SAMPLES


def row(y, columns):
    return [("item", x, y, x + 0.08, y + 0.04) for x in columns]


class Fixtures(unittest.TestCase):
    def test_blind_split(self):
        positive = list(filter(bool, BLIND))
        self.assertEqual(len(set(positive)), 10)
        self.assertFalse(set(positive).intersection(RESERVE + SAMPLES))


try:
    from ritagli import supplement
except ModuleNotFoundError:
    supplement = None


@unittest.skipUnless(supplement, "use the model environment")
class Retry(unittest.TestCase):
    def setUp(self):
        self.lines = [row(y, [0.1, 0.4, 0.7]) for y in [0.2, 0.3, 0.4]]

    def test_no_second_call_on_complete_table(self):
        second = Mock()
        self.assertIsNone(supplement(self.lines, [], second))
        second.assert_not_called()

    def test_insert_unique_only(self):
        word = self.lines[-1].pop(1)
        self.assertEqual(supplement(self.lines, [], lambda: [(word, 0.9)] * 2), 0)
        self.assertEqual(supplement(self.lines, [], lambda: [(word, 0.9)]), 1)
        self.assertEqual(self.lines[-1][1], word)

    def test_no_overlap_or_other_row(self):
        self.lines[-1].pop(1)
        options = [self.lines[0][1], ("wide", 0.4, 0.4, 0.8, 0.45)]
        self.assertEqual(
            supplement(self.lines, [], lambda: [(w, 0.9) for w in options]), 0
        )

    @unittest.skipUnless(Path("crop.dylib").exists(), "run from target/motori")
    def test_border_and_rotation(self):
        import numpy as np

        from ritagli import crop

        image = np.arange(60, dtype=np.uint8).reshape(5, 4, 3)
        box = np.array([[-1, 0], [1, 0], [1, 5], [-1, 5]], dtype=np.float32)
        np.testing.assert_array_equal(crop(image, box), np.rot90(image[:, [0, 0]]))
        self.assertTrue((crop(image, box, "white")[1] == 255).all())
