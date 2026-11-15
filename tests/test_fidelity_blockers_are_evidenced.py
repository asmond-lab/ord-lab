"""FIDELITY_BLOCKERS is data, not a switch: every entry left in it can change an episode outcome, and every removed
entry carries a re-checkable reason. Three items were removed on audit evidence for the measurement run
(profile='autonomous', control_mode='policy', FidelityConfig(wisp_track='held'), story_track='off').

These tests fail on a plausible change, not on reworded prose:
  - wiring gain_evolution_exp into any ordr/ path, or reading evolution_active outside it, trips the source scan,
  - turning the story path on for the default config trips the story assertions,
  - dropping the compat refusal or the roll_source gate trips the compat test,
  - regrowing or further shrinking the list trips the two-entry test,
  - seeding the engine, re-weighting or duplicating a pool add, drawing pool SU, or passing entropy at a call site
    trips the RNG source scan; vague blocker prose that hides which half is unknown trips the wording test.
"""
import ast
import re
import unittest
from pathlib import Path

from ordr import eval_preflight as EP
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

ROOT = Path(__file__).resolve().parents[1]
ORDR = ROOT / 'ordr'
ENV_SRC = (ORDR / 'env.py').read_text(encoding='utf-8-sig')
PREFLIGHT_SRC = (ORDR / 'eval_preflight.py').read_text(encoding='utf-8-sig')
SCRIPT_SRC = (ROOT / 'waves' / 'ordr-2331-rules' / 'unpack' / 'war3map-recovered.j').read_text(
    encoding='utf-8', errors='replace')
MEASUREMENT_CONFIG = FidelityConfig(wisp_track='held')

# Every UnitPoolAddUnitType(pool, $XXXXXXXX, weight) in the map script: (pool, rawcode, weight-as-written).
POOL_ADDS = re.findall(r'UnitPoolAddUnitType\(\s*(\w+)\s*,\s*\$([0-9a-f]{8})\s*,\s*([0-9.]+)\s*\)', SCRIPT_SRC)
# Every PlaceRandomUnit(pool, ...) call line, and the pools handed to it.
DRAW_LINES = [line for line in SCRIPT_SRC.splitlines() if 'PlaceRandomUnit(' in line]
DRAWN_POOLS = sorted({m for m in re.findall(r'PlaceRandomUnit\(\s*(\w+)\s*,', SCRIPT_SRC)})

def _ordr_modules():
    return sorted(ORDR.glob('*.py'))

def _trees():
    return [(path, ast.parse(path.read_text(encoding='utf-8-sig'))) for path in _ordr_modules()]

def _call_sites(name):
    """Files under ordr/ that CALL `name` (attribute or bare call), by AST - strings and comments excluded."""
    hits = []
    for path, tree in _trees():
        for node in ast.walk(tree):
            if not isinstance(node, ast.Call):
                continue
            fn = node.func
            if (isinstance(fn, ast.Attribute) and fn.attr == name) or (isinstance(fn, ast.Name) and fn.id == name):
                hits.append((path.name, node.lineno))
    return hits

def _def_sites(name):
    """Files under ordr/ that DEFINE `name`."""
    hits = []
    for path, tree in _trees():
        for node in ast.walk(tree):
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == name:
                hits.append(path.name)
    return hits

def _loads_outside(name, function):
    """(file, line) for every attribute READ of `name` in ordr/ outside `function`'s body."""
    hits = []
    for path, tree in _trees():
        inside = set()
        for node in ast.walk(tree):
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == function:
                inside = set(range(node.lineno, (node.end_lineno or node.lineno) + 1))
        for node in ast.walk(tree):
            if isinstance(node, ast.Attribute) and node.attr == name and isinstance(node.ctx, ast.Load):
                if node.lineno not in inside:
                    hits.append((path.name, node.lineno))
    return hits

def _measurement_env(seed=1000):
    env = EpisodeEnv()
    env.reset(seed, Difficulty.EASY, config=MEASUREMENT_CONFIG, control_mode='policy', profile='autonomous')
    return env


class BlockerList(unittest.TestCase):
    def test_exactly_one_entry_q005_and_rng_resolved(self):
        # Step34: the rng entry moved to RESOLVED_BLOCKERS on engine-external evidence (user decision t30).
        self.assertEqual(len(EP.FIDELITY_BLOCKERS), 1)
        (quest,) = EP.FIDELITY_BLOCKERS
        self.assertTrue(quest.startswith('quest: Q005'))
        self.assertIn('wildcard', quest)
        self.assertFalse(any(b.startswith('rng:') for b in EP.FIDELITY_BLOCKERS))
        self.assertEqual([r['id'] for r in EP.RESOLVED_BLOCKERS], ['rng'])
        self.assertTrue(EP.RESOLVED_BLOCKERS[0]['was'].startswith('rng: PlaceRandomUnit'))

    def test_removed_prefixes_do_not_regrow(self):
        # These three were the only non-RNG, non-Q005 entries; any reappearance needs new evidence.
        for prefix in ('source: evolution', 'labels: story', 'compat profile:'):
            with self.subTest(prefix=prefix):
                self.assertFalse(any(b.startswith(prefix) for b in EP.FIDELITY_BLOCKERS))

