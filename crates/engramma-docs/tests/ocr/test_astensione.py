import unittest

from astensione import proposal


class ProposalTest(unittest.TestCase):
    def test_empty_and_symbols(self):
        for tokens in ([], [("|", 95, .01), ("&", 80, .02)]):
            self.assertEqual(proposal(tokens)["action"], "astieni")

    def test_one_digit_or_word_is_enough(self):
        for token in ("7", "È", "0,99"):
            self.assertEqual(proposal([(token, 70, .1)])["action"], "mantieni")

    def test_signals_must_agree_on_same_box(self):
        for tokens in ([("A", 69, .02)], [("7", 90, .11)],
                       [("A", 69, .02), ("7", 90, .11)]):
            self.assertEqual(proposal(tokens)["action"], "rivedi")

    def test_large_weak_text_is_at_risk(self):
        self.assertEqual(proposal([("A", 20, .3)])["action"], "astieni")

    def test_repeated_tokens_count_separately(self):
        result = proposal([("7", 10, .2), ("7", 90, .04)])
        self.assertEqual(result["action"], "mantieni")
        self.assertEqual(result["eligible"], 2)
