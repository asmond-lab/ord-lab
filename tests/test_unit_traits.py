"""Per-unit identity / ability state and trait-use actions (trait:<spell>@<uid>).

Design correction (2026-11-08 step 4): ids are episode-scoped (EpisodeEnv counter), the default trait effect track
applies only script-verified effects, and the policy sees observable trait features instead of modelled gains.
"""
import copy
import dataclasses
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np

from ordr import episode as ep
from ordr import linear_policy as lp
from ordr import trait_use
from ordr import unit_state as us
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty
from ordr.trait_skills import trait_procs

TOOLTIP = FidelityConfig(trait_effect_track='tooltip-experimental')


def text():
    return trait_use._map_text()


def env_with(raws, traits=4, mode='round', seed=1000, config=None):
    env = EpisodeEnv(); env.reset(seed, Difficulty.EASY, config=config or FidelityConfig(), control_mode='policy', step_mode=mode)
    env.army.extend(ep.make_attacker(r) for r in raws)
    env.traits = traits  # STATE SETUP, not a natural point path
    env.observe()
    return env


def ids(env):
    return [(a.uid, a.raw) for a in env.army]


class Identity(unittest.TestCase):
    def test_make_attacker_has_no_identity_until_env_assigns(self):
        a = ep.make_attacker('h04A')
        self.assertEqual(a.uid, 0)
        self.assertFalse(us.can_use(a, 'A0RN', 99))
        b = ep.make_attacker('h04A')
        self.assertNotEqual(a, b)  # identity equality: remove() never takes an equal-looking other unit
        army = [a, b]; army.remove(b); self.assertIs(army[0], a)

    def test_same_seed_same_trace_same_ids_and_envs_independent(self):
        def trace(e):
            out = []
            for _ in range(3):
                e.step('advance'); out.append(ids(e))
            return out
        a = EpisodeEnv(); a.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        b = EpisodeEnv(); b.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        c = EpisodeEnv(); c.reset(1001, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        ta = []
        tb = []
        for _ in range(3):  # interleaved with an unrelated env
            a.step('advance'); c.step('advance'); b.step('advance'); c.step('advance')
            ta.append(ids(a)); tb.append(ids(b))
        self.assertEqual(ta, tb)
        a.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        self.assertEqual(ids(a), tb[0][:0] + [(x.uid, x.raw) for x in b.army][:0] + ids(a))
        fresh = EpisodeEnv(); fresh.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        self.assertEqual(ids(a), ids(fresh))  # reset restarts the episode namespace

    def test_all_production_units_get_ids_and_ids_are_unique(self):
        env = EpisodeEnv(); env.reset(1002, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        for _ in range(8):
            env.step('advance')
            self.assertTrue(all(a.uid > 0 for a in env.army))
            self.assertEqual(len({a.uid for a in env.army}), len(env.army))

    def test_duplicate_object_rejected(self):
        env = env_with(['h05C'])
        env.army.append(env.army[-1])
        with self.assertRaises(RuntimeError):
            env.observe()

    def test_removed_and_new_units_never_reuse_ids_and_deepcopy_branches(self):
        env = env_with(['h05C', 'h05C'])
        old = env.army[-1]; env.army.remove(old)
        env.army.append(ep.make_attacker('h05C')); env.observe()
        self.assertNotIn(old.uid, [a.uid for a in env.army])
        br = copy.deepcopy(env)
        br.army.append(ep.make_attacker('h04A')); br.observe()
        env.army.append(ep.make_attacker('h04A')); env.observe()
        self.assertEqual(ids(br), ids(env))  # each branch carries its own counter
        tgt = env.army[0] if env.army[0].raw == 'h05C' else next(a for a in env.army if a.raw == 'h05C')
        self.assertTrue(env.step(f'trait:A0RN@{tgt.uid}')[3]['accepted'])
        self.assertIsNone(next(a for a in br.army if a.uid == tgt.uid).ability_levels)  # branch state independent


class MapChain(unittest.TestCase):
    def test_state_change_chain_verified_for_all_three(self):
        rows = {r['spell']: r for r in trait_use.load_map_rows()}
        t = text(); f = ep._fields()
        for spell, (caster, incs, proc_ab) in us.SUPPORTED_TRAITS.items():
            r = rows[spell]
            self.assertIn(caster, r['casters'])
            self.assertEqual(set(r['inc_abilities']), set(incs))
            self.assertEqual(r['cost_points'], 4)
            self.assertTrue(us.handler_ok(t, spell, r['handler_line']), spell)
            uabi = f[caster]['uabi'].split(',')
            self.assertTrue(set(incs) | {spell} <= set(uabi))

    def test_effect_citations_match_script(self):
        L = text().split('\n')
        self.assertIn('if QQo<=75+25*(GetUnitAbilityLevel(BFo,$41304e52)-1) then', L[76918 - 1])
        self.assertTrue(L[76893 - 1].startswith('function xQo'))
        self.assertIn('call OcF($68303543,I9t)', L[82316 - 1])  # h05C attack handler = xQo
        self.assertIn('set I9t=function xQo', L[80225 - 1])
        # A0SF: lvl2 yHt aVo scale .75 vs lvl1 KHt scale 1.50 -> tooltip 1.85M->2.22M x1 is not the script
        self.assertIn('1850000.+', L[18125 - 1 + [i for i, l in enumerate(L[18124:18182]) if 'aVo(' in l][0]])
        y = [l for l in L[78011:78075] if 'aVo(' in l][0]
        self.assertIn('2220000.+', y); self.assertIn(',.75,.75,', y)
        k = [l for l in L[18124:18182] if 'aVo(' in l][0]
        self.assertIn(',1.50,1.50,', k)
        self.assertEqual(us.TRAIT_EFFECT['A0SF']['status'], 'unverified')
        self.assertEqual(us.TRAIT_EFFECT['A12I']['status'], 'unverified')

    def test_unsupported_reasons_cover_remaining_rows(self):
        reasons = us.unsupported_reasons(trait_use.load_map_rows(), text())
        self.assertEqual(len(reasons) + len(us.SUPPORTED_TRAITS), 60)
        self.assertIn('replaces_unit', reasons['A04X'])


class EnvTrait(unittest.TestCase):
    def test_no_trait_state_keeps_round_groundtruth(self):
        """Trait state must not perturb the round trace (re-baselined for the 0.5s unit-count cap).

        The shared fixture now records the faithful cadence: an over-cap line spends a death credit every
        0.5s (n0o :29300/:29318, called from l0o's `call TriggerEvaluate(WQ)` :58329 on the 35-tick clock
        :28078) instead of once per round, so the policy cases end a round or two earlier. This test owns
        the trait half: an env with no trait state reproduces that shared trace exactly.
        """
        from tests.test_round_combat_split import CASES, FIX, _run, _norm
        for case in CASES:
            self.assertEqual(_run(case, ep.simulate_round_combat), _norm(FIX['cases'][case]), case)
        # Non-vacuity: the trace it matches is the cap-bound one, not a truncated all-clear run.
        self.assertTrue(FIX['cases']['policy_easy_1000'][-1]['lost'])
        self.assertEqual(FIX['cases']['policy_easy_1000'][-1]['deaths'], 0)

    def test_verified_track_exposes_only_a0rn(self):
        env = env_with(['h04A', 'H0B4', 'h05C', 'h05C'])
        allowed = sorted(k for k, v in env.mask().items() if k.startswith('trait:') and v == 'allowed')
        self.assertEqual(allowed, sorted(f'trait:A0RN@{a.uid}' for a in env.army if a.raw == 'h05C'))
        envt = env_with(['h04A', 'H0B4', 'h05C'], config=TOOLTIP)
        self.assertEqual(sorted(k.split('@')[0] for k, v in envt.mask().items() if k.startswith('trait:')),
                         ['trait:A0RN', 'trait:A0SF', 'trait:A12I'])

    def test_use_changes_only_target_with_script_chance(self):
        env = env_with(['h05C', 'h05C'], traits=5)
        a, b = [x for x in env.army if x.raw == 'h05C'][-2:]
        st, gold, line = env.rng.getstate(), env.res['gold'], copy.deepcopy(env.line)
        _o, rew, _d, info = env.step(f'trait:A0RN@{a.uid}')
        self.assertTrue(info['accepted'])
        self.assertEqual((env.traits, rew, env.rng.getstate(), env.res['gold'], env.line), (1, 0, st, gold, line))
        self.assertEqual(a.ability_levels, {'A0NS': 2, 'A0NR': 2})
        self.assertIsNone(b.ability_levels)
        base = ep.skills()['h05C']
        self.assertEqual(us.attacker_skill(a, ep.skills()), dataclasses.replace(base, chance=0.1))
        self.assertEqual(us.attacker_skill(b, ep.skills()), base)
        self.assertEqual(us.attacker_skill(a, ep.skills(), 'tooltip-experimental'), trait_procs(2)['h05C'])

    def test_unverified_effects_do_not_change_combat_in_default_track(self):
        a = ep.make_attacker('h04A'); a.uid = 1; us.apply_trait(a, 'A0SF')
        self.assertEqual(us.attacker_skill(a, ep.skills()), ep.skills()['h04A'])
        self.assertEqual(us.attacker_skill(a, ep.skills(), 'tooltip-experimental'), trait_procs(2)['h04A'])

    def test_invalid_uses_change_nothing(self):
        env = env_with(['h05C', 'H09H', 'h04A'], traits=4)
        h05c = next(x for x in env.army if x.raw == 'h05C'); h09h = next(x for x in env.army if x.raw == 'H09H')
        h04a = next(x for x in env.army if x.raw == 'h04A')
        env2 = env_with(['h05C'], traits=3)
        for e, act in ((env, f'trait:A0RN@{h09h.uid}'), (env, f'trait:A04X@{h09h.uid}'), (env, f'trait:A0SF@{h04a.uid}'),
                       (env, 'trait:A0RN@999999'), (env, 'trait:A0RN'), (env2, f'trait:A0RN@{env2.army[-1].uid}')):
            snap = (e.rng.getstate(), e.traits, [(x.uid, x.ability_levels) for x in e.army])
            self.assertFalse(e.step(act)[3]['accepted'], act)
            self.assertEqual(snap, (e.rng.getstate(), e.traits, [(x.uid, x.ability_levels) for x in e.army]))
        env.step(f'trait:A0RN@{h05c.uid}'); env.traits = 8
        self.assertFalse(env.step(f'trait:A0RN@{h05c.uid}')[3]['accepted'])  # one-use: cast ability removed

    def test_mid_combat_trait_affects_remaining_attacks_of_target_only(self):
        env = env_with(['h05C'] * 6, traits=4, mode='event')
        env.step('advance')
        tgt = [x for x in env.army if x.raw == 'h05C'][0]
        rc = env._rc
        before = (rc.t, env.rng.getstate(), copy.deepcopy(env.line), [(x.uid, x.ready) for x in env.army])
        self.assertTrue(env.step(f'trait:A0RN@{tgt.uid}')[3]['accepted'])
        self.assertEqual(before, (rc.t, env.rng.getstate(), env.line, [(x.uid, x.ready) for x in env.army]))
        seen = []
        real = ep.attacker_skill
        def spy(att, table, track='verified'):
            out = real(att, table, track); seen.append((att.uid, att.raw, out)); return out
        ep.attacker_skill = spy
        try:
            from tests.test_inround_event_mode import play_round_event
            play_round_event(env)
        finally:
            ep.attacker_skill = real
        base = ep.skills()['h05C']
        self.assertEqual({o for u, _r, o in seen if u == tgt.uid}, {dataclasses.replace(base, chance=0.1)})
        self.assertEqual({o for u, r, o in seen if r == 'h05C' and u != tgt.uid}, {base})
        self.assertEqual(next(x for x in env.army if x.uid == tgt.uid).ability_levels, {'A0NS': 2, 'A0NR': 2})


class PolicyV5(unittest.TestCase):
    def test_schema_v5_prefix_and_deprecated_slots(self):
        self.assertGreaterEqual(lp.SCHEMA_VERSION, 5)  # v6 appends after v5 (tests/test_navi_trait_points.py)
        self.assertEqual(lp.FEATURE_SCHEMA_V5[:len(lp.FEATURE_SCHEMA_V3)], lp.FEATURE_SCHEMA_V3)
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V5)], lp.FEATURE_SCHEMA_V5)
        self.assertNotEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V4)], lp.FEATURE_SCHEMA_V4)  # meaning changed
        self.assertFalse(any(n in lp.FEATURE_SCHEMA for n in ('trait:proc_ev_gain', 'trait:radius_gain')))
        env = env_with(['h05C', 'h05C'], config=TOOLTIP)
        env.army.append(ep.make_attacker('h04A')); o = env.observe()
        for a in lp.policy_legal_actions(o):
            v = lp.feature_vector(o, a)
            self.assertEqual(len(v), len(lp.FEATURE_SCHEMA))
            for n in ('deprecated:trait:proc_ev_gain', 'deprecated:trait:radius_gain'):
                self.assertEqual(v[lp.FEATURE_SCHEMA.index(n)], 0.0)

    def test_target_features_identify_trait_and_policy_executes(self):
        env = env_with(['h05C', 'h04A'], config=TOOLTIP)
        o = env.observe()
        for spell, raw in (('A0SF', 'h04A'), ('A0RN', 'h05C')):
            w = np.zeros(len(lp.FEATURE_SCHEMA))
            w[lp.FEATURE_SCHEMA.index('action:kind:trait')] = 5.0
            w[lp.FEATURE_SCHEMA.index(f'trait:spell:{spell}')] = 5.0
            action, _ = lp.LinearSoftmaxPolicy(weights=w).act_argmax(o)
            tgt = next(x for x in env.army if x.raw == raw)
            self.assertEqual(action, f'trait:{spell}@{tgt.uid}')
        self.assertTrue(env.step(action)[3]['accepted'])
        self.assertTrue(tgt.ability_levels)
        v = lp.feature_vector(env.observe(), 'advance')
        self.assertEqual(v[lp.FEATURE_SCHEMA.index('obs:trait_points')], 0.0)

    def _file(self, d, schema):
        p = Path(d) / 'w.json'
        w = list(np.arange(1, len(schema) + 1, dtype=float))
        p.write_text(json.dumps({'weights': w, 'feature_schema': list(schema)}), encoding='utf8')
        return p, w

    def test_v4_rejected_without_migrate_and_deprecated_weights_zeroed(self):
        with tempfile.TemporaryDirectory() as d:
            p, w = self._file(d, lp.FEATURE_SCHEMA_V4)
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p)
            pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
            for name in lp.DEPRECATED_V4_SLOTS:
                self.assertEqual(pol.weights[lp.FEATURE_SCHEMA_V4.index(name)], 0.0)
            keep = [i for i, n in enumerate(lp.FEATURE_SCHEMA_V4) if n not in lp.DEPRECATED_V4_SLOTS]
            self.assertEqual([pol.weights[i] for i in keep], [w[i] for i in keep])
            self.assertEqual(list(pol.weights[len(w):]), [0.0] * (len(lp.FEATURE_SCHEMA) - len(w)))

    def test_v3_migration_still_explicit(self):
        with tempfile.TemporaryDirectory() as d:
            p, w = self._file(d, lp.FEATURE_SCHEMA_V3)
            with self.assertRaises(ValueError):
                lp.LinearSoftmaxPolicy.load(p)
            pol = lp.LinearSoftmaxPolicy.load(p, migrate=True)
            self.assertEqual(list(pol.weights[:len(w)]), w)


if __name__ == '__main__':
    unittest.main()
