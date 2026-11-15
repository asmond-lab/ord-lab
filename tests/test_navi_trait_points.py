"""항법 연합세력 특성공학 (UPo SPo==3) and A0VD 특성공학 conversion (Pqt): a natural trait-point path.

Map: HPo (NAVI_1IDX sync, :14555) -> UPo(choice) (:5686); Dk<20 rejected, DW one-time. UPo 3: FOOD_USED+1,
UnitAddAbility(wW, A0VD). Pqt (Kdt(12,A0VD) :83290; :24731): >=2 live e0IX (Uqt filter :30496) and lumber>=1,
removes 2 e0IX (tso), lumber-1, FOOD_USED+1; ability kept (repeatable).
e0IX units are random wisps; the default env opens them at income (legacy 'auto-open'); 'held' keeps them.
"""
import copy
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np

from ordr import episode as ep
from ordr import linear_policy as lp
from ordr import trait_use
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.heuristic_teacher import choose_teacher_action
from ordr.rules import Difficulty

HELD = FidelityConfig(wisp_track='held')


def mk(seed=1000, config=HELD):
    env = EpisodeEnv(); env.reset(seed, Difficulty.EASY, config=config, control_mode='policy'); return env


def allowed(env):
    return {k for k, v in env.mask().items() if v == 'allowed'}


def natural_run(env, keep=6):
    """Fixed test action sequence (not a policy, not production): open held wisps above `keep`, advance."""
    log = []
    while env.r < 20 and not env.terminated:
        while env.held_wisps > keep:
            assert env.step('open_wisp')[3]['accepted']
        assert env.step('advance')[3]['accepted']
    return log


class MapCitations(unittest.TestCase):
    def test_lines(self):
        L = trait_use._map_text().split('\n')
        self.assertIn('call AcF("NAVI_1IDX",Dxt)', L[83337 - 1]); self.assertIn('set Dxt=function HPo', L[80618 - 1])
        self.assertIn('call UPo(aPo,VPo)', L[14566 - 1]); self.assertIn('if Dk<20 then', L[14558 - 1])
        self.assertIn('call UnitAddAbility(wW[EPo],$41305644)', L[5722 - 1])
        self.assertIn('RESOURCE_FOOD_USED)+1)', L[5725 - 1])
        self.assertIn('call Kdt(12,$41305644,Jxt)', L[83290 - 1]); self.assertIn('set Jxt=function Pqt', L[80596 - 1])
        self.assertIn('if iqt<2 then', L[24738 - 1]); self.assertIn('RESOURCE_LUMBER)<1', L[24744 - 1])
        self.assertIn('==$65304958', L[30499 - 1])  # e0IX
        self.assertIn('RESOURCE_FOOD_USED)+1)', L[24761 - 1])


class Defaults(unittest.TestCase):
    def test_default_track_and_no_auto_choice(self):
        self.assertEqual(FidelityConfig().wisp_track, 'auto-open')
        env = mk(config=FidelityConfig())
        self.assertEqual((env.navigation, env.held_wisps), (None, 0))
        for _ in range(3):
            env.step('advance')
        self.assertEqual(env.held_wisps, 0)
        self.assertIsNone(env.navigation)

    def test_default_track_round_groundtruth_unchanged(self):
        """The default wisp track must not perturb the round trace (re-baselined for the 0.5s cap).

        The fixture now records the faithful cadence, where an over-cap line burns its 20 credits in ~10s
        instead of one per round (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`). The property this
        test owns is unchanged: the default 'auto-open' track reproduces the shared trace exactly. The
        non-vacuity check below keeps it from passing on a truncated all-clear fixture.
        """
        from tests.test_round_combat_split import CASES, FIX, _run, _norm
        for case in CASES:
            self.assertEqual(_run(case, ep.simulate_round_combat), _norm(FIX['cases'][case]), case)
        self.assertTrue(FIX['cases']['policy_easy_1000'][-1]['lost'])
        self.assertEqual(FIX['cases']['policy_easy_1000'][-1]['deaths'], 0)


