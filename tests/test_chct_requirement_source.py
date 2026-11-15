"""CHCT (변화가능 횟수) is a real, player-satisfiable recipe requirement type.

Source (war3map-recovered.j):
  :57273  `set Kp[Aoo]=2`            - every active player starts holding two charges
  :8798   `function Cxo takes nothing returns nothing` - the tk[1] CHECK handler for $43484354
  :8803   `if Kp[nxo]>=jxo then`     - passes only when the player holds at least the recipe's fj count
  :62874  `function oNo takes nothing returns nothing` - the tk[2] CONSUME handler
  :62878  `set Kp[tNo]=Kp[tNo]-fxo`  - spends exactly one charge per application

ordr.fusion.usable() used to drop every CHCT recipe, which hid A0K6 (h023 + 10 lumber + 1 charge ->
h0CK). These tests pin the source lines, the filter decision, and the per-player charge balance.
"""
import unittest

from ordr import episode as ep
from ordr.fusion import charge_need, needs, parse_recipes, usable
from ordr.objects import UNPACK

SCRIPT = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
L = SCRIPT.split("\n")
CHCT = "43484354"


class SourceLines(unittest.TestCase):
    def test_initial_charge_is_two(self):
        self.assertEqual(L[57272], "set Kp[Aoo]=2")  # :57273 (1-based)

    def test_check_handler_rejects_below_the_requirement(self):
        self.assertIn("function Cxo takes nothing returns nothing", L[8797])  # :8798
        self.assertIn("if Kp[nxo]>=jxo then", L[8802])                        # :8803

    def test_consume_handler_spends_exactly_one_count(self):
        self.assertIn("function oNo takes nothing returns nothing", L[62873])  # :62874
        self.assertIn("set Kp[tNo]=Kp[tNo]-fxo", L[62877])                     # :62878

    def test_handlers_are_registered_for_chct(self):
        self.assertIn("set Sst=function Cxo", L[80541])
        self.assertIn("set Est=function oNo", L[80542])
        self.assertIn(f"SaveTriggerHandle(tk,1,${CHCT}", L[82982])
        self.assertIn(f"SaveTriggerHandle(tk,2,${CHCT}", L[82987])


class Filter(unittest.TestCase):
    def test_chct_recipes_are_usable(self):
        r = parse_recipes()
        came = [ab for ab, rc in r.items() if charge_need(rc)]
        self.assertEqual(sorted(came), ["A0K2", "A0K3", "A0K4", "A0K6"])
        for ab in came:
            self.assertTrue(usable(r[ab]), ab)

    def test_genuinely_unreachable_types_stay_dropped(self):
        # RDUN/SPEC/GREN recipes have no w3u carrier (RDUN keys are also absent from war3map.w3a and from every
        # pI assignment). PICK is no longer in this class: all six PICK carriers carry A800 and are themselves a
        # UNIT ingredient of the recipe, so Zxo :69224 can always pass and jNo kills an already-spent unit
        # (Step43 lane D, `fusion.PASS_CHECKS`).
        r = parse_recipes()
        for ab, rc in r.items():
            kinds = {t for t, _v, _n in rc["req"]}
            if kinds & {"RDUN", "SPEC", "GREN"}:
                self.assertFalse(usable(rc), ab)
            if "PICK" in kinds:
                self.assertTrue(usable(rc), ab)

    def test_a0k6_is_the_h0ck_recipe(self):
        rc = parse_recipes()["A0K6"]
        self.assertEqual(rc["results"], [("h0CK", 1)])
        self.assertEqual(needs(rc), ({"h023": 1}, 0, 10))
        self.assertEqual(charge_need(rc), 1)

    def test_a0k6_reaches_the_planner_table(self):
        self.assertTrue(any(row[0] == "A0K6" for row in ep.recipes()))
        self.assertTrue(ep.is_high("h0CK"))

    def test_a0k6_charges_one_and_other_recipes_charge_nothing(self):
        self.assertEqual(ep.charge_cost("A0K6"), 1)
        self.assertEqual(ep.charge_cost("A00D"), 0)
        self.assertEqual(ep.START_CHCT, 2)

    def test_target_selection_is_guarded_separately_from_availability(self):
        """The four CHCT recipes are usable, but the 전설+ target picker skips them by default.

        _miss counts UNIT ingredients only, so A0K6 ranks miss=1 from round 1 while its 10 lumber is
        never affordable; letting it win target selection measured clear 0.14 -> 0.02 on seeds
        1000-1099 (see the CHCT_TARGETS comment block in ordr/episode.py). The recipe stays in
        recipes(), so the craft itself is exposed.
        """
        self.assertFalse(ep.CHCT_TARGETS)
        self.assertTrue(any(row[0] == "A0K6" for row in ep.recipes()))
        army = [ep.make_attacker("h023")]
        # With the guard on, a board that can only reach A0K6 yields no 전설+ target at all.
        ep._LEVELS.clear()
        saved = ep.CHCT_TARGETS
        try:
            ep.CHCT_TARGETS = False
            self.assertNotEqual(ep.pick_target(army, {}), "A0K6")
            ep.CHCT_TARGETS = True
            self.assertIsNotNone(ep.pick_target(army, {}))
        finally:
            ep.CHCT_TARGETS = saved


class ChargeBalance(unittest.TestCase):
    def _recipe(self):
        return next(row for row in ep.recipes() if row[0] == "A0K6")

    def test_craft_consumes_exactly_one_charge(self):
        rc = self._recipe()
        army = [ep.make_attacker("h023")]
        res = {"gold": 0, "wood": 10, "chct": 2}
        self.assertEqual(ep.apply_steps(army, res, [rc]), 1)
        self.assertEqual((res["chct"], res["wood"]), (1, 0))
        self.assertEqual([a.raw for a in army], ["h0CK"])

    def test_craft_is_unavailable_at_zero_charges(self):
        rc = self._recipe()
        army = [ep.make_attacker("h023")]
        res = {"gold": 0, "wood": 10, "chct": 0}
        self.assertEqual(ep.apply_steps(army, res, [rc]), 0)
        self.assertEqual([a.raw for a in army], ["h023"])
        self.assertEqual((res["gold"], res["wood"], res["chct"]), (0, 10, 0))
        self.assertEqual(ep.fuse_one(army, res, "A0K6"), 0)

    def test_charges_are_per_recipe_not_per_step_list(self):
        """Two A0K6 steps with one charge: the first applies, the second does not."""
        rc = self._recipe()
        army = [ep.make_attacker("h023"), ep.make_attacker("h023")]
        res = {"gold": 0, "wood": 20, "chct": 1}
        self.assertEqual(ep.apply_steps(army, res, [rc, rc]), 1)
        self.assertEqual((res["chct"], res["wood"]), (0, 10))
        self.assertEqual(sorted(a.raw for a in army), ["h023", "h0CK"])

    def test_env_surfaces_the_balance_and_gates_legal_fuses(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        env = EpisodeEnv()
        env.reset(1000, profile='autonomous', control_mode='policy',
                  config=FidelityConfig(wisp_track='held'))
        self.assertEqual(env.res["chct"], ep.START_CHCT)
        self.assertEqual(env.observe()["chct_charges"], ep.START_CHCT)
        env.army.append(ep.make_attacker("h023"))
        env.res["wood"] = 10
        env._ensure_ids()
        self.assertIn("A0K6", env.mask()["available_fuses"])
        env.res["chct"] = 0
        self.assertNotIn("A0K6", env.mask()["available_fuses"])
        self.assertTrue(env.step("fuse:A0K6")[3].get("accepted") is False)


if __name__ == "__main__":
    unittest.main()
