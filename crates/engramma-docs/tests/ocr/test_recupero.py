import unittest

from recupero import decide


class RecoveryTest(unittest.TestCase):
    def test_existing_text_is_never_replaced(self):
        self.assertEqual(decide("7", "1"), "primo")

    def test_never_accept_unconfirmed_new_text(self):
        self.assertEqual(decide("", "4"), "rivedi")
        self.assertEqual(decide("", "Larice"), "rivedi")

    def test_empty_retry(self):
        self.assertEqual(decide("", ""), "astieni")

    def test_strong_but_wrong_word_still_needs_review(self):
        from unittest.mock import patch
        from recupero import retries

        tsv = ("header\n1\t1\t0\t0\t0\t0\t0\t0\t100\t200\t-1\t\n"
               "5\t1\t1\t1\t1\t1\t10\t20\t10\t10\t94\t4\n")
        first = dict(raw="", rotate=0)
        with patch("recupero.Path.read_text", return_value=tsv):
            runs = list(retries("page", first, lambda *args: (10, 4)))
        self.assertEqual(len(runs), 4)
        for retry, passages in runs:
            self.assertEqual(retry["decision"], "rivedi")
            self.assertEqual(retry["proposal"]["both"], 1)
            self.assertEqual(passages, [("4", [.1, .1, .2, .15])])
            self.assertEqual(retry["rss"], 4)
        self.assertEqual([r["ms"] for r, _ in runs], [10, 20, 20, 20])
