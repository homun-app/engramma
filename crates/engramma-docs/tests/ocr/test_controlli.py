import unittest

from controlli import check

HEADER = "| Articolo | Pezzi | Prezzo | Importo |"
ROW = "| Libro | 3 | 0,10 | 0,30 |"


def audit(body=ROW, total="0,30", scores=None, header=HEADER):
    return check([dict(id="a", text=header+"\n"+body),
                  dict(id="b", text="Totale\n\n"+total)], scores)


class Checks(unittest.TestCase):
    def test_exact_cents_and_variable_row_count(self):
        self.assertEqual(audit()["alerts"], [])
        self.assertEqual(audit(ROW+"\n"+ROW, "0,60")["alerts"], [])

    def test_confidence_can_flag_correct_values(self):
        report = audit(scores={"3": 69, "0,10": 70})
        self.assertEqual([a["kind"] for a in report["alerts"]], ["confidence"])

    def test_mismatch_and_links(self):
        report = audit("| Piatto | 18 | 2,05 | 0,99 |", "158,50", {"0,99": 0})
        self.assertEqual([a["kind"] for a in report["alerts"]], ["confidence", "product", "sum"])
        self.assertIn("36,90", report["alerts"][1]["message"])
        self.assertEqual(report["table"], "a")
        self.assertEqual(report["total"], "b")

    def test_omission_is_not_identifiable(self):
        self.assertEqual([a["kind"] for a in audit(total="3,30")["alerts"]], ["sum"])
        # A dropped row and an equally reduced total evade the checks.
        self.assertFalse(audit()["alerts"])

    def test_no_partial_sum(self):
        for row in ["| Libro | 3 | 0,10 |", "| Libro | 3 | 0,10 | O,30 |", ""]:
            self.assertEqual(len(audit(row)["alerts"]), 1)
            self.assertIsNone(audit(row)["sum"])

    def test_unknown_header_or_total(self):
        self.assertEqual(audit(header=ROW)["alerts"][0]["kind"], "structure")
        self.assertEqual(audit(total="n")["alerts"][0]["kind"], "total")
        self.assertTrue(check([])["alerts"])

    def test_invoice_limit(self):
        header = "| Descrizione | Quantita | Importo |"
        for value, expected in [("4", []), ("È", ["format"]), ("0", ["format"])]:
            report = audit(f"| Penna | {value} | 0,30 |", header=header)
            self.assertFalse(report["unit"])
            self.assertEqual([a["kind"] for a in report["alerts"]], expected)
        self.assertEqual(audit("| Penna | 4 | 0,30 |", scores={"4": 48},
                               header=header)["alerts"][0]["kind"], "confidence")
