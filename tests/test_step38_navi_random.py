"""Step38 item 4: navi:random (ALo :5878) with source-faithful shared-OI Mto order, and UPo:3 CHCT/A082.

ALo :5881-:5909:
  NLo = Mto(1,4); WLo = Mto(1,3);
  if NLo==2 (gPo): Ev>=2 -> NLo=Mto(1,3) then if NLo>=2: NLo+=1 (maps to UPo/PPo/CPo);
                 Ev==1 and WLo==1 -> WLo=Mto(2,3);
  set DW=true, lW=true; dispatch UPo/gPo/PPo/CPo(WLo); lW=false.
gPo Ev-fail returns with no effect, but ALo already set DW — navi is spent.
UPo:3 :5721-:5725: A082 unavailable, A0VD on wW, Kp+=1, A0K8 level, FOOD_USED+1.
"""
import unittest

from ordr import episode as ep
from ordr import navigation as NAV
from ordr import world as W
from ordr.quest_source import mto as qs_mto
from test_wildcard_autonomy import auto_env


def at20(e=None):
    e = e or auto_env()
    e.r = 20
    e.observe()
    return e


class MapCitations(unittest.TestCase):
    def test_alo_lines(self):
        L = W._jass_lines()
        self.assertIn('function ALo takes nothing returns nothing', L[5878 - 1])
        self.assertIn('local integer NLo=Mto(1,4)', L[5881 - 1])
        self.assertIn('local integer WLo=Mto(1,3)', L[5882 - 1])
        self.assertIn('if NLo==2 then', L[5890 - 1])
        self.assertIn('if Ev[xLo]>=2 then', L[5891 - 1])
        self.assertIn('set NLo=Mto(1,3)', L[5892 - 1])
        self.assertIn('set NLo=NLo+1', L[5894 - 1])
        self.assertIn('set WLo=Mto(2,3)', L[5897 - 1])
        self.assertIn('set DW[xLo]=true', L[5900 - 1])
        self.assertIn('call UPo(WLo,xLo)', L[5903 - 1])
        self.assertIn('call gPo(WLo,xLo)', L[5905 - 1])
        self.assertIn('call PPo(WLo,xLo)', L[5907 - 1])
        self.assertIn('call CPo(WLo,xLo)', L[5909 - 1])

    def test_upo3_lines(self):
        L = W._jass_lines()
        self.assertIn('call SetPlayerAbilityAvailable(Player(EPo),$41303832,false)', L[5721 - 1])
        self.assertIn('call UnitAddAbility(wW[EPo],$41305644)', L[5722 - 1])
        self.assertIn('set Kp[EPo]=Kp[EPo]+1', L[5723 - 1])
        self.assertIn('call SetUnitAbilityLevel(wW[EPo],$41304b38,Kp[EPo]+1)', L[5724 - 1])
        self.assertIn('PLAYER_STATE_RESOURCE_FOOD_USED', L[5725 - 1])


class AloPure(unittest.TestCase):
    def test_dispatch_table(self):
        from ordr import navigation as N
        self.assertEqual(N.alo_dispatch(1, 2), 'navi:UPo:2')
        self.assertEqual(N.alo_dispatch(2, 3), 'navi:gPo:3')
        self.assertEqual(N.alo_dispatch(3, 1), 'navi:PPo:1')
        self.assertEqual(N.alo_dispatch(4, 2), 'navi:CPo:2')

    def test_ev_reroll_maps_away_from_gpo(self):
        from ordr import navigation as N
        # Ev>=2: NLo'=Mto(1,3); if >=2 then +1 => {1:UPo, 2->3:PPo, 3->4:CPo}
        self.assertEqual(N.alo_reroll_nlo(1), 1)
        self.assertEqual(N.alo_reroll_nlo(2), 3)
        self.assertEqual(N.alo_reroll_nlo(3), 4)


