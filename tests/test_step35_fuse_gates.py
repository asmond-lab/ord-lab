"""Step35: fuse requirement kinds SKPT / RMAX modelled through a player-state gate; SPEC / GREN / TEST shown to be
recipe-board entries that no player action can run. Every claim is pinned to war3map-recovered.j lines."""
import re
import unittest
from pathlib import Path

from ordr import episode as ep
from ordr import fusion as fu
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

ROOT = Path(__file__).resolve().parents[1]
J = (ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j').read_text(encoding='utf-8', errors='replace')
L = J.split('\n')


def line(n):
    return L[n - 1].strip()


def auto_env():
    env = EpisodeEnv()
    env.reset(2000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy', profile='autonomous')
    return env


class SourceLines(unittest.TestCase):
    def test_handlers(self):
        self.assertEqual(line(80538), 'set jst=function yxo')
        self.assertEqual(line(80539), 'set kst=function SNo')
        self.assertEqual(line(80546), 'set hst=function Txo')
        self.assertEqual(line(80547), 'set ist=function kNo')
        self.assertEqual(line(82961), 'set sRF=jst')
        self.assertIn('$534b5054', line(82965))
        self.assertEqual(line(83001), 'set sRF=hst')
        self.assertIn('$524d4158', line(83005))
        self.assertEqual(line(78728), 'set bxo=bxo-GetPlayerState(Kxo,PLAYER_STATE_RESOURCE_FOOD_USED)')
        self.assertIn('PLAYER_STATE_RESOURCE_FOOD_USED)-CNo)', line(27490))
        self.assertEqual(line(29168), 'if Dk>Mxo then')
        self.assertEqual(line(56662), 'function kNo takes nothing returns nothing')
        self.assertEqual(line(56663), 'endfunction')

    def test_spec_gren_test_are_board_only(self):
        rs = fu.parse_recipes()
        board = [ab for ab, rc in rs.items() if {t for t, _, _ in rc['req']} & fu.BOARD_ONLY] + ['TEST']
        self.assertEqual(len(board), 14)
        for kind in ('53504543', '4752454e'):  # no tk[1]/tk[2] handler registered for SPEC / GREN
            self.assertNotRegex(J, r'SaveTriggerHandle\(tk,[12],\$' + kind)
        carriers = {a.strip() for f in ep._fields().values() for a in str(f.get('uabi') or '').split(',')}
        for ab in board:
            hexid = ab.encode('latin1').hex()
            with self.subTest(ab=ab):
                self.assertNotIn(ab, carriers)
                self.assertNotRegex(J, r'set pI=\$' + hexid)
                self.assertNotRegex(J, r'Kdt\(\d+,\$' + hexid)
        self.assertIn('$53504543', line(63699))
        self.assertIn('신모드 이상에서 입수 가능', line(63703))


class GatedRecipes(unittest.TestCase):
    def test_table(self):
        g = ep.gated_recipes()
        self.assertEqual(sorted(g), ['A011', 'A18P', 'A1A6', 'ET02', 'ET07'])  # step38: ITEM recipes + SKPT/RMAX
        self.assertEqual(g['A18P'][5:], (4, None, ()))
        self.assertEqual(g['A1A6'][5:], (0, 40, ()))
        self.assertFalse(set(g) & {r[0] for r in ep.recipes()})  # compat recipe list unchanged

    def _give(self, env, ab):
        # Step43 lane D: the hex-fj parser fix restored the GOLD row of A18P ($1388=5000) and A1A6 ($2710=10000),
        # so the helper must fund the recipe's gold too; before the fix those rows were silently dropped.
        _ab, un, g, w, *_ = ep.gated_recipes()[ab]
        for raw, n in un.items():
            env.army.extend(ep.make_attacker(raw) for _ in range(n))
        env.res['wood'] = max(env.res['wood'], w)
        env.res['gold'] = max(env.res['gold'], g + 100)

    def test_skpt_needs_and_spends_trait_points(self):
        env = auto_env(); self._give(env, 'A18P')
        env.traits = 3
        self.assertNotIn('A18P', env.mask()['available_fuses'])
        env.traits = 4
        self.assertIn('A18P', env.mask()['available_fuses'])
        wood0 = env.res['wood']
        _o, _r, _d, info = env.step('fuse:A18P')
        self.assertTrue(info['accepted'])
        self.assertEqual(env.traits, 0)
        self.assertEqual(env.res['wood'], wood0 - 5)
        self.assertTrue(any(a.raw == 'h08Q' for a in env.army))

    def test_rmax_round_deadline(self):
        env = auto_env(); self._give(env, 'A1A6')
        env.r = 40
        self.assertIn('A1A6', env.mask()['available_fuses'])
        env.r = 41
        self.assertNotIn('A1A6', env.mask()['available_fuses'])
        env.r = 40
        traits0 = env.traits
        _o, _r, _d, info = env.step('fuse:A1A6')
        self.assertTrue(info['accepted'])
        self.assertEqual(env.traits, traits0)  # kNo spends nothing
        self.assertTrue(any(a.raw == 'h05G' for a in env.army))

    def test_compat_path_untouched(self):
        env = EpisodeEnv(); env.reset(1000)
        self._give(env, 'A1A6'); env.traits = 9
        self.assertFalse(set(env.mask()['available_fuses']) & set(ep.gated_recipes()))

    def test_policy_supports_the_actions(self):
        from ordr import linear_policy as lp
        self.assertTrue(lp.action_supported('fuse:A18P') and lp.action_supported('fuse:A1A6'))
        self.assertTrue(set(('A18P', 'A1A6', 'A011', 'ET02', 'ET07')) <= set(lp.FUSE_CATALOG))


if __name__ == '__main__':
    unittest.main()
