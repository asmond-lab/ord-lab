"""Step37 item 4: e017/e019 are held units the player opens (policy actions), not instant grants."""
import unittest
from pathlib import Path

from ordr import episode as ep
from ordr import linear_policy as lp
from tests.test_wildcard_autonomy import auto_env
from ordr.env import EpisodeEnv

ROOT = Path(__file__).resolve().parents[1]
J = (ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j').read_text(encoding='utf-8', errors='replace').split('\n')


def rect(name):
    line = next(l for l in J if l.startswith(f'set {name}=Rect('))
    return tuple(float(x) for x in line[line.index('(') + 1:line.index(')')].split(','))


def disjoint(a, b):
    return a[2] < b[0] or b[2] < a[0] or a[3] < b[1] or b[3] < a[1]


class Held(unittest.TestCase):
    def test_spawn_rects_are_outside_the_open_rects(self):
        self.assertIn('call ScF(gc,QAt)', J[83716 - 1]); self.assertIn('call ScF(uc,IAt)', J[83768 - 1])
        self.assertTrue(disjoint(rect('Zc'), rect('gc')))  # mUt spawns e017 at Zc, BjF fires on entering gc
        self.assertTrue(disjoint(rect('Yc'), rect('uc')))  # gUt spawns e019 at Yc, ikF fires on entering uc

    def test_search_e017_branch_is_held_until_opened(self):
        env = auto_env(1000)
        env.search_unlocked = True; env.search_bonus = 1; env.r = 5
        real = env._mto
        env._mto = lambda lo, hi: 2 if (lo, hi) == (1, 2) else (1000 if hi == 1000 else real(lo, hi))
        n = len(env.army)
        env._search()
        self.assertEqual(env.held_e017, 1)
        self.assertEqual(len(env.army), n)
        env._mto = real
        self.assertEqual(env.mask()['open_e017'], 'allowed')
        self.assertIn('open_e017', lp.policy_legal_actions(env.observe()))
        _o, _r, _d, info = env.step('open_e017')
        self.assertTrue(info['accepted'], info)
        self.assertEqual(env.held_e017, 0)
        self.assertEqual(len(env.army), n + 1)
        self.assertIn(env.army[-1].raw, ep.pool('KE'))
        self.assertEqual(env.mask()['open_e017'], 'unavailable')

    def test_open_e019_policy_action(self):
        env = auto_env(1000); env.held_e019 = 1
        self.assertIn('open_e019', lp.policy_legal_actions(env.observe()))
        n = len(env.army)
        self.assertTrue(env.step('open_e019')[3]['accepted'])
        self.assertEqual(len(env.army), n + 1)

    def test_compat_search_unchanged(self):
        env = EpisodeEnv(); env.reset(1000)
        self.assertNotIn('open_e017', env.mask())

    def test_schema_v21(self):
        self.assertEqual(lp.SCHEMA_VERSION, 28)
        self.assertEqual(lp.FEATURE_SCHEMA_V21, lp.FEATURE_SCHEMA_V20 + list(lp.HELD_ITEM_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V21)], lp.FEATURE_SCHEMA_V21)
        env = auto_env(1000); env.held_e017 = 2
        o = env.observe()
        for a in lp.policy_legal_actions(o):
            self.assertEqual(len(lp.feature_vector(o, a)), len(lp.FEATURE_SCHEMA))


if __name__ == '__main__':
    unittest.main()
