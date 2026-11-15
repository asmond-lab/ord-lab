"""A11S level growth: which `lp` writes the source justifies, and that the wired ones actually move.

A11S is the lane-damage ability: the line reads `(.79+.01*level)` (:6871, :8756, :13051, :13065), `lp`
starts at 21 (:57269, scale 1.0), and every lane unit is stamped with the owner's current `lp` when it is
created (:52244-:52245 `set X0o=lp[m0o]` / SetUnitAbilityLevel, :52301/:52324 in l0o). A unit already in
the lane keeps the level it was stamped with, so growth only reaches units created afterwards.

Every `lp`-on-A11S write in the script, with the verdict this test pins:

  :14691  HVt  `set lp[DVt]=lp[DVt]+20`  IM04 fusion           +20  MODELED   recipe IM04 is in the table
  :15221  Gvo  `set lp[mvo]=lp[mvo]+5`   item grant            +5   MODELED   AI20 is in the item pool
  :22012  Nmo  `set lp[Qmo]=lp[Qmo]+10`  TR05 fusion           +10  MODELED   recipe TR05 is in the table
  :27577  SUo  `set lp[jUo]=lp[jUo]-10`  TR29 fusion ('koby')  -10  MODELED   the one decrease
  :51648  fNo  `set lp[aNo]=lp[aNo]+10`  h048 (perona) created +10  MODELED   unit-creation growth
  :51659  fNo  `set lp[aNo]=lp[aNo]+10`  h041 (aokiji) created +10  MODELED   unit-creation growth
  :28808  --   `set lp[ueo]=lp[ueo]+7`   ET02 saint pick, uQ==2  +7  NOT MODELED: no `uQ` in the sim
  :28810  --   `set lp[ueo]=lp[ueo]+3`   ET02 more on Lp==6      +3  NOT MODELED: no Lp==6 tier
  :62573  o9F  `set lp[H5o]=lp[H5o]+10`  h075 chest (A0KQ)      +10  NOT MODELED: no chest subsystem

`lp` itself is never clamped by the script; it only becomes an ability level when a unit is stamped, and
SetUnitAbilityLevel clamps to A11S's w3a `alev` of 46. Hence A11S_MAX_LEVEL and effective_a11s_level().
"""
from __future__ import annotations

import unittest

from ordr import episode as ep
from ordr.combat import (A11S_GROWTH_IM04, A11S_GROWTH_ITEM, A11S_GROWTH_TR05, A11S_GROWTH_UNIT,
                         A11S_ITEM_GROWTH, A11S_MAX_LEVEL, A11S_RECIPE_GROWTH, A11S_SHRINK_TR29,
                         A11S_UNIT_GROWTH, STARTING_A11S_LEVEL, a11s_after, a11s_recipe_delta,
                         damage_scale, effective_a11s_level)
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.objects import UNPACK
from ordr.rules import Difficulty

SPAWN_TICK = 0.5

SCRIPT = UNPACK / 'war3map-recovered.j'


def _script_lines():
    return SCRIPT.read_bytes().decode('utf-8', 'replace').splitlines()


def _line_number(statement):
    """The single script line holding `statement` verbatim."""
    hits = [i + 1 for i, text in enumerate(_script_lines()) if text.strip() == statement]
    assert len(hits) == 1, (statement, hits)
    return hits[0]


