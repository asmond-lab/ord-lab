"""Step38 item 3: 조합 carriers A011/ET02/ET07 via per-player 조합 아이템 (vN) flags and the Nv gate of ET02.

Map (war3map-recovered.j):
- ulo :69218 / rxo :69224 (tk[1] ITEM nst :80540): flag must hold or reject
- Blo :73825 / bvo :73821 / vNo :73840 (tk[2] ITEM Cst :80541): clear flag; Gvo effect stays
- evo :15225 / dig :56191: SaveBoolean(vN,...,true) on grant
- Teo :28756 Nv==0 blocks ET02; :28787 sets Nv=2 after; WxF :32674 / nmo :62058 set Nv=1
"""
import random
import unittest

from ordr import autonomous_rl as ARL
from ordr import episode as ep
from ordr import item_flags as IF
from ordr import linear_policy as LP
from ordr import world as W
from tests.test_wildcard_autonomy import land_casts

RECIPE_UNITS = {
    'ET07': ('h035', 'h02N', 'h03O', 'h05X', 'h01N', 'h003'),
    'ET02': ('H08T', 'h03C', 'h02D', 'h00K'),
    'A011': ('h02T', 'h03K'),
}


def env(combat=False):
    e = ARL.make_env(1, 'EASY')
    if combat:
        e.step('advance')
        assert e._rc is not None
    e.observe()
    return e


def fusable(e, ab):
    return ab in e.mask()['available_fuses']


def stock(e, ab):
    for raw in RECIPE_UNITS[ab]:
        e.army.append(ep.make_attacker(raw))
    e.res['gold'] = 10 ** 6
    e.res['wood'] = 50
    e.observe()


class MapCitations(unittest.TestCase):
    def test_lines(self):
        L = W._jass_lines()
        self.assertIn('function ulo takes player glo,integer Zlo returns boolean', L[69218 - 1])
        self.assertIn('function rxo takes nothing returns nothing', L[69224 - 1])
        self.assertIn('if ulo(Pxo,Lxo) then', L[69229 - 1])
        self.assertIn('set nst=function rxo', L[80540 - 1])
        self.assertIn('set Cst=function vNo', L[80541 - 1])
        self.assertIn('call SaveBoolean(vN,GetPlayerId(Tvo),Kvo,false)', L[73823 - 1])
        self.assertIn('call SaveBoolean(vN,GetPlayerId(Yvo),Mvo,true)', L[15227 - 1])
        self.assertIn('call SaveBoolean(vN,GetPlayerId(Ayo),Oyo,true)', L[56192 - 1])
        self.assertIn('if Nv[GetPlayerId(ceo)]==0 then', L[28756 - 1])
        self.assertIn('set Nv[GetPlayerId(ceo)]=2', L[28787 - 1])
        self.assertIn('set Nv[GetPlayerId(GetOwningPlayer(GetTriggerUnit()))]=1', L[32674 - 1])
        self.assertIn('set Nv[GetPlayerId(jmo)]=1', L[62058 - 1])
        self.assertIn('call Kdt(12,$41313836,q1)', L[82194 - 1])
        self.assertIn('call Kdt(12,$41303445,p2)', L[81906 - 1])

    def test_gated_rows(self):
        g = ep.gated_recipes()
        self.assertEqual(g['A011'][7], (('AI02', 1),))
        self.assertEqual(g['ET02'][7], (('AI01', 1),))
        self.assertEqual(g['ET07'][7], (('AI00', 1),))
        self.assertNotIn('TEST', g)


