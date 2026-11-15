"""The 54 uncited module constants, checked against the map: which are rules, which are inert.

A scan of ordr/*.py found 217 module constants with literal bodies and 54 whose six preceding lines carry
no citation marker. Triaged:

  RNG (combat.py)   ROLL_MULTIPLIER 69069 = $10dcd, ROLL_MODULUS 2147483647 = $7fffffff,
                    ROLL_SEED_MAX 1000000 = $f4240. All three appear in the cited ROLL_STEP expression
                    `set OI=ModuloInteger($10dcd*OI+1,$7fffffff)` and in `set OI=GetRandomInt(1,$f4240)`.

  supply            SUPPLY_COST 100 and SUPPLY_BONUS 30. SUPPLY_GOLD is already a CitedRule over
                    `PLAYER_STATE_RESOURCE_GOLD)+30)`, and SUPPLY_SELL cites the Kdt(13,$68304158) path the
                    cost comes from.

  legacy STORY      episode.STORY is a pre-citation table used only when `_sp_mode != 'exclusive'`.
                    The source-faithful path calls _source_story_reward (story_rewards.STAGES) instead, so
                    STORY is inert for the autonomous/spatial runs. It also disagrees with the cited
                    table on n001 (legacy gold 0 vs cited 10000) - recorded here rather than edited,
                    because changing an unused table cannot affect a measurement and would only make the
                    two look interchangeable when they are not.

  learned/smoke     BC_EPOCHS, BC_LR, BC_SEED, N_PASSES, TRAIN_POLICY_SEED and friends are experiment
                    settings, not map rules.

  authoring         GENERATOR_VERSION, OBJECTIVE_NAME, SKIP_MASK_KEYS and similar are bookkeeping.

So no measurement-moving constant was found uncited. The one real discrepancy sits in a path the
source-faithful runs never take.
"""
from __future__ import annotations

import unittest


class RngConstantsAreCited(unittest.TestCase):
    def test_the_values_decode_to_the_script_literals(self):
        from ordr.combat import ROLL_MULTIPLIER, ROLL_MODULUS, ROLL_SEED_MAX
        self.assertEqual(ROLL_MULTIPLIER, 0x10DCD)
        self.assertEqual(ROLL_MODULUS, 0x7FFFFFFF)
        self.assertEqual(ROLL_SEED_MAX, 0xF4240)

    def test_both_lines_are_in_the_unpack(self):
        from ordr.objects import UNPACK
        text = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set OI=ModuloInteger($10dcd*OI+1,$7fffffff)', text)
        self.assertIn('set OI=GetRandomInt(1,$f4240)', text)


class SupplyConstantsHaveCitations(unittest.TestCase):
    def test_the_bonus_is_a_cited_rule(self):
        from ordr.economy import SUPPLY_BONUS, SUPPLY_GOLD
        self.assertEqual(SUPPLY_GOLD.snippet, 'PLAYER_STATE_RESOURCE_GOLD)+30)')
        self.assertEqual(SUPPLY_BONUS, 30)

    def test_the_cost_comes_from_the_sell_path(self):
        from ordr.economy import SUPPLY_SELL
        self.assertIn('Kdt(13,$68304158', SUPPLY_SELL.snippet)


if __name__ == '__main__':
    unittest.main()
