"""Step40: promote reroll (A0YE 희귀 리롤 / lCF) to engine-approx — mid-combat + KillUnit consume closed."""
import unittest

from ordr import action_audit as A
from ordr import episode as ep
from ordr import game_clock as GC
from ordr.eval_preflight import family_gaps_for, engine_approx_evidenced
from ordr.rules import Difficulty
from tests.test_wildcard_autonomy import auto_env, land_casts
from test_shared_oi import FixedRoll


def _oi41(e, *idxs):
    seq = [int((i + 0.5) / 42 * 0x7FFFFFFF) for i in idxs]
    e.yto_state = type('O', (), {'seed': 0, 'step': lambda self: seq.pop(0) if seq else 0})()
    return e


class MapCitations(unittest.TestCase):
    def test_lcf_and_registration(self):
        from ordr.trait_use import _map_text
        s = _map_text().split('\n')
        self.assertIn('call KillUnit(DCF)', s[58544])  # intentional consume
        self.assertIn('set wCF=Mto(0,41)', s[58546])
        self.assertIn('call Kdt(12,$41305945,eWt)', s[83555])  # :83556
        # acas from w3a
        acas, acdn, src = GC.ability_times('A0YE', None)
        self.assertEqual(acas, 2.0)
        self.assertEqual(acdn, 0.0)


class MidCombat(unittest.TestCase):
    def test_reroll_runs_mid_round_and_leaves_the_fight(self):
        env = auto_env(1000, mode='event')
        env.res['wood'] = 10
        unit = ep.make_attacker(ep.OO[0])
        unit.abilities = frozenset({'A0YE'})
        env.army.append(unit)
        env._ensure_ids()
        env.step('advance')
        self.assertEqual(env.observe()['phase'], 'combat')
        key = f'reroll:{unit.uid}'
        self.assertEqual(env.mask().get(key), 'allowed')
        _oi41(env, 0, 5)  # first draw same type -> redraw to OO[5]
        _o, _r, _d, info = env.step(key)
        self.assertTrue(info['accepted'], info)
        self.assertTrue(info.get('casting'), info)  # lands at order + acas + ucpt
        land_casts(env)
        self.assertNotIn(unit, env.army)
        self.assertIs(env._rc.army, env.army)
        # replacement carries A0YE and is on the live army
        self.assertTrue(any('A0YE' in a.abilities for a in env.army))
        self.assertEqual(env.rare_reroll_charges, 1)


class AuditPromotion(unittest.TestCase):
    def test_reroll_is_engine_approx_with_clock_evidence(self):
        f = next(x for x in A.families() if x['stable_id'] == 'reroll')
        self.assertEqual(f['fidelity'], 'engine-approx')
        self.assertEqual(f['impl_label'], 'implemented')
        self.assertEqual(len(f['remaining_unmodelled']), 1)
        self.assertTrue(f['remaining_unmodelled'][0].startswith('engine runtime only'))
        self.assertTrue(f['engine_external'])
        self.assertTrue(engine_approx_evidenced(f))
        self.assertIsNone(f['full_evidence'])
        # Step43 lane H: the caster death is now CLOSED with evidence (Zdt :34570, XF :78775 bare trigger),
        # so the reason names it as closed instead of carrying it as a residual.
        self.assertIn('caster death has no handler', f['fidelity_reason'])
        self.assertIn(':34570', f['fidelity_reason'])
        self.assertNotIn('snapshots', f['fidelity_reason'].lower())
        # no longer a gap on EASY
        gaps = {sid for sid, _fid, _r in family_gaps_for(Difficulty.EASY, 'off')}
        self.assertNotIn('reroll', gaps)


if __name__ == '__main__':
    unittest.main()