def _fresh_env(seed=1000):
    env = EpisodeEnv()
    env.reset(seed, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
    return env


class EveryCitedWriteStillExists(unittest.TestCase):
    """Each wired rule must name a statement that is really at the line it claims."""

    def test_modeled_recipe_writes(self):
        for rule, line in ((A11S_GROWTH_IM04, 14691), (A11S_GROWTH_TR05, 22012), (A11S_SHRINK_TR29, 27577)):
            self.assertEqual(_line_number(rule.snippet), line, rule.note)
            self.assertIn(str(line), rule.note)

    def test_modeled_item_and_unit_writes(self):
        self.assertEqual(_line_number(A11S_GROWTH_ITEM.snippet), 15221)
        self.assertIn('15221', A11S_GROWTH_ITEM.note)
        # :51648 and :51659 are the same statement for the two payer rawcodes, so this one is not unique.
        repeated = [i + 1 for i, t in enumerate(_script_lines()) if t.strip() == A11S_GROWTH_UNIT.snippet]
        self.assertEqual(repeated, [51648, 51659])
        self.assertIn('51648', A11S_GROWTH_UNIT.note)
        self.assertIn('51659', A11S_GROWTH_UNIT.note)

    def test_unmodeled_writes_exist_but_are_absent_from_the_tables(self):
        # ET02's saint pick and the h075 chest are visible in the script and deliberately not wired.
        self.assertEqual(_line_number('set lp[ueo]=lp[ueo]+7'), 28808)
        self.assertEqual(_line_number('set lp[ueo]=lp[ueo]+3'), 28810)
        self.assertEqual(_line_number('set lp[H5o]=lp[H5o]+10'), 62573)
        self.assertNotIn('ET02', A11S_RECIPE_GROWTH)
        self.assertNotIn('h075', A11S_UNIT_GROWTH)
        self.assertNotIn('h075', A11S_ITEM_GROWTH)


class TheTablesMatchTheSource(unittest.TestCase):
    def test_recipe_deltas(self):
        self.assertEqual(A11S_RECIPE_GROWTH, {'IM04': 20, 'TR05': 10, 'TR29': -10})

    def test_item_deltas(self):
        self.assertEqual(A11S_ITEM_GROWTH, {'AI20': 5})
        self.assertTrue(A11S_GROWTH_ITEM.snippet.endswith('+5'))

    def test_unit_deltas(self):
        self.assertEqual(A11S_UNIT_GROWTH, {'h041': 10, 'h048': 10})

    def test_the_cap_is_the_ability_level_count(self):
        # w3a A11S `alev`; SetUnitAbilityLevel clamps to it, so the level damage reads never exceeds it.
        self.assertEqual(A11S_MAX_LEVEL, 46)
        self.assertEqual(effective_a11s_level(STARTING_A11S_LEVEL), STARTING_A11S_LEVEL)
        self.assertEqual(effective_a11s_level(10_000), A11S_MAX_LEVEL)
        self.assertEqual(effective_a11s_level(-5), 0)

    def test_lp_itself_is_never_clamped(self):
        self.assertEqual(a11s_after(21, 20), 41)
        self.assertEqual(a11s_after(21, -10), 11)
        self.assertEqual(a11s_after(46, 20), 66)  # the script keeps writing past the ability's ceiling

    def test_a_recipe_delta_adds_the_units_it_creates(self):
        self.assertEqual(a11s_recipe_delta('TR29'), -10)
        self.assertEqual(a11s_recipe_delta('NOT_A_RECIPE'), 0)
        # A recipe that consumes a rawcode appearing in its outputs still only pays the unit growth once.
        self.assertEqual(a11s_recipe_delta('IM04', [('h041', 1)]), 30)
        self.assertEqual(a11s_recipe_delta('IM04', [('h003', 2)]), 20)


class FusionGrowthMovesTheLevel(unittest.TestCase):
    def test_im04_fusion_adds_twenty(self):
        env = _fresh_env()
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL)
        ep.add_a11s_recipe(env, 'IM04', [])
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL + 20)

    def test_tr29_fusion_subtracts_ten(self):
        env = _fresh_env()
        ep.add_a11s_recipe(env, 'TR29', [])
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL - 10)

    def test_a_created_unit_pays_its_own_write(self):
        env = _fresh_env()
        ep.add_a11s_unit(env, 'h041')
        ep.add_a11s_unit(env, 'h048')
        ep.add_a11s_unit(env, 'h003')  # not a paying rawcode
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL + 20)


