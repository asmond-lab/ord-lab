"""Step36 (C): source-faithful closures - sell_*/recycle_uid mid-combat, buy_h0aw = wnF, search berry, Q004/Q006 grants."""
import unittest

from ordr import action_audit as A
from ordr import episode as ep
from ordr import unit_state as US
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty
from tests.test_wildcard_autonomy import auto_env, land_casts


def raw_with_tag(tag):
    return next(u for u in ep._fields() if ep.sell_tag(u) == tag)


class SellMidCombat(unittest.TestCase):
    def test_each_sell_rarity_runs_mid_round_and_leaves_the_fight(self):
        for tag in ep.SELL_RARITIES:
            with self.subTest(tag=tag):
                env = auto_env(1000, mode='event')
                unit = ep.make_attacker(raw_with_tag(tag)); env.army.append(unit); env._ensure_ids()
                env.step('advance')
                self.assertEqual(env.observe()['phase'], 'combat')
                key = f'sell:{tag}:{unit.uid}'
                self.assertEqual(env.mask().get(key), 'allowed')
                _o, _r, _d, info = env.step(key)
                self.assertTrue(info['accepted'], info)
                self.assertTrue(info.get('casting'))  # step38: the sale lands at order + acas + ucpt
                land_casts(env)
                self.assertNotIn(unit, env.army)
                self.assertIs(env._rc.army, env.army)
                self.assertEqual(env.sold[tag], 1)

    def test_recycle_uid_runs_mid_round(self):
        env = auto_env(1000, mode='event')
        env.step('advance')
        caster = next((a for a in env.army if US.has_ability(a, 'A09G')), None)
        if caster is None:
            raw = next(u for u in ep.UV)
            caster = ep.make_attacker(raw); env.army.append(caster); env._ensure_ids()
        self.assertTrue(US.has_ability(caster, 'A09G'))
        key = f'recycle:{caster.uid}'
        self.assertEqual(env.mask().get(key), 'allowed')
        before = env.recycled
        _o, _r, _d, info = env.step(key)
        self.assertTrue(info['accepted'], info)
        land_casts(env)  # step38: A09G acas 0.1 s + caster ucpt
        self.assertNotIn(caster, env.army)
        self.assertEqual(env.recycled, before + 1)


class AuditPromotions(unittest.TestCase):
    def setUp(self):
        self.f = {x['stable_id']: x for x in A.families()}

    def test_sell_families_keep_only_the_w3a_cast_time_residual(self):
        # step38: the w3a acas residual is closed by the game clock; only engine runtime residuals remain (engine-approx)
        for sid in ('sell_rare', 'sell_special', 'sell_uncommon', 'sell_loot', 'recycle_uid'):
            f = self.f[sid]
            self.assertEqual(f['fidelity'], 'engine-approx', sid)
            self.assertEqual(len(f['remaining_unmodelled']), 1)
            self.assertTrue(f['remaining_unmodelled'][0].startswith('engine runtime only'))
            self.assertTrue(f['engine_external'])
            self.assertIsNone(f['full_evidence'])
            self.assertNotIn('mid-combat casting is not modelled', f['fidelity_reason'])

    def test_quest_swap_is_an_alias_of_the_slot_reroll(self):
        f = self.f['quest_swap']
        self.assertEqual(f['fidelity'], 'alias')
        self.assertIn('quest_reroll_slot', f['fidelity_reason'])

    def test_open_evolution_no_longer_claims_the_exp_activation(self):
        f = self.f['open_evolution']
        self.assertEqual(f['fidelity'], 'partial')
        self.assertNotIn('140-exp activation modelled', f['fidelity_reason'])
        self.assertTrue(any('hQ' in r for r in f['remaining_unmodelled']))

    def test_berry_shop_is_listed_partial(self):
        f = self.f['berry_shop']
        self.assertEqual(f['fidelity'], 'partial')
        self.assertIn(':28427', f['fidelity_reason'])


class BuyH0awIsWnF(unittest.TestCase):
    def test_autonomous_gate_requires_isekai(self):
        env = auto_env(1000)
        env.h0aw_tickets = 3; env.res['gold'] = 10 ** 6; env.res['wood'] = 100
        self.assertFalse(getattr(env, 'isekai', False))
        self.assertEqual(env.mask()['buy_h0aw'], 'unavailable')  # w3u H0AW ureq R00P, researched only at :5176-:5179

    def test_autonomous_body_is_isekai_draw(self):
        env = auto_env(1000)
        env.isekai = True; env.h0aw_tickets = 3; env.res['gold'] = 10 ** 6; env.res['wood'] = 100
        self.assertEqual(env.mask()['buy_h0aw'], 'allowed')
        rolls = env.isekai_rolls
        _o, _r, _d, info = env.step('buy_h0aw')
        self.assertTrue(info['accepted'], info)
        self.assertEqual(env.isekai_rolls, rolls + 1)  # iE+1 (:75133) is only counted by _isekai_gamble
        self.assertIn(env.army[-1].raw, set(ep.ISEKAI_UNITS) | {ep.ISEKAI_FAIL_UNIT} | set(ep.OO))


class SearchBerry(unittest.TestCase):
    def test_berry_is_observed_and_starts_at_zero(self):
        env = auto_env(1000)
        self.assertEqual(env.observe()['berries'], 0)

    def test_berry_roll_is_one_mto_after_the_payout(self):
        env = auto_env(1000)
        env.search_unlocked = True; env.search_bonus = 5
        calls = []
        real = env._mto
        def spy(lo, hi):
            calls.append((lo, hi)); return real(lo, hi)
        env._mto = spy
        env._search()
        self.assertEqual(calls[-1], (1, 1000))  # :22743 Mto(1,$3e8)
        env._mto = lambda lo, hi: 1 if hi == 1000 else real(lo, hi)
        before = env.berries
        env._search()
        self.assertEqual(env.berries, before + 1)

    def test_compat_search_has_no_berry_draw(self):
        env = EpisodeEnv(); env.reset(1000)
        env.search_unlocked = True; env.search_bonus = 1
        calls = []
        env._mto = lambda lo, hi: calls.append((lo, hi)) or 1
        env._search()
        self.assertNotIn((1, 1000), calls)


if __name__ == '__main__':
    unittest.main()