class ResolvedRng(unittest.TestCase):
    """The distribution is source data (map half, pinned here); the engine half is engine-external evidence."""

    def test_script_never_seeds_the_engine_stream(self):
        self.assertEqual(SCRIPT_SRC.count('SetRandomSeed'), 0)

    def test_pool_distribution_is_uniform_weight_one(self):
        self.assertEqual(len(POOL_ADDS), 382)
        self.assertEqual({weight for _, _, weight in POOL_ADDS}, {'1.'})

    def test_no_call_site_passes_entropy(self):
        # PlaceRandomUnit(pool, player, x, y, facing): every call is positioned, never random-times-random.
        self.assertEqual(len(DRAW_LINES), 13)
        for line in DRAW_LINES:
            with self.subTest(line=line[:60]):
                self.assertIn('PlaceRandomUnit(', line)
                self.assertRegex(line, r',bj_UNIT_FACING\)+$')   # position/facing args only, no random input

    def test_only_13_of_14_pools_are_drawn(self):
        pools = {}
        for pool, raw, _ in POOL_ADDS:
            pools.setdefault(pool, []).append(raw)
        self.assertEqual(len(pools), 14)
        self.assertEqual(len(DRAWN_POOLS), 13)
        self.assertEqual(sorted(set(pools) - set(DRAWN_POOLS)), ['SU'])
        self.assertEqual(len(pools['SU']), 14)                       # populated, never drawn
        drawn_entries = [raw for pool in DRAWN_POOLS for raw in pools[pool]]
        self.assertEqual(len(drawn_entries), 368)                     # 13 drawn pools hold 368 member entries
        for pool in DRAWN_POOLS:
            self.assertEqual(len(pools[pool]), len(set(pools[pool])), pool)  # no rawcode added twice to one pool

    def test_jump_pool_spread_makes_the_order_matter(self):
        from ordr import episode as ep
        jump = [raw for pool, raw, _ in POOL_ADDS if pool == 'JU'][:6]
        dps = [ep.unit_dps(bytes.fromhex(raw).decode(), {}) for raw in jump]   # {} pins out episode-global upgrade state
        self.assertEqual(len(dps), 6)
        self.assertGreater(max(dps) / min(dps), 2.5)                   # ~2.9x: which member is drawn changes the line

    def test_blocker_states_exact_distribution_and_unknown_order(self):
        rng = EP.RESOLVED_BLOCKERS[0]['was']
        self.assertIn('source-exact', rng)          # the pool data is not in doubt
        self.assertIn('order', rng)                 # what is unknown is the sampling sequence
        self.assertIn('unobservable', rng)
        for fact in ('382', '1.0', '368', '13 drawn pools', '0 SetRandomSeed'):
            with self.subTest(fact=fact):
                self.assertIn(fact, rng)             # the wording carries the numbers its evidence pins

class RemovedEvolution(unittest.TestCase):
    def test_gain_evolution_exp_has_exactly_one_production_caller(self):
        self.assertEqual(_def_sites('gain_evolution_exp'), ['env.py'])
        self.assertEqual([name for name, _line in _call_sites('gain_evolution_exp')], ['env.py'])

    def test_scanner_is_not_vacuous(self):
        # Control: the same AST scan does find calls that the episode path really makes.
        self.assertTrue(_call_sites('_quest_slot_done'))
        self.assertTrue(_call_sites('make_attacker'))

    def test_evolution_active_is_read_only_in_its_own_guard(self):
        self.assertEqual(_loads_outside('evolution_active', 'gain_evolution_exp'), [])
        self.assertIn('if not self._evolution_opened or self.evolution_active:', ENV_SRC)

    def test_evolution_exp_stays_zero_without_that_caller(self):
        env = _measurement_env()
        self.assertEqual((env.evolution_exp, env.evolution_active), (0, False))

class RemovedStoryLabels(unittest.TestCase):
    def test_story_metadata_strings_are_only_metadata(self):
        story_src = (ORDR / 'story_rewards.py').read_text(encoding='utf-8-sig')
        self.assertIn('ForGroup LCt :29420', story_src)
        self.assertIn('ForGroup XCt :65197', story_src)
        self.assertIn('ForGroup group algebra', ENV_SRC)  # contract metadata only, not executable

    def test_default_config_keeps_story_off(self):
        self.assertEqual(FidelityConfig().story_track, 'off')
        self.assertFalse(_measurement_env().story_enabled)

    def test_story_gate_string_still_present(self):
        self.assertIn(
            "self.story_enabled = ep.USE_STORY and config.story_track in ('optimistic-zero-travel', 'cited-route')",
            ENV_SRC)

class RemovedCompat(unittest.TestCase):
    def test_compat_profile_is_refused_before_any_episode(self):
        self.assertIn('profile is not autonomous', PREFLIGHT_SRC)

        class Compat:
            profile = 'compat'
            roll_source = 'compat-unguarded'
            invalid = None

        with self.assertRaises(EP.PreflightRefused):
            EP.require_source_verified(Compat())

    def test_autonomous_measurement_env_passes_the_source_gate(self):
        env = _measurement_env()
        self.assertEqual((env.profile, env.roll_source), ('autonomous', 'guarded-map-lcg'))
        self.assertIsNone(EP.require_source_verified(env))

class KeptQ005(unittest.TestCase):
    """Q005 stays a blocker because the charge it gates is spendable: the spend appends a unit to the army."""

    def test_granted_charge_is_offered_and_spend_clones_a_unit(self):
        import ordr.episode as ep
        env = _measurement_env()
        env.wildcard_charges = 1                       # as granted by navi:UPo:2 (env.py:785)
        env.army.append(ep.make_attacker(ep.WILDCARD_SPECIAL_UNITS[0]))
        offered = {k: v for k, v in env.mask().items() if k.startswith('wildcard:') and v == 'allowed'}
        self.assertEqual(len(offered), 1)
        uid = int(next(iter(offered)).split(':', 1)[1])
        before = len(env.army)
        env.step(f'wildcard:{uid}')
        self.assertEqual(len(env.army), before + 1)     # a real clone joins the line army
        self.assertEqual(env.army[-1].raw, ep.WILDCARD_SPECIAL_UNITS[0])
        self.assertEqual(env.wildcard_charges, 0)


if __name__ == '__main__':
    unittest.main()