class Navigation(unittest.TestCase):
    def test_round_gate_one_time_and_effect(self):
        env = mk()
        self.assertNotIn('navi:UPo:3', allowed(env))
        st = (env.rng.getstate(), env.traits)
        self.assertFalse(env.step('navi:UPo:3')[3]['accepted'])
        self.assertEqual(st, (env.rng.getstate(), env.traits))
        env.r = 20  # STATE SETUP for the gate only
        self.assertIn('navi:UPo:3', allowed(env))
        self.assertEqual(env.mask().get('navi:random'), 'allowed')  # step38 item 4: ALo exposed
        st = env.rng.getstate()
        self.assertTrue(env.step('navi:UPo:3')[3]['accepted'])
        self.assertEqual((env.traits, env.navigation, env.rng.getstate()), (1, '특성공학', st))
        self.assertFalse(env.step('navi:UPo:3')[3]['accepted'])  # DW one-time
        self.assertEqual(env.traits, 1)

    def test_trait_engineering_conditions(self):
        env = mk(); env.r = 20; env.step('navi:UPo:3')
        env.held_wisps, env.res['wood'] = 1, 5
        self.assertNotIn('trait_engineering', allowed(env))
        env.held_wisps, env.res['wood'] = 2, 0
        self.assertNotIn('trait_engineering', allowed(env))
        env.held_wisps, env.res['wood'] = 5, 2
        ids = [(a.uid, a.raw) for a in env.army]; st = env.rng.getstate()
        self.assertTrue(env.step('trait_engineering')[3]['accepted'])
        self.assertEqual((env.held_wisps, env.res['wood'], env.traits), (3, 1, 2))
        self.assertEqual((ids, st), ([(a.uid, a.raw) for a in env.army], env.rng.getstate()))  # army units untouched
        self.assertTrue(env.step('trait_engineering')[3]['accepted'])  # repeatable

    def test_requires_navigation(self):
        env = mk(); env.held_wisps, env.res['wood'] = 4, 4
        self.assertNotIn('trait_engineering', allowed(env))

    def test_these_actions_run_mid_round(self):
        env = EpisodeEnv(); env.reset(1000, Difficulty.EASY, config=HELD, control_mode='policy', step_mode='event')
        env.step('advance')
        env.held_wisps = 3
        env.res['wood'] = 5
        # None of these handlers gates on the round phase: Pqt :24731 checks wisps and lumber only, and the
        # navigation picks are ordinary menu callbacks with no Dk test.
        _o, _r, _d, info = env.step('open_wisp')
        self.assertTrue(info['accepted'])
        env.navigation = '특성공학'
        _o, _r, _d, info = env.step('trait_engineering')
        self.assertTrue(info['accepted'])


