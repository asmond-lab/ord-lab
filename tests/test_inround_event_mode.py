"""Opt-in in-round event mode (EpisodeEnv step_mode='event') and boundary regression fixtures."""
import copy
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np

from ordr import episode as ep
from ordr import linear_policy as lp
from ordr.env import EpisodeEnv, REWARD_DEFEAT
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty
from tests.test_round_combat_split import FIX, CASES, _snap, _norm

FIXB = json.loads((Path(__file__).parent / 'fixtures' / 'round_boundary_groundtruth.json').read_text(encoding='utf8'))


def mk(seed=1000, diff=Difficulty.EASY, config=None, **kw):
    env = EpisodeEnv(); env.reset(seed, diff, config=FidelityConfig() if config is None else config, control_mode='policy', step_mode='event', **kw)
    return env


def play_round_event(env):
    r0 = env.r
    n = 0
    while env.r == r0 and not env.terminated:
        _o, _rew, _d, info = env.step('advance'); n += 1
        assert info['accepted'], info
        if env.lost:
            break
    return n


class BoundaryFixtures(unittest.TestCase):
    def test_fixture_from_pre_refactor_source(self):
        # The fixture is regenerated from the current ordr/episode.py (tests/fixtures/round_boundary_gen.py); the pin
        # records which source produced it. It was 05c106ad031b when the round phase fix landed; it was regenerated
        # again for the 0.5s cap cadence (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)` per spawn tick, n0o
        # :29300/:29318), which makes a line parked AT the limit drain all 20 credits inside the round.
        #
        # The pin is checked for shape, not against the live file: comparing to the live sha would fail on any
        # comment-only edit to episode.py. Staleness is caught by test_current_round_mode_matches_boundary_fixture.
        self.assertRegex(FIXB['episode_module_sha256'], r'^[0-9a-f]{64}$')
        # spawn_boundary_at_limit_1003 parks the line exactly at the easy cap of 100 and sets no spawn slack, so
        # under the faithful cadence the very first in-round evaluation is over the cap: 20 credits go in ~10s and
        # the run is lost in round 1. The old expectation (deaths 19) encoded the once-per-round sample, which
        # charged a single credit and let the round finish.
        at_limit = FIXB['cases']['spawn_boundary_at_limit_1003'][0]
        self.assertEqual(at_limit['deaths'], 0)
        self.assertTrue(at_limit['lost'])
        self.assertEqual(at_limit['r'], 1, 'lost inside round 1, so the round counter never advanced')
        self.assertEqual(at_limit['n_line'], 100, 'the loss fires at the cited cap, not above it')
        # One unit below the cap is a different story: it never charges, so the budget is untouched.
        self.assertEqual(FIXB['cases']['spawn_boundary_below_limit_1003'][0]['deaths'], 20)
        self.assertFalse(FIXB['cases']['spawn_boundary_below_limit_1003'][0]['lost'])
        self.assertEqual(FIXB['cases']['spawn_boundary_below_limit_1003'][0]['n_line'], 99)
        self.assertTrue(FIXB['cases']['r35_deadline_hard_1004'][0]['lost'])
        self.assertEqual(FIXB['cases']['r50_reset_hard_1004'][0]['deaths'], 0)

    def test_current_round_mode_matches_boundary_fixture(self):
        import importlib.util, sys, io, contextlib
        out = Path(tempfile.mkdtemp()) / 'b.json'
        spec = importlib.util.spec_from_file_location('bgen', Path(__file__).parent / 'fixtures' / 'round_boundary_gen.py')
        mod = importlib.util.module_from_spec(spec)
        argv = sys.argv; sys.argv = ['x', str(out)]
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                spec.loader.exec_module(mod)
        finally:
            sys.argv = argv
        self.assertEqual(json.loads(out.read_text(encoding='utf8'))['cases'], FIXB['cases'])