class TheFusionPathIsWired(unittest.TestCase):
    """The callback must reach the level, not just the helper."""

    def test_env_fusion_callback_moves_the_level(self):
        env = _fresh_env()
        env._on_a11s_fusion('IM04', [])
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL + 20)

    def test_applying_a_real_recipe_through_fuse_one_pays(self):
        """A recipe the fusion table accepts must move the level when it is actually applied."""
        ingredients = {'IM04': {'h02W': 1, 'h030': 1, 'h09Z': 1},
                       'TR29': {'h03E': 1, 'h0CM': 1, 'h01Q': 1, 'h01I': 1, 'h04S': 1}}
        env = _fresh_env()
        before = env.a11s_level
        paid = 0
        for ability, need in ingredients.items():
            env.army[:] = [ep.make_attacker(raw) for raw, n in need.items() for _ in range(n)]
            env.res['gold'] = 10 ** 6
            env.res['wood'] = 10 ** 6
            n = ep.fuse_one(env.army, env.res, ability, None, env._on_a11s_fusion)
            self.assertEqual(n, 1, '%s did not apply with its cited ingredients' % ability)
            paid += A11S_RECIPE_GROWTH[ability]
        self.assertEqual(env.a11s_level, before + paid)
        # 20 for IM04 and -10 for TR29 net to +10 on the owner's lp.
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL + 10)


class TheLevelLivesOnTheLineRow(unittest.TestCase):
    """Growth only reaches units created after it, so the level is per row, not per round."""

    def test_one_round_at_a_higher_level_deals_more_damage(self):
        """The wired level must reach damage: two episodes differing only in level diverge."""

        class _Meter(list):
            def __init__(self, data, meter):
                super().__init__(data)
                self.meter = meter

            def __setitem__(self, index, value):
                if index == 0 and self[0] > value:
                    self.meter[0] += self[0] - value
                super().__setitem__(index, value)

        def total(level):
            env = _fresh_env()
            meter = [0.0]
            env.line = [_Meter([1e6, 0.0, 300, 0.0], meter)]
            env.a11s_level = level
            rc = ep.RoundCombat(env)
            rc.spawns.clear()
            rc.advance_to(float('inf'))
            rc.finish()
            return meter[0]

        base = total(STARTING_A11S_LEVEL)
        grown = total(STARTING_A11S_LEVEL + 10)
        self.assertGreater(base, 0.0)
        self.assertAlmostEqual(grown / base, damage_scale(STARTING_A11S_LEVEL + 10) / damage_scale(STARTING_A11S_LEVEL),
                               places=9)

    def test_a_line_row_carries_its_stamp(self):
        env = _fresh_env()
        env.a11s_level = 31
        rc = ep.RoundCombat(env)
        self.assertTrue(len(rc.spawns) > 0, 'this difficulty must schedule a wave')
        # Advance past the whole spawn schedule so every scheduled unit has landed.
        rc.advance_to(SPAWN_TICK * (len(rc.spawns) + 2))
        stamped = [row for row in env.line if isinstance(row, ep.LineRow)]
        self.assertTrue(stamped, 'no LineRow was appended')
        self.assertEqual({row.a11s for row in stamped}, {31})

    def test_the_row_still_reprs_as_a_plain_five_element_list(self):
        row = ep.LineRow([100, 0.0, 300, 0.0, None], 31)
        self.assertEqual(repr(row), repr([100, 0.0, 300, 0.0, None]))
        self.assertEqual(list(row), [100, 0.0, 300, 0.0, None])


class TheEpisodeTrajectoryIsFlatWithoutFusions(unittest.TestCase):
    def test_the_level_does_not_drift_on_its_own(self):
        env = _fresh_env()
        for _ in range(4):
            if env.terminated:
                break
            env._advance()
        self.assertEqual(env.a11s_level, STARTING_A11S_LEVEL)


if __name__ == '__main__':
    unittest.main()
