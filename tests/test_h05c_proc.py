"""Step 9A: h05C xQo proc corrected from the script body (radius 650, 250000 + IHo 850000*yto(1,1.5), one roll per proc)."""
import unittest, dataclasses
from ordr import skills as S, unit_state as US, episode as ep
from ordr.combat import RollState
from ordr.fidelity import FidelityConfig
from ordr.trait_use import _map_text

L = None
def src():
    global L
    if L is None:
        L = _map_text().split('\n')
    return L


class Citations(unittest.TestCase):
    def test_xqo_body(self):
        s = src()
        self.assertTrue(s[76892].startswith('function xQo takes nothing'))
        self.assertIn('if Mto(1,$3e8)<=75 then', s[76913])            # draw 1: Wx gate (effect unmodelled)
        self.assertIn('set QQo=Mto(1,$3e8)', s[76916])                 # draw 2: petrify gate
        self.assertIn('75+25*(GetUnitAbilityLevel(BFo,$41304e52)-1)', s[76917])
        self.assertIn('UnitDamagePointLoc(BFo,.0,650.,fFo,250000.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)', s[76934])
        self.assertIn('IHo(BFo,.0,650.,fFo,850000.,1.,1.50,ATTACK_TYPE_CHAOS,DAMAGE_TYPE_NORMAL)', s[76935])
        self.assertIn('if Mto(1,$3e8)<=75 then', s[76938])             # draw 4: bloodlust (unmodelled)
        self.assertEqual([x.strip() for x in s[5325:5328]], ['local real QHo=yto(fVo,tHo)', 'set QHo=QHo*qVo',
                                                             'call UnitDamagePointLoc(VVo,HVo,BVo,dVo,QHo,oHo,FHo)'])
        self.assertIn('call OcF($68303543,I9t)', s[82315]); self.assertIn('set I9t=function xQo', s[80224])


class Proc(unittest.TestCase):
    def test_script_values(self):
        sk = S.skills()['h05C']
        self.assertEqual((sk.chance, sk.radius, sk.damage, sk.lo, sk.hi, sk.flat, sk.roll_once),
                         (0.075, 650.0, 850000.0, 1.0, 1.5, 250000.0, True))
        self.assertEqual(sk.secondary, 0.0)

    def test_rank2_keeps_body(self):
        a = ep.make_attacker('h05C'); a.uid = 1; a.ability_levels = {'A0NR': 2}
        sk = US.attacker_skill(a, S.skills(), 'verified')
        self.assertEqual((sk.chance, sk.radius, sk.damage, sk.flat), (0.1, 650.0, 850000.0, 250000.0))

    def test_one_roll_per_proc_shared_by_all_targets(self):
        sk = S.skills()['h05C']; cfg = FidelityConfig()
        st = RollState(12345); ref = RollState(12345)
        out = S.proc_area_damage(sk, [0.0, 0.0, 0.0], cfg, st)
        from ordr.combat import rolled_factor
        f = rolled_factor(1.0, 1.5, ref)
        self.assertEqual(len(set(out)), 1)
        self.assertAlmostEqual(out[0], S.proc_amount(850000.0 * f + 250000.0, sk.spell, 0.0, cfg))
        self.assertEqual(st.step(), ref.step())  # exactly one draw consumed
        mean = S.proc_area_damage(sk, [0.0], cfg, None)[0]
        self.assertAlmostEqual(mean, S.proc_amount(850000.0 * 1.25 + 250000.0, sk.spell, 0.0, cfg))

    def test_other_units_unchanged(self):
        for raw, sk in S.skills().items():
            if raw != 'h05C':
                self.assertEqual((sk.flat, sk.roll_once), (0.0, False), raw)


if __name__ == '__main__':
    unittest.main()