class EventModeContract(unittest.TestCase):
    def test_mode_validation_and_default(self):
        env = EpisodeEnv(); env.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        self.assertEqual(env.step_mode, 'round')
        self.assertNotIn('phase', env.observe())
        with self.assertRaises(ValueError):
            env.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy', step_mode='bogus')
        with self.assertRaises(ValueError):
            env.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='legacy', step_mode='event')

    def test_event_mode_advance_only_equals_round_groundtruth(self):
        """Event mode must reproduce the round-mode trace exactly, including the cap-driven losses.

        Re-baselined with the fixture: the 0.5s cap cadence (:28078/:58329) shortens the policy cases to a
        loss inside the round the line first passes 100, so the comparison is now over 3-7 rounds instead
        of 12. The point of the test is unchanged and non-vacuous: both step modes must agree row for row,
        and each compared row carries the per-round death drain the cadence produces.
        """
        for case, (seed, diff, mode, empty, rounds) in CASES.items():
            if mode != 'policy':
                continue
            env = mk(seed, diff)
            if empty:
                env.army.clear()
            out = []
            for _ in range(rounds):
                if env.terminated:
                    break
                steps = play_round_event(env)
                # Every round that survives to its end was genuinely paused mid-round. The terminal round
                # can finish in a single step: once the line is over the cap the 20 credits drain in ~10s
                # (:29318, one per 0.5s), i.e. inside the first decision interval - so there is no second
                # decision to pause at. Requiring >1 there would pin the old once-per-round sample again.
                if not env.lost:
                    self.assertGreater(steps, 1, case)
                else:
                    self.assertGreaterEqual(steps, 1, case)
                out.append(_snap(env))
                if env.lost:
                    break
            self.assertGreaterEqual(len(out), 3, case)
            self.assertTrue(out[-1]['lost'], case)
            self.assertEqual(out[-1]['deaths'], 0, case)
            self.assertEqual(out, _norm(FIX['cases'][case]), case)

    def test_observation_phase_time_and_mask(self):
        env = mk()
        o = env.observe()
        self.assertEqual((o['step_mode'], o['phase'], o['combat_time']), ('event', 'build', 0.0))
        env.step('advance')
        o = env.observe()
        self.assertEqual(o['phase'], 'combat')
        self.assertAlmostEqual(o['combat_time'], ep.DECISION_INTERVAL)
        self.assertEqual(o['next_event']['kind'], 'decision_interval')
        self.assertNotIn('boss_hp_initial', o)
        allowed = [k for k, v in o['mask'].items() if v == 'allowed']
        self.assertIn('advance', allowed)
        self.assertGreater(len(allowed), 1,
                           'the map has no mid-round phase ban, so more than advance stays available')
        self.assertIn('recycle', allowed, 'a carried A09G stays castable mid-round')

    def test_unmasked_actions_are_rejected_without_side_effects(self):
        env = mk()
        env.res['gold'] = 10 ** 6
        env.step('advance')
        st, gold, t, army = env.rng.getstate(), env.res['gold'], env._rc.t, len(env.army)
        # A non-string action and an alias the autonomous profile never exposes stay rejected; both are
        # env-side guard rails, not map rules.
        for a in (12, 'select_wisp', 'fuse'):
            _o, rew, _d, info = env.step(a)
            self.assertFalse(info['accepted'], a)
            self.assertEqual(rew, 0)
            self.assertIn(info['reject_reason'], ('not_supported_in_combat', 'not_allowed'))
        env.observe(); env.mask()
        self.assertEqual((env.rng.getstate(), env.res['gold'], env._rc.t, len(env.army)), (st, gold, t, army))

    def test_map_actions_run_mid_round(self):
        env = mk()
        env.res['gold'] = 10 ** 6
        env.step('advance')
        army_before = len(env.army)
        # The supply handler OCF :22425 has no round or combat test, and RoundCombat shares ctx.army by
        # reference, so the bought unit joins the fight already in progress.
        _o, _rew, _d, info = env.step('buy_supply')
        self.assertTrue(info['accepted'])
        self.assertEqual(len(env.army), army_before + 1)
        self.assertIs(env._rc.army, env.army)

    def test_terminal_reward_once_and_reset_clears_combat(self):
        env = mk(1004, Difficulty.HARD, config=FidelityConfig(story_track='cited-route'))
        env.r = 35; env.story_k = 0
        # The deadline rides the round-END trigger (o0o <- yk <- H0o :14334), so round 35 is fought to its end first.
        rew = None; info = {}
        for _ in range(64):
            _o, rew, done, info = env.step('advance')
            if done:
                break
        self.assertTrue(info['accepted'] and done and env.lost)
        self.assertEqual(rew, REWARD_DEFEAT)
        _o, rew2, _d, info2 = env.step('advance')
        self.assertEqual((info2['accepted'], rew2), (False, 0))
        env2 = mk(); env2.step('advance'); self.assertIsNotNone(env2._rc)
        env2.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy', step_mode='event')
        self.assertIsNone(env2._rc)
        self.assertEqual((env2.observe()['phase'], env2.r), ('build', 1))


