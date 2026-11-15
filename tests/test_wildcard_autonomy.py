"""긴급소집 (UPo 2) + A09C wildcard as a player action, sync-UI registry, and the autonomous driver guard.

Map: UPo SPo==2 (:5699-:5708): A09C level +3 on wW (or add at 3). RcF (Kdt(12,A09C) :83346; :26721): target owner
must be the player or Player(7); target must have A0BA or be h01C/h015; CreateUnit(same type) at the start
location (fresh unit, no ability/xp copy); level-1 or remove at 1. Failures return before any decrement.
"""
import unittest

import numpy as np

from ordr import episode as ep
from ordr import linear_policy as lp
from ordr import navigation as nav
from ordr import action_inventory as ai
from ordr import trait_use
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

HELD = FidelityConfig(wisp_track='held')


class TestArithmeticRoll:
    """Step 28 TEST-ONLY arithmetic fixture for autonomous UNIT tests: OI uniform in [1, 2^31-2] from python
    Random(seed). NOT the map LCG and not source-verified; production autonomous resets fail closed
    (tests/test_oi_failclosed.py). Traces built on it are labelled roll_source='test-fixture'."""
    def __init__(self, seed):
        import random as _r
        self._r = _r.Random(('step28-fixture', seed).__repr__()); self.seed = 1
    def step(self):
        self.seed = self._r.randint(1, 0x7FFFFFFF - 1); return self.seed


def auto_env(seed=1000, mode='round'):
    env = EpisodeEnv(); env.reset(seed, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous', step_mode=mode,
              roll_state=TestArithmeticRoll(seed))  # step 28: explicit test fixture
    return env


def land_casts(env, limit=200):
    """Step38: event-mode autonomous casts land at SPELL_EFFECT; advance the game clock with 'wait' until none is pending."""
    n = 0
    while env.pending_casts and env.mask().get('wait') == 'allowed' and n < limit:
        env.step('wait'); n += 1
    return n


def allowed(env):
    return {k for k, v in env.mask().items() if v == 'allowed'}


class MapCitations(unittest.TestCase):
    def test_lines(self):
        L = trait_use._map_text().split('\n')
        self.assertIn('call Kdt(12,$41303943,qxt)', L[83346 - 1]); self.assertIn('set qxt=function RcF', L[80625 - 1])
        self.assertIn('GetUnitAbilityLevel(wW[EPo],$41303943)+3', L[5705 - 1])
        self.assertIn('GetOwningPlayer(icF)!=Player(7) and GetOwningPlayer(icF)!=ccF', L[26733 - 1])
        self.assertIn('$41304241)<=0 and GetUnitTypeId(icF)!=$68303143 and GetUnitTypeId(icF)!=$68303135', L[26741 - 1])
        self.assertIn('CreateUnit(Player(PcF),GetUnitTypeId(icF),LcF,mcF', L[26749 - 1])
        self.assertIn('SetUnitAbilityLevel(hcF,$41303943,GcF-1)', L[26753 - 1])


class Wildcard(unittest.TestCase):
    def setUp(self):
        self.env = auto_env(); self.env.r = 20  # STATE SETUP for the round gate
        self.env.army.extend(ep.make_attacker(r) for r in ('h01C', 'h003')); self.env.observe()

    def test_navi_grants_three_once_shared_one_time(self):
        e = self.env
        self.assertIn('navi:UPo:2', allowed(e))
        self.assertTrue(e.step('navi:UPo:2')[3]['accepted'])
        self.assertEqual((e.navigation, e.wildcard_charges, e.wildcards), ('긴급소집', 3, 0))
        self.assertNotIn('navi:UPo:2', allowed(e)); self.assertNotIn('navi:UPo:3', allowed(e))
        e2 = auto_env(); e2.r = 19
        self.assertNotIn('navi:UPo:2', allowed(e2))

    def test_targets_and_clone(self):
        e = self.env; e.step('navi:UPo:2')
        special = next(a for a in e.army if a.raw == 'h01C'); common = next(a for a in e.army if a.raw == 'h003')
        special.ability_levels = {'X': 2}
        acts = {k for k in allowed(e) if k.startswith('wildcard:')}
        self.assertIn(f'wildcard:{special.uid}', acts)
        self.assertNotIn(f'wildcard:{common.uid}', acts)
        self.assertEqual(acts, {f'wildcard:{a.uid}' for a in e.army if ep.is_special(a.raw)})
        st = e.rng.getstate(); n = len(e.army)
        self.assertTrue(e.step(f'wildcard:{special.uid}')[3]['accepted'])
        new = e.army[-1]; e.observe()
        self.assertEqual((len(e.army), new.raw, e.wildcard_charges, e.rng.getstate()), (n + 1, 'h01C', 2, st))
        self.assertIsNone(new.ability_levels)  # fresh CreateUnit: no state copy
        self.assertNotEqual(new.uid, special.uid)
        self.assertEqual(special.ability_levels, {'X': 2})
        for _ in range(2):
            e.step(f'wildcard:{special.uid}')
        self.assertEqual(e.wildcard_charges, 0)
        self.assertFalse(e.step(f'wildcard:{special.uid}')[3]['accepted'])

    def test_invalid_no_change(self):
        e = self.env
        sp = next(a for a in e.army if a.raw == 'h01C')
        snap = lambda: (e.rng.getstate(), e.wildcard_charges, [(a.uid, a.raw) for a in e.army])
        s0 = snap()
        self.assertFalse(e.step(f'wildcard:{sp.uid}')[3]['accepted'])  # no charges
        e.step('navi:UPo:2'); s1 = snap()
        common = next(a for a in e.army if a.raw == 'h003')
        for act in (f'wildcard:{common.uid}', 'wildcard:999999', 'wildcard:', 'wildcard:abc'):
            self.assertFalse(e.step(act)[3]['accepted'], act)
            self.assertEqual(s1, snap())

    def test_combat_phase_allows_the_cast(self):
        e = auto_env(mode='event'); e.r = 20; e.army.append(ep.make_attacker('h01C')); e.observe()
        e.step('navi:UPo:2'); e.step('advance')
        self.assertEqual(e.observe()['phase'], 'combat')
        sp = next(a for a in e.army if a.raw == 'h01C')
        before = len(e.army)
        # RcF :26723 has no round or combat guard, so a held charge clones its target mid-fight.
        self.assertTrue(e.step(f'wildcard:{sp.uid}')[3]['accepted'])
        self.assertEqual(len(e.army), before + 1)
        self.assertEqual(e.army[-1].raw, 'h01C')

    def test_legacy_global_wildcards_not_doubled(self):
        e = EpisodeEnv(); e.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        e.r = 20; e.wildcards = 3  # legacy apply_unexposed path already granted
        self.assertNotIn('navi:UPo:2', allowed(e))