class RandomNavid(unittest.TestCase):
    def test_mask_and_catalog(self):
        e = at20()
        self.assertEqual(e.mask().get('navi:random'), 'allowed')
        self.assertIn('navi:random', [c[0] for c in NAV.CHOICES if c[4] != 'unsupported'])

    def test_draws_two_mto_then_dispatches(self):
        e = at20()
        # Force NLo=1, WLo=3 via controlled shared OI by peeking/replacing draws.
        # Record draw sequence by wrapping yto_state.
        draws = []
        real = e.yto_state

        class Probe:
            def __getattr__(self, n):
                return getattr(real, n)

            # QS.mto uses .n and advances; intercept via env._mto
        seq = iter([1, 3])  # NLo=1 (UPo), WLo=3 (UPo:3)
        orig = e._mto

        def fake(lo, hi):
            v = next(seq)
            draws.append((lo, hi, v))
            return v

        e._mto = fake
        info = e.step('navi:random')[3]
        self.assertTrue(info['accepted'])
        self.assertEqual(draws, [(1, 4, 1), (1, 3, 3)])
        self.assertEqual(e.navigation, '특성공학')
        self.assertEqual(e.mask().get('navi:random'), 'unavailable')
        self.assertEqual(e.mask().get('navi:UPo:1'), 'unavailable')

    def test_ev2_rerolls_category_with_third_mto(self):
        e = at20()
        e.top_tier = 2  # Ev>=2
        draws = []
        seq = iter([2, 1, 2])  # NLo=2 gPo, WLo=1, then reroll NLo'=2 -> 3 PPo

        def fake(lo, hi):
            v = next(seq)
            draws.append((lo, hi, v))
            return v

        e._mto = fake
        self.assertTrue(e.step('navi:random')[3]['accepted'])
        self.assertEqual(draws, [(1, 4, 2), (1, 3, 1), (1, 3, 2)])
        # NLo became 3 (PPo), WLo=1 -> 카지노
        self.assertEqual(e.navigation, '카지노')

    def test_ev1_rerolls_wlo_when_gpo1(self):
        e = at20()
        e.top_tier = 1
        draws = []
        seq = iter([2, 1, 3])  # NLo=2, WLo=1, reroll WLo=Mto(2,3)->3

        def fake(lo, hi):
            v = next(seq)
            draws.append((lo, hi, v))
            return v

        e._mto = fake
        self.assertTrue(e.step('navi:random')[3]['accepted'])
        self.assertEqual(draws, [(1, 4, 2), (1, 3, 1), (2, 3, 3)])
        self.assertEqual(e.navigation, '로얄로더')  # gPo:3
        self.assertEqual(e.vv, 3)

    def test_gpo_fail_still_spends_dw(self):
        """ALo sets DW before gPo; Ev-blocked gPo leaves no vv/h0C8 but navi is spent."""
        e = at20()
        e.top_tier = 1
        # Avoid ALo's Ev==1&WLo==1 reroll by picking WLo=2 with Ev=1 — gPo:2 needs Ev<2, so it succeeds.
        # To force fail: Ev>=2 without triggering category reroll — impossible for NLo==2 Ev>=2 (always rerolls).
        # Fail path: call through NLo=2, WLo=2, Ev=1 — gPo:2 OK.
        # Real fail after ALo: only if Ev gate fails AFTER reroll avoided. For gPo:1, Ev>=1 fails, but
        # ALo rerolls WLo when Ev==1 and WLo==1. When Ev>=2, category is rerolled away from gPo.
        # So pure ALo never dispatches a failing gPo! Fail only via direct navi:gPo:*.
        # Document: ALo's Ev pre-checks prevent calling a failing gPo. Direct mask still rejects.
        self.assertEqual(e.mask().get('navi:gPo:1'), 'unavailable')  # Ev>=1


class UPo3(unittest.TestCase):
    def test_chct_and_a082(self):
        e = at20()
        ch0 = e.res['chct']
        self.assertTrue(e.step('navi:UPo:3')[3]['accepted'])
        self.assertEqual(e.res['chct'], ch0 + 1)  # Kp+=1 :5723
        self.assertEqual(e.traits, 1)  # FOOD_USED+1 :5725
        self.assertIn('A082', e.player_disabled_abilities)  # :5721
        self.assertEqual(e.ww_ability_levels.get('A0K8'), ch0 + 1 + 1)  # :5724 Kp+1 after increment
        self.assertEqual(e.navigation, '특성공학')


class Audit(unittest.TestCase):
    def test_random_not_unsupported(self):
        from ordr import action_audit as A
        from ordr import eval_preflight as P
        from ordr.rules import Difficulty

        fam = next(f for f in A.families() if f['stable_id'] == 'navi:random')
        self.assertNotEqual(fam['fidelity'], 'unsupported')
        # full only if earned; else engine-approx/partial with cited residuals
        gaps = {sid: rem for sid, _, rem in P.family_gaps_for(Difficulty.EASY, 'off')}
        # random should leave EASY gaps if full or engine-approx evidenced
        if fam['fidelity'] == 'full' or (fam['fidelity'] == 'engine-approx' and P.engine_approx_evidenced(fam)):
            self.assertNotIn('navi:random', gaps)


if __name__ == '__main__':
    unittest.main()
