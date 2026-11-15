"""Explicit autonomous profile (no hidden env choices on the policy path) and the 항법 catalog."""
import json
import tempfile
import unittest
from test_wildcard_autonomy import TestArithmeticRoll  # step 28
from pathlib import Path

import numpy as np

from ordr import episode as ep
from ordr import linear_policy as lp
from ordr import navigation as nav
from ordr import trait_use
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

HELD = FidelityConfig(wisp_track='held')


def auto_env(seed=1000, mode='round'):
    env = EpisodeEnv(); env.reset(seed, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous', step_mode=mode, roll_state=TestArithmeticRoll(seed))
    return env


class Profile(unittest.TestCase):
    def test_contract_and_provenance(self):
        env = auto_env()
        a = env.observe()['autonomy']
        self.assertEqual(a, {'profile': 'autonomous', 'auto_open_wisps': False, 'auto_plan': False, 'teacher_deferral': 'not_measured_by_env',
                             'automatic_strategy_spend': False, 'env_chooses_select_wisp_unit': False,
                             'native_game_automation': ['unit auto-attack in combat', 'income/round rewards']})
        for bad in (dict(config=FidelityConfig()), dict(config=HELD, auto_research=True), dict(config=HELD, auto_shop=True),
                    dict(config=HELD, control_mode='legacy')):
            kw = dict(control_mode='policy'); kw.update(bad)
            with self.assertRaises(ValueError):
                EpisodeEnv().reset(1000, Difficulty.EASY, profile='autonomous', **kw, roll_state=TestArithmeticRoll(1000))

    def test_compat_profile_reports_its_hidden_choices(self):
        env = EpisodeEnv(); env.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        a = env.observe()['autonomy']
        self.assertEqual(a['profile'], 'compat')
        self.assertTrue(a['auto_open_wisps'])
        self.assertTrue(a['env_chooses_select_wisp_unit'])

    def test_select_wisp_is_a_player_choice(self):
        env = auto_env(); env.select_wisps = 1
        m = env.mask()
        self.assertEqual(m['select_wisp'], 'unavailable')
        picks = sorted(k for k, v in m.items() if k.startswith('select_wisp:') and v == 'allowed')
        self.assertEqual(picks, sorted(f'select_wisp:{r}' for r in ep.UV))
        st = env.rng.getstate(); n = len(env.army)
        self.assertTrue(env.step('select_wisp:h005')[3]['accepted'])
        self.assertEqual((env.army[-1].raw, len(env.army), env.select_wisps, env.rng.getstate()), ('h005', n + 1, 0, st))
        self.assertFalse(env.step('select_wisp:h005')[3]['accepted'])
        env.select_wisps = 1
        self.assertFalse(env.step('select_wisp:h0AL')[3]['accepted'])  # not a common
        self.assertEqual(env.select_wisps, 1)

    def test_autonomous_never_auto_opens_and_no_e0ix_in_army(self):
        # RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
        # n0o :29300/:29318). This used to advance four times and then open a wisp; with the faithful
        # cadence the line crosses easy's cap of 100 during that fourth round and the run is lost (all 20
        # credits in ~10s), so open_wisp is masked and the assertion no longer has a live episode to check.
        # Three advances still reach the state the test is about - held wisps accumulate and are never
        # auto-opened - and the 20 death credits are provably intact, i.e. the cap was not involved yet.
        env = auto_env()
        for _ in range(3):
            env.step('advance')
        self.assertEqual((env.r, env.deaths, env.lost), (4, 20, False))
        self.assertEqual(env.held_wisps, 2 * (env.r - 1))
        self.assertFalse(any(a.raw == 'e0IX' for a in env.army))
        n = len(env.army); h = env.held_wisps
        env.step('open_wisp')
        self.assertEqual((len(env.army), env.held_wisps), (n + 1, h - 1))

    def test_the_cap_ends_this_advance_only_sequence_in_round_4(self):
        """The old four-advance sequence is now a terminal one - pin that instead of hiding it.

        Same driver as the test above: advancing without opening keeps fielding no army, so the 29/55/75
        line units spawned in rounds 1-3 are never killed, and round 4's wave pushes the line past easy's
        cap of 100. The map then charges one death credit per 0.5s (:29318) and the run dies inside that
        round with the line parked just over the cap.
        """
        from ordr.rules import BASE_LIMIT, Difficulty
        env = auto_env()
        for _ in range(4):
            env.step('advance')
        self.assertTrue(env.terminated)
        self.assertTrue(env.lost)
        self.assertEqual(env.deaths, 0)
        self.assertEqual(env.r, 4, 'lost inside round 4, so the round counter never advanced')
        self.assertGreaterEqual(len(env.line), BASE_LIMIT[Difficulty.EASY])
        self.assertLess(len(env.line), BASE_LIMIT[Difficulty.EASY] + 20)
        self.assertEqual(env.mask().get('open_wisp'), 'unavailable')


class WispInvariant(unittest.TestCase):
    def test_held_then_open_immediately_equals_legacy_auto_open(self):
        """RNG/order invariant: income wisps opened right after each advance == legacy auto-open (story off).

        RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
        n0o :29300/:29318). The invariant itself is unchanged and is the whole point of this test: opening
        held wisps immediately must produce the same RNG/army/line sequence as the legacy auto-open path.
        What changed is that the policy cases now END at the round the line first exceeds 100 - the run
        loses with all 20 credits spent in ~10s - so the comparison is over that many rows instead of 12.
        Because the fixture was regenerated, re-assert the cap-lose shape so a truncated fixture cannot
        make this pass vacuously.
        """
        from tests.test_round_combat_split import CASES, FIX, _snap, _norm
        compared = 0
        for case, (seed, diff, mode, empty, rounds) in CASES.items():
            if mode != 'policy':
                continue
            env = EpisodeEnv(); env.reset(seed, diff, config=HELD, control_mode='policy')
            while env.held_wisps:
                env.step('open_wisp')
            if empty:
                env.army.clear()
            out = []
            for _ in range(rounds):
                if env.terminated:
                    break
                env._advance()
                while env.held_wisps and not env.lost:
                    env.step('open_wisp')
                out.append(_snap(env))
                if env.lost:
                    break
            self.assertGreaterEqual(len(out), 3, case)
            self.assertTrue(out[-1]['lost'], case)
            self.assertEqual(out[-1]['deaths'], 0, case)
            self.assertEqual(out, _norm(FIX['cases'][case]), case)
            compared += 1
        self.assertGreaterEqual(compared, 5, 'the policy cases are the ones this invariant covers')


class Navigation(unittest.TestCase):
    def test_catalog_citations(self):
        L = trait_use._map_text().split('\n')
        for i, p in ((83337, 'NAVI_1IDX'), (83338, 'NAVI_2IDX'), (83339, 'NAVI_3IDX'), (83340, 'NAVI_4IDX'), (83341, 'NAVI_5IDX')):
            self.assertIn(f'call AcF("{p}"', L[i - 1])
        self.assertIn('BlzTriggerRegisterPlayerSyncEvent', L[4041 - 1])
        for ln in (5813, 5831, 5849):
            self.assertIn('set DW[mPo]=true', L[ln - 1])
        self.assertEqual(len([c for c in nav.CHOICES if c[1] != 'ALo']), 12)
        self.assertEqual(nav.implemented(), ['navi:UPo:2', 'navi:UPo:3', 'navi:random'])  # step38: UPo:3+random full
        self.assertIn('navi:UPo:1', nav.partial())

    def test_unsupported_choices_not_in_mask(self):
        env = auto_env(); env.r = 20
        m = env.mask()
        for c in nav.CHOICES:
            if c[4] == 'unsupported':  # step 8: 'partial' choices (modelled subset, documented gaps) are exposed
                self.assertNotIn(c[0], m)
            else:
                self.assertEqual(m[c[0]], 'allowed')
        self.assertEqual(env.observe()['navigation_catalog']['implemented'], ['navi:UPo:2', 'navi:UPo:3', 'navi:random'])


class PolicyV7(unittest.TestCase):
    def test_schema_and_select_pick(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 7)  # v8 appends after v7 (test_wildcard_autonomy)
        self.assertEqual(lp.FEATURE_SCHEMA_V7, lp.FEATURE_SCHEMA_V6 + list(lp.SELECT_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V7)], lp.FEATURE_SCHEMA_V7)
        env = auto_env(); env.select_wisps = 1
        o = env.observe()
        w = np.zeros(len(lp.FEATURE_SCHEMA)); w[lp.FEATURE_SCHEMA.index('select_wisp:raw:h008')] = 9.0
        a, _ = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)
        self.assertEqual(a, 'select_wisp:h008')
        self.assertTrue(env.step(a)[3]['accepted'])

    def test_v6_migration(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / 'w.json'
            w = list(np.arange(1, len(lp.FEATURE_SCHEMA_V6) + 1, dtype=float))
            p.write_text(json.dumps({'weights': w, 'feature_schema': list(lp.FEATURE_SCHEMA_V6)}), encoding='utf8')
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p)
            pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
            self.assertEqual(list(pol.weights[:len(w)]), w)


if __name__ == '__main__':
    unittest.main()