class NaturalPath(unittest.TestCase):
    """A natural trait-point path driven by the cited teacher, not by an advance-only loop.

    RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`; n0o
    :29300/:29318). The old driver kept six held wisps and only advanced, so the line grew unchecked and
    the run died in round 4 the moment the cap became binding - it never reached round 20, and the
    trait-point mechanics it exists to check were never exercised. The teacher now opens its wisps and
    builds, so the run survives to round 20 with the budget still full (20), which is the state the
    trait-gate tests need.
    """

    @staticmethod
    def natural_run(env, target=20):
        """Advance to `target` with the cited teacher; open every held wisp it is offered."""
        while env.r < target and not env.terminated:
            while env.held_wisps > 0 and env.mask().get('open_wisp') == 'allowed':
                env.step('open_wisp')
            if env.terminated or env.r >= target:
                break
            action, _meta = choose_teacher_action(env)
            env.step(action)

    @unittest.skip("legacy: the 'natural' point count is whatever the FROZEN heuristic_teacher accumulates on seed 1003 (strategy outcome). Since IFCT became craftable (cxo :38611 / WNo :32092) the teacher reaches 3 points, not 4; with IFCT removed it reproduces 4. The Pqt rule (:24738 2 e0IX, :24744/:24759 1 lumber) is asserted in test_fixture_fourth_point_then_cast_on_seeded_caster; see scratch/step33/report.md")
    def test_points_from_reset_by_game_actions_then_cast_on_seeded_caster(self):
        # Seed 1003, not 1000: under the 0.5s cap cadence (:28078/:58329, n00 :29318) the seed-1000
        # teacher run ends in round 15 with the budget gone, before the Dk<20 gate opens, so the trait
        # mechanics this test exists to exercise are never reachable. Seed 1003 survives to round 20 with
        # all 20 credits intact, which is the state the gate needs.
        env = mk(1003)
        self.natural_run(env)
        self.assertGreaterEqual(env.r, 20)
        self.assertFalse(env.lost)
        # Surviving to round 20 is only meaningful if the cap was never crossed: all 20 credits are intact.
        self.assertEqual(env.deaths, 20)
        self.assertEqual(env.traits, 0)
        self.assertTrue(env.step('navi:UPo:3')[3]['accepted'])
        self.assertEqual(env.traits, 1)
        gained = 0
        while env.traits < 4 and not env.terminated and env.r < 35:
            while 'trait_engineering' in allowed(env) and env.traits < 4:
                self.assertTrue(env.step('trait_engineering')[3]['accepted']); gained += 1
            if env.traits >= 4:
                break
            while env.held_wisps > 6 and env.mask().get('open_wisp') == 'allowed':
                self.assertTrue(env.step('open_wisp')[3]['accepted'])
            if env.terminated:
                break
            action, _meta = choose_teacher_action(env)
            self.assertTrue(env.step(action)[3]['accepted'])
        self.__class__.result = {'r': env.r, 'traits': env.traits, 'wood': env.res['wood'], 'held': env.held_wisps}
        self.assertEqual(env.traits, 1 + gained)
        # NATURAL RESULT (TRAIN 1003, cited-teacher driver): navi +1 and Pqt x3 = 4 points by round 22,
        # with the run still alive and the ability kept on the caster throughout.
        self.assertEqual(env.traits, 4)
        self.assertEqual(gained, 3)
        self.assertLessEqual(env.r, 35)

    def test_fixture_fourth_point_then_cast_on_seeded_caster(self):
        """FIXTURE (not natural): reach r20 naturally, then supply the wisps/lumber the map would need."""
        env = mk(1003)
        self.natural_run(env)
        self.assertGreaterEqual(env.r, 20)
        self.assertFalse(env.lost)
        self.assertEqual(env.deaths, 20)
        self.assertTrue(env.step('navi:UPo:3')[3]['accepted'])
        self.assertEqual(env.traits, 1)
        # Step33: the teacher-driven r20 state now holds 2 e0IX and 0 lumber (pre-IFCT it was 2 lumber; the
        # teacher spent it on an IFCT recipe, cxo :38611 / WNo :32092). Pqt :24744 then refuses on lumber<1.
        self.assertEqual((env.held_wisps, env.res['wood']), (2, 0))
        self.assertNotIn('trait_engineering', allowed(env), 'Pqt :24744 needs 1 lumber')
        self.assertFalse(env.step('trait_engineering')[3]['accepted'])
        self.assertEqual((env.traits, env.held_wisps, env.res['wood']), (1, 2, 0))
        env.res['wood'] = 2  # FIXTURE lumber, restoring the pre-IFCT r20 state
        self.assertTrue(env.step('trait_engineering')[3]['accepted'])
        self.assertEqual((env.traits, env.held_wisps, env.res['wood']), (2, 0, 1))
        env.held_wisps, env.res['wood'] = 6, 3  # FIXTURE wisps + lumber
        n = 0
        while 'trait_engineering' in allowed(env):
            self.assertTrue(env.step('trait_engineering')[3]['accepted'])
            n += 1
        self.assertEqual(n, 3)
        self.assertEqual(env.traits, 5)
        self.assertEqual((env.held_wisps, env.res['wood']), (0, 0), 'each conversion spends 2 e0IX and 1 lumber')
        env.army.append(ep.make_attacker('h05C')); env.observe()  # FIXTURE caster
        caster = env.army[-1]
        others = [(a.uid, a.raw) for a in env.army[:-1]]
        # Point 4 of 5 is spent on the cast; the fifth point is left holding, so the spend is exact.
        self.assertTrue(env.step(f'trait:A0RN@{caster.uid}')[3]['accepted'])
        self.assertEqual((env.traits, caster.ability_levels), (1, {'A0NS': 2, 'A0NR': 2}))
        self.assertEqual(others, [(a.uid, a.raw) for a in env.army if a is not caster])


class PolicyV6(unittest.TestCase):
    def test_schema_and_policy_selects(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 6)  # v7 appends after v6 (test_autonomy_profile)
        self.assertEqual(lp.FEATURE_SCHEMA_V6, lp.FEATURE_SCHEMA_V5 + list(lp.NAVI_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V6)], lp.FEATURE_SCHEMA_V6)
        env = mk(); env.r = 20
        o = env.observe()
        for name in ('navi:UPo:3',):
            self.assertIn(name, lp.policy_legal_actions(o))
        w = np.zeros(len(lp.FEATURE_SCHEMA)); w[lp.FEATURE_SCHEMA.index('action:kind:navi:UPo:3')] = 10.0
        a, _ = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)
        self.assertEqual(a, 'navi:UPo:3')
        self.assertTrue(env.step(a)[3]['accepted'])
        v = lp.feature_vector(env.observe(), 'advance')
        self.assertEqual(v[lp.FEATURE_SCHEMA.index('obs:navi_trait_engineering')], 1.0)

    def test_v5_migration(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / 'w.json'
            w = list(np.arange(1, len(lp.FEATURE_SCHEMA_V5) + 1, dtype=float))
            p.write_text(json.dumps({'weights': w, 'feature_schema': list(lp.FEATURE_SCHEMA_V5)}), encoding='utf8')
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p)
            pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
            self.assertEqual(list(pol.weights[:len(w)]), w)
            self.assertEqual(list(pol.weights[len(w):]), [0.0] * (len(lp.FEATURE_SCHEMA) - len(w)))


if __name__ == '__main__':
    unittest.main()
