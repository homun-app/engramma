"""Regression cases for evaluation, independent of the installed OCR models."""
import unittest

from ricevuta import EXPECTED, FIELDS, TABLE, TOTAL, assess


def indexed():
    fields = [": ".join(pair) for pair in FIELDS]
    rows = ["| " + " | ".join(row) + " |" for row in TABLE]
    rows.insert(1, "| --- | --- | --- | --- |")
    return "\n".join([*fields, *rows, ": ".join(TOTAL)])


class ReceiptTest(unittest.TestCase):
    def test_exact_and_missing_structure(self):
        self.assertEqual(assess(indexed(), False)["errors"], [])
        self.assertEqual(assess(EXPECTED, False)["errors"], ["Tabella assente o incompleta"])

    def test_silent_substitutions(self):
        changed = indexed().replace("12", "17").replace("17/09", "17/08").replace("82,60", "82,80")
        score = assess(changed, False)
        self.assertEqual((score["quantities"], score["amounts"]), (2, 5))
        errors = score["errors"]
        self.assertEqual(len(errors), 3)
        for value in ("12", "17/09/2026", "82,60"):
            self.assertTrue(any(value in error for error in errors))

    def test_correct_total_can_hide_missing_row(self):
        photo = "\n".join(line for line in indexed().splitlines() if "Vaso" not in line)
        score = assess(photo.replace("36,90", "0,99"), False)
        self.assertEqual((score["quantities"], score["amounts"]), (2, 3))
        self.assertIn("Articolo non trovato · Vaso", score["errors"])
        self.assertIn("Riga attesa · Vaso 7 11,80 82,60", score["errors"])
        self.assertIn("Riga attesa · Piatto 18 2,05 36,90", score["errors"])
        self.assertFalse(score["order"])

    def test_reordered_rows(self):
        lines = indexed().splitlines()
        lines[5], lines[6] = lines[6], lines[5]
        self.assertFalse(assess("\n".join(lines), False)["order"])

    def test_missing_and_duplicate_layer(self):
        self.assertEqual(assess(indexed()+"\nArchivio Olmo", True)["errors"], [])
        errors = assess("Ricevuta LAGUNA583\n"+indexed(), True)["errors"]
        self.assertIn("LAGUNA583 · 2 occorrenze invece di 1", errors)
        self.assertIn("Olmo · 0 occorrenze invece di 1", errors)


if __name__ == "__main__":
    unittest.main()
