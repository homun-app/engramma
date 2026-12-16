import unittest

from risorse import advise


class Advice(unittest.TestCase):
    def test_budget_and_installed(self):
        peaks = {"tract_rows": 300, "tessdata_fast": 150}
        sample = dict(pressure=1, swapOut=0, cpu=25, disk=4096,
                      available=1800, installed=list(peaks))
        self.assertIn("Latin", advise(sample, peaks))
        self.assertIn("Fast", advise(dict(sample, available=1400), peaks))
        self.assertIn("Fast", advise(dict(sample, installed=["tessdata_fast"]), peaks))
        self.assertIn("senza OCR", advise(dict(sample, available=1100), peaks))
        self.assertIn("senza OCR", advise(dict(sample, installed=[]), peaks))
        for change in (None, {"pressure": 2}, {"swapOut": 1}, {"cpu": 80}, {"disk": 12}):
            self.assertIn("Rimanda", advise(dict(sample, **change) if change else None, peaks))