class Autonomy(unittest.TestCase):
    def test_env_does_not_claim_driver_measurements(self):
        a = auto_env().observe()['autonomy']
        self.assertEqual(a['teacher_deferral'], 'not_measured_by_env')

    def test_legacy_unexposed_hooks_refused_without_mutation(self):
        e = auto_env(); e.r = 25; e.army.append(ep.make_attacker('h01C'))
        before = (e.rng.getstate(), [(a.uid, a.raw) for a in e.army], dict(e.res), e.select_wisps, e.wildcards)
        for hook in (e.apply_unexposed_before_select, e.apply_unexposed_after_select):
            with self.assertRaises(RuntimeError):
                hook()
        self.assertEqual(before, (e.rng.getstate(), [(a.uid, a.raw) for a in e.army], dict(e.res), e.select_wisps, e.wildcards))

    def test_play_autonomous_requires_policy_and_autonomous_profile(self):
        from ordr import policy_driver as pd
        with self.assertRaises(ValueError):
            pd.play_autonomous(auto_env(), policy=None)

    def test_autonomous_rollout_trace_no_teacher(self):
        from ordr import policy_driver as pd, heuristic_teacher as ht
        real = ht.choose_teacher_action
        def boom(*a, **k):
            raise AssertionError('teacher called')
        ht.choose_teacher_action = boom
        try:
            env = auto_env(1000)
            trace = pd.play_autonomous(env, policy=lp.LinearSoftmaxPolicy(), max_steps=40)
        finally:
            ht.choose_teacher_action = real
        self.assertEqual(len(trace['steps']), 40)
        self.assertTrue(all(s['selected'] == s['executed'] and s['accepted'] for s in trace['steps']))
        self.assertEqual((trace['teacher_calls'], trace['deferrals'], trace['fallbacks']), (0, 0, 0))
        self.assertEqual(trace['profile'], 'autonomous')


class SyncRegistry(unittest.TestCase):
    def test_extracts_navi_prefixes_with_sources(self):
        reg = ai.sync_registry(trait_use._map_text())
        navi = {r['prefix']: r for r in reg if r['prefix'].startswith('NAVI_')}
        self.assertEqual(sorted(navi), [f'NAVI_{k}IDX' for k in range(1, 6)])
        self.assertEqual(navi['NAVI_1IDX']['function'], 'HPo'); self.assertEqual(navi['NAVI_1IDX']['line'], 83337)
        self.assertEqual(navi['NAVI_5IDX']['function'], 'ALo')
        self.assertTrue(all(r['classification'] in ('player_choice_navigation', 'unknown') for r in reg))
        self.assertEqual({r['classification'] for r in reg if not r['prefix'].startswith('NAVI_')} - {'unknown'}, set())


class PolicyV8(unittest.TestCase):
    def test_schema_and_pick(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 8)  # v9 appends after v8 (test_navi_gambler)
        self.assertEqual(lp.FEATURE_SCHEMA_V8, lp.FEATURE_SCHEMA_V7 + list(lp.WILDCARD_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V7)], lp.FEATURE_SCHEMA_V7)
        e = auto_env(); e.r = 20; e.army.append(ep.make_attacker('h01C')); e.observe(); e.step('navi:UPo:2')
        o = e.observe()
        w = np.zeros(len(lp.FEATURE_SCHEMA)); w[lp.FEATURE_SCHEMA.index('action:kind:wildcard')] = 9.0
        a, _ = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)
        self.assertTrue(a.startswith('wildcard:'))
        self.assertTrue(e.step(a)[3]['accepted'])
        v = lp.feature_vector(e.observe(), 'advance')
        self.assertAlmostEqual(v[lp.FEATURE_SCHEMA.index('obs:wildcard_charges')], 2 / 3)


if __name__ == '__main__':
    unittest.main()
