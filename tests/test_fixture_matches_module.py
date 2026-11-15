"""A groundtruth fixture is only evidence if it records the code it was measured against.

Both fixtures carry `episode_module_sha256`, the hash of `ordr/episode.py` at generation time. Nothing
asserted it before this test, and the recorded values had drifted from the live module: the boundary
fixture named 9ce3e8214ab00b7b while the module was 93bc9b215c117d59, and the split fixture carried no
hash at all. A fixture measured against a different module proves nothing about the current one, so the
drift has to fail loudly instead of sitting in a file that still "passes".

Regenerate both fixtures with the module they describe:
    python tests/fixtures/round_boundary_gen.py tests/fixtures/round_boundary_groundtruth.json
    python tests/fixtures/round_split_groundtruth_gen.py tests/fixtures/round_split_groundtruth.json

`round_boundary_gen.py` also records two cases that drive the env through its legacy auto-spend switches
(`policy_autoshop_on_1000`, `policy_autoresearch_on_1001`). Those switches are refused for the
`autonomous` profile (`env.py` requires `control_mode='policy'` with both off), so the cases exercise
compatibility paths only and are not a production regression baseline. They are kept because they pin
that refusal, not because automated spending is a modelled player behaviour.
"""
import hashlib
import json
import unittest
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent / 'fixtures'
MODULE = Path(__file__).resolve().parent.parent / 'ordr' / 'episode.py'


def _module_sha():
    return hashlib.sha256(MODULE.read_bytes()).hexdigest()


class FixtureMatchesTheCodeItDescribes(unittest.TestCase):
    def _load(self, name):
        return json.loads((FIXTURES / name).read_text(encoding='utf8'))

    def test_boundary_fixture_records_the_current_module(self):
        recorded = self._load('round_boundary_groundtruth.json').get('episode_module_sha256')
        self.assertTrue(recorded, 'round_boundary_groundtruth.json records no module hash')
        self.assertEqual(recorded, _module_sha(),
                         'round_boundary_groundtruth.json was generated against a different ordr/episode.py; '
                         'regenerate it instead of trusting its numbers')

    def test_split_fixture_records_the_current_module(self):
        recorded = self._load('round_split_groundtruth.json').get('source_episode_sha256')
        self.assertTrue(recorded, 'round_split_groundtruth.json records no module hash')
        self.assertEqual(recorded, _module_sha(),
                         'round_split_groundtruth.json was generated against a different ordr/episode.py; '
                         'regenerate it instead of trusting its numbers')

    def test_the_two_fixtures_agree_on_the_module(self):
        a = self._load('round_boundary_groundtruth.json')['episode_module_sha256']
        b = self._load('round_split_groundtruth.json')['source_episode_sha256']
        self.assertEqual(a, b, 'the two fixtures were generated against different modules')

    def test_boundary_cases_still_carry_the_cited_cap_semantics(self):
        cases = self._load('round_boundary_groundtruth.json')['cases']
        at_limit = cases['spawn_boundary_at_limit_1003'][-1]
        below = cases['spawn_boundary_below_limit_1003'][-1]
        self.assertTrue(at_limit['lost'], 'a line at the unit-count limit must lose')
        self.assertEqual(at_limit['deaths'], 0, 'an at-limit line loses on the count, not on deaths')
        self.assertFalse(below['lost'], 'a line one under the limit must survive the round')
        self.assertEqual(below['deaths'], 20, 'the surviving case spends no death credits')

    def test_boundary_fixture_keeps_the_auto_spend_refusal_cases(self):
        cases = self._load('round_boundary_groundtruth.json')['cases']
        self.assertIn('policy_autoshop_on_1000', cases)
        self.assertIn('policy_autoresearch_on_1001', cases)
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        with self.assertRaises(ValueError):
            env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                      auto_shop=True, auto_research=False)
        with self.assertRaises(ValueError):
            env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                      auto_shop=False, auto_research=True)


if __name__ == '__main__':
    unittest.main()
