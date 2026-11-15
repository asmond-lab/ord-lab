"""Wisp faucets: the four unit-sale handlers and the search chest, cited from war3map-recovered.j.

Every sell in the map is a cast on the unit being sold. The cast event is `gdt` (:53120):

    function gdt takes nothing returns boolean
        call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))   // :53121
        return false
    endfunction

registered on EVENT_PLAYER_UNIT_SPELL_EFFECT (:85466-:85467), and init binds one handler per ability
id (:83543-:83548). So the rarity of a sale IS the sell ability the unit carries in its own w3u `uabi`;
the script has no separate rarity table. Checked over all 1408 w3u entries: no unit matches two of the
five sell tags, which is why `ep.sell_tag` can return a single rarity.

    :83543 Kdt(12,$41303947,cWt)  cWt=G5o :13251  common    every 3rd sale yEt 1 (+35% lumber)  [modeled]
    :83544 Kdt(12,$41304238,PWt)  PWt=s9F :69309  uncommon  Mto<=50 -> yEt 1 ; Mto<=20 -> lumber
    :83545 Kdt(12,$41304241,LWt)  LWt=V5o :31016  special   yEt 1 ; Mto<=35 -> lumber
    :83546 Kdt(12,$41304239,mWt)  mWt=A9F :5312   rare      yEt 2 + lumber 1, no roll
    :83547 Kdt(12,$41303830,GWt)  GWt=g5o :52399  loot      Mto<=37 -> yEt 1 (nested Mto<=40 -> lumber)
    :83548 Kdt(12,$41304242,rWt)  rWt=w5o :74464  ship      XEt 1 + lumber 1                       [modeled]

The search chest is `xjF` (:22702), reached from `bqt` at `xjF(Lqt,Zqt,uqt)` (:22783) when `Rqt` is
true: `QjF` defaults to 1 (:22703) and becomes 2 under the ES flag (:22718-:22723) or the US flag
(:22725-:22726). `_search` already models that, so this file pins the existing behaviour instead of
adding a second grant.
"""
from __future__ import annotations

import random
import unittest

from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty
from ordr.trait_use import _map_text

L = _map_text().split('\n')


class Fixed(random.Random):
    """Range-aware test RNG: returns `value` for the handler roll, and a legal pick inside any other range.

    A constant return value is NOT safe here: ep.wisp_pick redraws `rng.randint(0,8)` until the two draws
    differ, so a fixture that always answers 37 (or any single value) loops forever on that branch.
    """

    def __init__(self, value, roll_range=(1, 100)):
        super().__init__(0)
        self.value = value
        self.roll_range = roll_range

    def randint(self, a, b):
        if (a, b) == self.roll_range:
            return self.value
        return a


def line(n):
    """1-based script line (the citations in this repo are 1-based)."""
    return L[n - 1]


class ScriptLines(unittest.TestCase):
    """Each faucet's registration, handler and grant line, quoted from the recovered script."""

    def test_rare_sale(self):
        self.assertIn('call Kdt(12,$41304239,mWt)', line(83546))
        self.assertIn('set mWt=function A9F', line(80704))
        self.assertIn('local unit N9F=GetTriggerUnit()', line(5314))
        self.assertIn('call ShowUnit(N9F,false)', line(5316))
        self.assertIn('call KillUnit(N9F)', line(5317))
        self.assertIn('call yEt(Player(x9F),2)', line(5319))
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER)+1)', line(5321))
        body = '\n'.join(L[5311:5323])
        self.assertNotIn('Mto(', body)  # deterministic: no roll between the kill and the 2 wisps

    def test_special_sale(self):
        self.assertIn('call Kdt(12,$41304241,LWt)', line(83545))
        self.assertIn('set LWt=function V5o', line(80703))
        self.assertIn('call yEt(Player(D5o),1)', line(31023))
        self.assertIn('if Mto(1,$64)<=35 then', line(31024))

    def test_uncommon_sale(self):
        self.assertIn('call Kdt(12,$41304238,PWt)', line(83544))
        self.assertIn('set PWt=function s9F', line(80702))
        self.assertIn('if Mto(1,$64)<=50 then', line(69315))
        self.assertIn('call yEt(Player(F9F),1)', line(69317))
        self.assertIn('if Mto(1,$64)<=20 then', line(69321))

    def test_loot_sale(self):
        self.assertIn('call Kdt(12,$41303830,GWt)', line(83547))
        self.assertIn('set GWt=function g5o', line(80705))
        self.assertIn('if Mto(1,$64)<=37 then', line(52405))
        self.assertIn('call yEt(Player(r5o),1)', line(52407))
        self.assertIn('if Mto(1,$64)<=40 then', line(52408))

    def test_the_chest_lines(self):
        self.assertIn('function xjF takes integer fOF,real tjF,real ojF', line(22702))
        self.assertIn('local integer QjF=1', line(22703))
        self.assertIn('set FjF=Mto(1,2)', line(22709))
        self.assertIn('if ES[fOF]then', line(22718))
        self.assertIn('if Mto(1,$64)<=35 then', line(22719))
        self.assertIn('if US[fOF]then', line(22725))
        self.assertIn('set QjF=2', line(22726))
        self.assertIn('call yEt(Player(fOF),QjF)', line(22736))
        self.assertIn('call xjF(Lqt,Zqt,uqt)', line(22783))

    def test_the_sell_trigger_is_a_spell_cast(self):
        self.assertIn('function gdt takes nothing returns boolean', line(53120))
        self.assertIn('LoadTriggerHandle(RF,12,GetSpellAbilityId())', line(53121))
        self.assertIn('EVENT_PLAYER_UNIT_SPELL_EFFECT', line(85466))


