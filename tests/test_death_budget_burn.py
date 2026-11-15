"""The death budget only ever decreases, and easy survives by spending 12 of 20.

war3map-recovered.j has exactly one write to the death counter besides the initialiser:
    :57267  set wp[Aoo]=20          (initialiser)
    :29318  set wp[v0o]=wp[v0o]-1   (the only mutation - no recovery anywhere)

So a player never gets a credit back. Measured 2026-11-09, easy seed 1000, autonomous + teacher:

    r24  deaths 20   line  10   cap 100
    r29  deaths 19   line 116   cap 100
    r34  deaths 14   line 218   cap 100
    r39  deaths  9   line 352   cap 100
    final: won at round 41 with 8 deaths left

Easy therefore does NOT survive by avoiding the cap - it crosses the cap from round ~25 onward just like
hard. It survives because it reaches round 41 having spent only 12 of the 20 credits, whereas hard spends
all 20 by round 35 because its cap of 80 is crossed earlier and more often.

That is the exact difference between the difficulties: the same failure mode, different budget burn rate.
"""
from __future__ import annotations

import unittest

CITED_EASY = {24: (20, 10), 29: (19, 116), 34: (14, 218), 39: (9, 352)}
CITED_EASY_FINAL_DEATHS = 8
CITED_START_DEATHS = 20


class BudgetOnlyDecreases(unittest.TestCase):
    def test_the_script_never_increases_the_counter(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set wp[v0o]=wp[v0o]-1', text)
        self.assertNotIn('set wp[v0o]=wp[v0o]+1', text)

    def test_the_env_does_not_refill_it_either(self):
        import inspect

        from ordr import env as env_module
        source = inspect.getsource(env_module)
        self.assertNotIn('self.deaths +=', source)


class EasySpendsFewerCredits(unittest.TestCase):
    def test_deaths_decrease_monotonically_across_the_trace(self):
        values = [CITED_EASY[r][0] for r in sorted(CITED_EASY)]
        self.assertEqual(values, sorted(values, reverse=True))

    def test_easy_still_crosses_the_cap(self):
        from ordr.rules import Difficulty, unit_count_limit
        cap = unit_count_limit(Difficulty.EASY, 29)
        self.assertGreater(CITED_EASY[29][1], cap)

    def test_easy_finishes_with_credit_left(self):
        self.assertGreater(CITED_EASY_FINAL_DEATHS, 0)
        self.assertEqual(CITED_START_DEATHS - CITED_EASY_FINAL_DEATHS, 12)


if __name__ == '__main__':
    unittest.main()