class ItemFlags(unittest.TestCase):
    def test_check_semantics(self):
        class C:
            pass

        c = C()
        self.assertFalse(IF.check(c, (('AI00', 1),)))
        IF.grant(c, 'AI00')
        self.assertTrue(IF.check(c, (('AI00', 1),)))
        self.assertFalse(IF.check(c, (('AI00', 2),)))
        IF.spend(c, (('AI00', 1),))
        self.assertFalse(IF.check(c, (('AI00', 1),)))

    def test_myo_and_dig_grant(self):
        e = env()
        self.assertTrue(ep.myo(e, 'AI00'))
        self.assertIn('AI00', e.item_flags)
        self.assertFalse(ep.myo(e, 'AI00'))
        it = ep.dig_item(random.Random(3), e)
        self.assertIn(it, e.item_flags)

    def test_et07_needs_flag_spends_it_keeps_effect(self):
        e = env()
        stock(e, 'ET07')
        self.assertFalse(fusable(e, 'ET07'))
        ep.myo(e, 'AI00')
        ep.apply_item_effect(e, 'AI00')
        as0 = e.item_as
        self.assertTrue(fusable(e, 'ET07'))
        e.step('fuse:ET07')
        land_casts(e)
        self.assertTrue(any(a.raw == 'h067' for a in e.army))
        self.assertNotIn('AI00', e.item_flags)
        self.assertEqual(e.item_as, as0)
        e.observe()
        self.assertFalse(fusable(e, 'ET07'))

    def test_a011_needs_ai02(self):
        e = env()
        stock(e, 'A011')
        self.assertFalse(fusable(e, 'A011'))
        ep.myo(e, 'AI02')
        self.assertTrue(fusable(e, 'A011'))

    def test_et02_needs_nv(self):
        e = env(combat=True)
        stock(e, 'ET02')
        ep.myo(e, 'AI01')
        self.assertFalse(fusable(e, 'ET02'))
        e.army.append(ep.make_attacker('H0B2'))
        e.traits = 8
        e.observe()
        h = next(a for a in e.army if a.raw == 'H0B2')
        key = f'trait:A186@{h.uid}'
        self.assertEqual(e.mask().get(key), 'allowed')
        e.step(key)
        land_casts(e)
        self.assertEqual(e.nv, 1)
        self.assertEqual(e.traits, 4)
        self.assertIn('A186', e.player_disabled_abilities)
        self.assertEqual(h.ability_levels.get('A0X4'), 2)
        self.assertNotEqual(e.mask().get(key), 'allowed')
        self.assertTrue(fusable(e, 'ET02'))
        e.step('fuse:ET02')
        land_casts(e)
        self.assertTrue(any(a.raw == 'H0BK' for a in e.army))
        self.assertEqual(e.nv, 2)
        self.assertNotIn('AI01', e.item_flags)

    def test_a0de_sets_nv_per_unit(self):
        e = env(combat=True)
        e.army.append(ep.make_attacker('H08Z'))
        e.traits = 3
        e.observe()
        h = next(a for a in e.army if a.raw == 'H08Z')
        self.assertNotEqual(e.mask().get(f'trait:A0DE@{h.uid}'), 'allowed')
        e.traits = 4
        e.observe()
        self.assertEqual(e.mask().get(f'trait:A0DE@{h.uid}'), 'allowed')
        e.step(f'trait:A0DE@{h.uid}')
        land_casts(e)
        self.assertEqual(e.nv, 1)
        self.assertEqual(h.ability_levels.get('A04B'), 2)
        self.assertIn('A0DE', h.removed)

    def test_compat_profile_unchanged(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty

        e = EpisodeEnv()
        e.reset(1, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy')
        e.observe()
        self.assertFalse(any(k.startswith('trait:A186') or k.startswith('trait:A0DE') for k in e.mask()))
        e.item_flags = {'AI00'}
        self.assertFalse(e._gated_ok('ET07', {r: 1 for r in RECIPE_UNITS['ET07']}))

    def test_observe_and_features(self):
        e = env()
        ep.myo(e, 'AI02')
        o = e.observe()
        self.assertEqual(o['item_flags'], ['AI02'])
        self.assertEqual(o['nv'], 0)
        self.assertIn('ET07', LP.FUSE_INDEX)
        self.assertTrue(LP.action_supported('trait:A186@5'))
        self.assertEqual(LP.SCHEMA_VERSION, 28)
        for a in LP.policy_legal_actions(o)[:3]:
            self.assertEqual(len(LP.feature_vector(o, a)), len(LP.FEATURE_SCHEMA))

    def test_fuse_audit_item_residual_cleared(self):
        from ordr import action_audit as A
        from ordr import eval_preflight as P
        from ordr.rules import Difficulty

        fuse = next(f for f in A.families() if f['stable_id'] == 'fuse')
        self.assertTrue(all('ITEM' not in r for r in (fuse.get('remaining_unmodelled') or ())))
        self.assertEqual(fuse['fidelity'], 'partial')  # RDUN/PICK remain (isekai)
        gaps = {sid for sid, _, _ in P.family_gaps_for(Difficulty.EASY, 'off')}
        self.assertNotIn('fuse', gaps)


if __name__ == '__main__':
    unittest.main()