class GrantAmounts(unittest.TestCase):
    """The simulator constants equal the script's own numbers."""

    def test_amounts_and_chances(self):
        self.assertEqual(ep.SELL_WISPS, {'rare': 2, 'special': 1, 'uncommon': 1, 'loot': 1})
        self.assertEqual(ep.SELL_WISP_CHANCE, {'rare': 100, 'special': 100, 'uncommon': 50, 'loot': 37})
        self.assertEqual(ep.SELL_LUMBER_CHANCE, {'rare': 100, 'special': 35, 'uncommon': 20, 'loot': 40})

    def test_expected_value_is_amount_times_chance(self):
        self.assertEqual(ep.sell_value('rare'), 2.0)
        self.assertEqual(ep.sell_value('special'), 1.0)
        self.assertEqual(ep.sell_value('uncommon'), 0.5)
        self.assertEqual(ep.sell_value('loot'), 0.37)

    def test_every_sell_tag_appears_in_the_script(self):
        for ability, rarity in ep.SELL_TAGS.items():
            self.assertIn(f'call Kdt(12,${ability.encode("latin1").hex()},', _map_text(), ability)
            self.assertIn(rarity, ('common', 'uncommon', 'special', 'rare', 'loot', 'ship'))


class RarityClassification(unittest.TestCase):
    """The rarity of a sale is the sell ability in the unit's w3u uabi, not a second table."""

    def test_representative_units(self):
        self.assertEqual(ep.sell_tag('h001'), 'common')      # A09G
        self.assertEqual(ep.sell_tag('h00A'), 'uncommon')    # A0B8
        self.assertEqual(ep.sell_tag('h01L'), 'rare')        # A0B9
        self.assertEqual(ep.sell_tag('h010'), 'loot')        # A080
        self.assertEqual(ep.sell_tag('h060'), 'ship')        # A0BB
        self.assertEqual(ep.sell_tag('h01K'), 'special')     # A0BA

    def test_units_without_a_sell_button(self):
        # h01C/h015 are 'special' only for the RcF wildcard clone (:26741 checks the raw); they carry no
        # sell ability, so they are NOT sellable specials.
        self.assertIsNone(ep.sell_tag('h01C'))
        self.assertIsNone(ep.sell_tag('h015'))

    def test_no_unit_carries_two_sell_tags(self):
        for raw in ep._fields():
            tags = [t for t in ep.SELL_TAGS if t in ep.unit_abilities(raw)]
            self.assertLessEqual(len(tags), 1, raw)

    def test_the_four_implemented_rarities(self):
        self.assertEqual(set(ep.SELL_RARITIES), {'rare', 'special', 'uncommon', 'loot'})