class MidCombatResearch(unittest.TestCase):
    def _find(self):
        env = mk(1000)
        for _ in range(400):
            env.step('advance')
            if env._rc is None:
                continue
            o = env.observe()
            for uid in o['mask']['available_research']:
                before = {a.raw: ep.UP.bonus(a.raw, env.levels) for a in env.army}
                lv = dict(env.levels); ep.UP.research(uid, lv)
                if any(ep.UP.bonus(a.raw, lv) > before[a.raw] for a in env.army) and env.line:
                    return env, uid
        self.fail('no mid-combat research found on TRAIN seed 1000')

    def test_policy_research_mid_combat_changes_remaining_combat_and_persists(self):
        env, uid = self._find()
        o = env.observe()
        self.assertIn(f'research:{uid}', lp.policy_legal_actions(o))
        lvl0, res0, gold0, r0, t0 = env.levels.get(uid, 0), env.researched, env.res['gold'], env.r, env._rc.t
        st0 = env.rng.getstate()
        base = copy.deepcopy(env)
        _o, rew, _d, info = env.step(f'research:{uid}')
        self.assertTrue(info['accepted'])
        self.assertEqual(rew, 0)
        self.assertEqual(env.rng.getstate(), st0)  # research consumes no RNG, no time
        self.assertEqual(env._rc.t, t0)
        self.assertEqual(env.levels[uid], lvl0 + 1)
        self.assertLess(env.res['gold'], gold0)
        self.assertEqual(env._rc.researched, res0 + 1)
        self.assertEqual(env._rc.ub, {})  # bonus cache rebuilt for the remaining ticks
        self.assertEqual(info['ledger'][0]['source'], f'research:{uid}')
        # remaining combat uses the new bonus
        env.step('advance')
        self.assertTrue(any(v == ep.UP.bonus(k, env.levels) for k, v in env._rc.ub.items()) or env._rc is None)
        play_round_event(env); play_round_event(base)
        self.assertEqual((env.r, base.r), (r0 + 1, r0 + 1))
        self.assertEqual(env.researched, base.researched + 1)  # finish() did not overwrite the mid-combat research
        self.assertEqual(env.levels[uid], base.levels.get(uid, 0) + 1)
        hp = lambda e: sum(u[0] for u in e.line)
        self.assertNotEqual((hp(env), env.res['gold'], env.rng.getstate()), (hp(base), base.res['gold'], base.rng.getstate()))

    def test_repeated_zero_time_research_is_bounded_by_resources(self):
        env, _uid = self._find()
        n = 0
        while any(a.startswith('research:') for a in lp.policy_legal_actions(env.observe())) and n < 10000:
            a = next(a for a in lp.policy_legal_actions(env.observe()) if a.startswith('research:'))
            self.assertTrue(env.step(a)[3]['accepted']); n += 1
        self.assertLess(n, 10000)


class PolicySchemaV3(unittest.TestCase):
    def test_prefix_and_phase_features(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 3)
        self.assertEqual(lp.FEATURE_SCHEMA_V3[:len(lp.FEATURE_SCHEMA_V2)], lp.FEATURE_SCHEMA_V2)
        self.assertEqual(lp.FEATURE_SCHEMA_V3[len(lp.FEATURE_SCHEMA_V2):], list(lp.PHASE_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V3)], lp.FEATURE_SCHEMA_V3)
        env = mk(); env.step('advance')
        o = env.observe()
        v = lp.feature_vector(o, 'advance')
        self.assertEqual(len(v), len(lp.FEATURE_SCHEMA))
        self.assertEqual(v[lp.FEATURE_SCHEMA.index('obs:in_combat')], 1.0)
        self.assertAlmostEqual(v[lp.FEATURE_SCHEMA.index('obs:combat_time_frac')], o['combat_time'] / o['combat_length'])
        rv = lp.feature_vector(mk().observe(), 'advance')
        self.assertEqual(rv[len(lp.FEATURE_SCHEMA_V2):len(lp.FEATURE_SCHEMA_V3)], [0.0, 0.0])

    def test_v2_migration(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / 'w.json'
            w = list(np.arange(len(lp.FEATURE_SCHEMA_V2), dtype=float))
            p.write_text(json.dumps({'weights': w, 'feature_schema': list(lp.FEATURE_SCHEMA_V2)}), encoding='utf8')
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p)
            pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
            self.assertEqual(list(pol.weights[:len(w)]), w)
            self.assertEqual(list(pol.weights[len(w):]), [0.0] * (len(lp.FEATURE_SCHEMA) - len(w)))


if __name__ == '__main__':
    unittest.main()
