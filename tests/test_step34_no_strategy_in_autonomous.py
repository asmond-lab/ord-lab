"""Step34 guard: hand-written strategy stays off the autonomous (learning) path.

Two independent checks:
  1. Static (ast): `play_current_heuristic` is no longer defined in ordr/env.py, it lives only in
     ordr/legacy_drivers.py, and no autonomous module imports legacy_drivers, run_easy_episode or any
     episode strategy function (pick_target, choose_next_fuse, ...), nor calls EpisodeEnv's
     legacy-only helpers.
  2. Runtime tripwire: every strategy function in ordr.episode and every legacy-only EpisodeEnv helper
     is patched to raise, then autonomous episodes are stepped with seeded random legal actions (both
     step modes) and LinearSoftmaxPolicy.act is exercised on the live observations. Any call fails.
The strategy functions themselves cannot be moved out of ordr/episode.py: the frozen
ordr/heuristic_teacher.py (byte-identical by rule) calls them as `ep.<name>`.
Seeds used here are smoke seeds, not evaluation seeds; no numbers are reported.
"""
import ast
import random
import unittest
from pathlib import Path
from unittest import mock

from ordr.fidelity import FidelityConfig

ROOT = Path(__file__).resolve().parent.parent
AUTONOMOUS = ('linear_policy.py', 'learn_smoke.py', 'policy_driver.py', 'aux_objective.py',
              'aux_train.py', 'replay_dataset.py', 'replay_selection.py', 'bc.py')
STRATEGY_FUNCS = ('pick_target', 'pick_targets', 'advance_target', 'choose_next_fuse',
                  'choose_next_upgrade', 'fuse', '_plan', '_miss', 'prospective_levels',
                  'run_easy_episode', 'chain_ready')
LEGACY_ENV_METHODS = ('_fuse', '_can_fuse', 'apply_unexposed_before_select', 'apply_unexposed_after_select')
BANNED_IMPORTS = ('legacy_drivers', 'play_current_heuristic', 'run_easy_episode', 'heuristic_teacher')


def _tree(name):
    p = ROOT / 'ordr' / name
    return ast.parse(p.read_text(encoding='utf-8-sig'), filename=name)


class StaticPlacement(unittest.TestCase):
    def test_driver_moved_out_of_env(self):
        env_defs = {n.name for n in ast.walk(_tree('env.py')) if isinstance(n, ast.FunctionDef)}
        self.assertNotIn('play_current_heuristic', env_defs)
        legacy_defs = {n.name for n in ast.walk(_tree('legacy_drivers.py')) if isinstance(n, ast.FunctionDef)}
        self.assertIn('play_current_heuristic', legacy_defs)

    def test_autonomous_modules_do_not_reach_strategy(self):
        offenders = []
        for name in AUTONOMOUS:
            if not (ROOT / 'ordr' / name).exists():
                continue
            tree = _tree(name)
            for node in ast.walk(tree):
                if isinstance(node, (ast.Import, ast.ImportFrom)):
                    mods = [a.name for a in node.names] + ([node.module] if getattr(node, 'module', None) else [])
                    for m in mods:
                        if any(b in m for b in BANNED_IMPORTS):
                            offenders.append(f'{name}: import {m}')
                elif isinstance(node, ast.Attribute):
                    if node.attr in STRATEGY_FUNCS + LEGACY_ENV_METHODS + ('play_current_heuristic',):
                        offenders.append(f'{name}:{node.lineno} .{node.attr}')
                elif isinstance(node, ast.Name) and node.id in ('play_current_heuristic', 'run_easy_episode', 'pick_target'):
                    offenders.append(f'{name}:{node.lineno} {node.id}')
        self.assertEqual(offenders, [])


class RuntimeTripwire(unittest.TestCase):
    def test_autonomous_episodes_never_call_strategy(self):
        import ordr.episode as ep
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        from ordr import linear_policy as LP
        hits = []

        def trip(n):
            def f(*a, **k):
                hits.append(n)
                raise AssertionError('strategy reached: ' + n)
            return f
        patches = [mock.patch.object(ep, n, trip(n)) for n in STRATEGY_FUNCS if hasattr(ep, n)]
        patches += [mock.patch.object(EpisodeEnv, m, trip(m)) for m in LEGACY_ENV_METHODS]
        for p in patches:
            p.start()
        try:
            steps = 0
            for seed in (1000, 1001):
                for mode in ('round', 'event'):
                    env = EpisodeEnv()
                    env.reset(seed, Difficulty.EASY, config=FidelityConfig(wisp_track='held'),
                              control_mode='policy', profile='autonomous', step_mode=mode)
                    rng = random.Random(seed)
                    n = 0
                    while not env.terminated and n < 600:
                        obs = env.observe()
                        acts = LP.policy_legal_actions(obs)
                        if n % 40 == 0:
                            LP.LinearSoftmaxPolicy().act(obs, random.Random(n))
                        rest = [a for a in acts if a != 'advance']
                        a = rng.choice(rest) if rest and rng.random() < 0.8 else rng.choice(acts)
                        env.step(a)
                        n += 1
                    steps += n
            self.assertGreater(steps, 0)
        finally:
            for p in patches:
                p.stop()
        self.assertEqual(hits, [])

    def test_legacy_driver_refuses_policy_mode(self):
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy', profile='autonomous')
        with self.assertRaises(ValueError):
            play_current_heuristic(env)


class IfctObservation(unittest.TestCase):
    def test_ifct_lv_observed_and_priced(self):
        from ordr.env import EpisodeEnv
        from ordr.rules import Difficulty
        from ordr import episode as ep
        from ordr import linear_policy as LP
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy', profile='autonomous')
        obs = env.observe()
        self.assertIn('ifct_lv', obs)
        self.assertEqual(obs['ifct_lv'], ep.ifct_lv(env.res))
        rows = ep.recipe_ifct_rows()
        self.assertEqual(len(rows), 6, rows)  # IF01-IF06, one IFCT row each
        ability = sorted(rows)[0]
        c0 = LP.action_cost('fuse:' + ability, dict(obs, ifct_lv=0))
        c5 = LP.action_cost('fuse:' + ability, dict(obs, ifct_lv=5))
        self.assertEqual(c5[0], c0[0])           # gold unchanged: IFCT is lumber only (cxo :38611-:38619)
        self.assertEqual(c5[1] - c0[1], 5)       # lumber inflated by Lv[p] (WNo :32096)


class ContractText(unittest.TestCase):
    def test_env_contract_matches_midcombat_and_engine_external(self):
        src = (ROOT / 'ordr' / 'env.py').read_text(encoding='utf-8-sig')
        for stale in ('mid-combat not modelled', 'fail-closes quest_swap', 'weights unknown', 'event mode rejects, fail-closed'):
            self.assertNotIn(stale, src)
        self.assertIn('engine-external: Blizzard.j ModuloInteger', src)
        self.assertIn('docs/engine-external-evidence.md', src)
        from ordr.env import COMBAT_SUPPORTED
        self.assertIn('mask-allowed:*', COMBAT_SUPPORTED)
        audit = (ROOT / 'ordr' / 'action_audit.py').read_text(encoding='utf-8-sig')
        self.assertNotIn('build phase only', audit)
        self.assertNotIn('IFCT unread', audit)

if __name__ == '__main__':
    unittest.main()