class SaleConsumesExactlyOneUnit(unittest.TestCase):
    """A sale removes one unit, pays its wisps, and leaves every other unit alone."""

    def _env(self, raw):
        env = EpisodeEnv()
        env.reset(1000)
        keep = ep.make_attacker('h001')
        victim = ep.make_attacker(raw)
        env.army = [keep, victim]
        env._ensure_ids()
        return env, keep, victim

    def test_rare_sale_pays_two_wisps_and_one_lumber(self):
        env, keep, victim = self._env('h01L')
        witness = ep.make_attacker('h002')
        env.army.append(witness)
        env._ensure_ids()
        wood0 = env.res['wood']
        env.rng.seed(7)
        env._sell('rare', victim)
        self.assertNotIn(victim, env.army)
        self.assertIn(keep, env.army)                                # unrelated units survive
        self.assertIn(witness, env.army)
        self.assertEqual(len(env.army), 1 + 1 + 2)                   # keep + witness + two e0IX draws
        self.assertEqual(env.sold['rare'], 1)
        self.assertEqual(env.res['wood'] - wood0, 1)                 # :5321, no roll

    def test_special_sale_consumes_the_unit_even_when_the_wood_roll_fails(self):
        env, _keep, victim = self._env('h01K')
        wood0 = env.res['wood']
        env.rng = Fixed(100)  # > 35: no lumber
        env._sell('special', victim)
        self.assertNotIn(victim, env.army)
        self.assertEqual(env.res['wood'], wood0)

    def test_uncommon_sale_is_a_coin_flip_for_the_wisp(self):
        for roll, expect in ((50, True), (51, False)):
            env, keep, victim = self._env('h00A')
            env.rng = Fixed(roll)
            env._sell('uncommon', victim)
            self.assertNotIn(victim, env.army)
            self.assertEqual(env.sold['uncommon'], 1)
            drawn = len(env.army) - 1  # keep is the only unit left when the roll fails
            self.assertEqual(drawn, 1 if expect else 0, f'roll {roll}')

    def test_loot_sale_threshold_is_37(self):
        for roll, expect in ((37, True), (38, False)):
            env, keep, victim = self._env('h010')
            env.rng = Fixed(roll)
            before = len(env.army)
            env._sell('loot', victim)
            self.assertNotIn(victim, env.army)
            self.assertEqual(len(env.army), before - 1 + (1 if expect else 0), f'roll {roll}')

    def test_uncommon_rolls_lumber_even_when_the_wisp_roll_fails(self):
        """:69321 sits after the if/else, so both outcomes reach the lumber roll."""
        env, _keep, victim = self._env('h00A')
        rolls = []

        class Seq(random.Random):
            def randint(self, a, b):
                rolls.append((a, b))
                return 99 if len(rolls) == 1 else 20  # fail the wisp roll, pass the lumber roll

        env.rng = Seq(0)
        wood0 = env.res['wood']
        env._sell('uncommon', victim)
        self.assertEqual(len(rolls), 2, 'both Mto sites are drawn')
        self.assertEqual(env.res['wood'] - wood0, 1)

    def test_loot_does_not_roll_lumber_when_the_wisp_roll_fails(self):
        """:52408 is nested inside the <=37 branch, so a failed sale draws once only."""
        env, _keep, victim = self._env('h010')
        rolls = []

        class Seq(random.Random):
            def randint(self, a, b):
                rolls.append((a, b))
                return 99

        env.rng = Seq(0)
        env._sell('loot', victim)
        self.assertEqual(len(rolls), 1)


class MaskAndStep(unittest.TestCase):
    def test_autonomous_mask_exposes_one_key_per_sellable_unit(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        env.army = [ep.make_attacker('h001'), ep.make_attacker('h01L'), ep.make_attacker('h00A'),
                    ep.make_attacker('h01K'), ep.make_attacker('h010'), ep.make_attacker('h060'),
                    ep.make_attacker('h01C')]
        env._ensure_ids()
        mask = env.mask()
        raws = {a.raw: a.uid for a in env.army}
        self.assertEqual(mask[f'sell:rare:{raws["h01L"]}'], 'allowed')
        self.assertEqual(mask[f'sell:uncommon:{raws["h00A"]}'], 'allowed')
        self.assertEqual(mask[f'sell:special:{raws["h01K"]}'], 'allowed')
        self.assertEqual(mask[f'sell:loot:{raws["h010"]}'], 'allowed')
        # h060 is the ship (already a select-wisp sale), h01C and h001 have no sell:<rarity> key
        self.assertNotIn(f'sell:ship:{raws["h060"]}', mask)
        self.assertNotIn(f'sell:special:{raws["h01C"]}', mask)
        self.assertNotIn('sell:rare', mask)

    def test_step_executes_the_sale_and_records_it(self):
        env = EpisodeEnv()
        env.reset(1000)
        victim = ep.make_attacker('h01L')
        env.army.append(victim)
        env._ensure_ids()
        wood0 = env.res['wood']
        _o, _r, _t, info = env.step(f'sell:rare:{victim.uid}')
        self.assertTrue(info['accepted'])
        self.assertNotIn(victim, env.army)
        self.assertEqual(env.sold['rare'], 1)
        self.assertEqual(env.res['wood'] - wood0, 1)
        self.assertEqual(info['ledger'][0]['source'], 'sell:rare')

    def test_compat_mask_exposes_the_same_keys_but_the_heuristic_ignores_them(self):
        """The sell casts are map actions, so both profiles report them; only the teacher picks them.

        play_current_heuristic never issues a sell:, so the compat baseline is unchanged while the
        action stays visible to the audit.
        """
        env = EpisodeEnv()
        env.reset(1000)
        env.army = [ep.make_attacker('h01L')]
        env._ensure_ids()
        keys = [k for k in env.mask() if k.startswith('sell:')]
        self.assertEqual(keys, [f'sell:rare:{env.army[0].uid}'])
        import inspect
        from ordr.legacy_drivers import play_current_heuristic
        self.assertNotIn("sell:", inspect.getsource(play_current_heuristic))


if __name__ == '__main__':
    unittest.main()
