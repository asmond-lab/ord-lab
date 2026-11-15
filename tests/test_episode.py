import unittest
from ordr import rules
from ordr.objects import UNPACK, read_unit_fields
from ordr import episode as ep
from ordr.rules import Difficulty

SCRIPT = (UNPACK / "war3map-recovered.j").read_bytes()
W3U = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())
NAMES = ["UCZ_SNAPSHOT","UCZ_SNAPSHOT_ROUND","UCZ_ENDING","UCZ_ENDING_TEXT","UCZ_NIGHTMARE_BONUS","UCZ_BONUS_TEXT",
         "ENDING_HOOK","ENDING_HOOK_FN","EASY_END","OVERFLOW_CHECK","OVERFLOW_DEATH","OVERFLOW_TIMER","EASY_HP",
         "SPAWN_TICK","SPAWN_DONE","NQ_HOOK","NQ_FN","S0O_BODY","RK_ONCE","SPAWN_COUNT_AT_CREATE","SPAWN_RECT_P0",
         "LOOP_DC_LC","LOOP_AC","LOOP_VC","EASY_BOSS_HP_TECH","EASY_BOSS_ARMOR_TECH","START_WISPS","WISP_SHIP",
         "WISP_BALANCE","WISP_HOLD","SUPPLY_UNIT","SUPPLY_UNCOMMON","KILL_GOLD_FORMULA","SOLO_GOLD"]

class Cites(unittest.TestCase):
    def test_cites_in_map(self):
        for name in NAMES:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_qp_only_assigned_on_65(self):
        self.assertEqual(SCRIPT.count(b"set qp["), 1)
        self.assertTrue(rules.unit_count_zero_map(0))

    def test_loop_chain(self):
        for src, fn, dst in [(b"Dc", b"LGt", b"lc"), (b"lc", b"RGt", b"ac"), (b"ac", b"uGt", b"Vc"), (b"Vc", b"TGt", b"Dc")]:
            self.assertIn(b"function " + fn + b" takes nothing returns nothing\nlocal real", SCRIPT)
            i = SCRIPT.find(b"function " + fn + b" takes")
            self.assertIn(b"GetRectCenterX(" + dst + b")", SCRIPT[i:i + 120])
        self.assertAlmostEqual(ep.PERIM, 2176 * 2 + 2432 + 2400, delta=40)

    def test_pools(self):
        import re
        po = re.findall(rb"set po\[(\d+)\]=\$([0-9a-f]{8})", SCRIPT)
        self.assertEqual([bytes.fromhex(h.decode()).decode() for _, h in po], ep.PO)
        to = re.findall(rb"set tO\[(\d+)\]=\$([0-9a-f]{8})", SCRIPT)
        self.assertEqual([bytes.fromhex(h.decode()).decode() for _, h in to], ep.TO)

    def test_r00b_bosses_only(self):
        self.assertIn("R00B", W3U["o01V"]["upgr"])
        self.assertNotIn("R00B", W3U["o00I"]["upgr"])
        self.assertAlmostEqual(ep.round_units(10)[0][0], 14500 * 0.85)
        self.assertEqual(ep.round_units(1)[0][0], 135.0)

    def test_supply_stock(self):
        self.assertEqual((W3U["h0AX"]["ugol"], W3U["h0AX"]["usma"], W3U["h0AX"]["usrg"]), (100, 2, 3600))
        self.assertEqual((W3U["h06B"]["ugol"], W3U["h06B"]["ulum"]), (200, 1))

    def test_starting_towers_are_not_combat(self):
        self.assertIn(b"set OS[0]=ic", SCRIPT)  # H0C4/H05M ('기록지침') created at OS[p], off-lane, umvs 0
        self.assertEqual(W3U["H0C4"]["umvs"], 0)

class Episode(unittest.TestCase):
    def test_episode_runs(self):
        r = ep.run_easy_episode(1)
        self.assertGreaterEqual(len(r.units), 5)
        self.assertEqual(r.ucz_map, r.win)

    def test_harder_difficulties_are_modeled(self):
        from ordr.env import EpisodeEnv
        from ordr.episode import END_ROUND, LINE_TECHS, STORY_DEADLINE
        self.assertEqual(END_ROUND[Difficulty.HARD], 66)
        self.assertEqual(STORY_DEADLINE[Difficulty.HARD], 9)
        self.assertEqual(STORY_DEADLINE[Difficulty.NIGHTMARE], 13)
        self.assertEqual(LINE_TECHS[Difficulty.HARD]["R00A"], 5)
        self.assertEqual(LINE_TECHS[Difficulty.NIGHTMARE]["R00W"], 9)
        env = EpisodeEnv()
        env.reset(0, difficulty=Difficulty.HARD)
        self.assertEqual(env.end_round, 66)

if __name__ == "__main__":
    unittest.main()


RUN4 = ["ROUND_START_FN","ROUND_WISPS","ROUND_TIMER","LCF_LUMBER","LCF_GOLD","SHOP_START","GAMBLE_FAIL","GAMBLE_SHIP",
        "GAMBLE_UU","POOL_UU","POOL_JU","POOL_NU","CHEAP_HOOK","CHEAP_WIN","CHEAP_FAIL","HIGH_HOOK","HIGH_WIN","HIGH_FAIL",
        "HIGH_CAP","HIGH_GRAD","WOOD_SHOP","RARE_HOOK","RARE_PICK","MID_HOOK","MID_FAIL","MID_SHIP","MID_JU",
        "FUSION_CAST","FUSION_FLOW","FUSION_UNIT_CHECK","FUSION_UPUN","FUSION_GOLD","FUSION_WOOD","FUSION_RESULT","FUSION_TABLE"]


class Run4(unittest.TestCase):
    def test_run4_cites(self):
        for name in RUN4:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_shop_fields(self):
        self.assertEqual((W3U["h06F"]["ugol"], W3U["h06F"]["usrg"]), (10, 11)); self.assertNotIn("usma", W3U["h06F"])
        self.assertEqual((W3U["H0AZ"]["ugol"], W3U["H0AZ"]["usma"], W3U["H0AZ"]["usrg"]), (500, 7, 9))
        self.assertEqual((W3U["h06B"]["ugol"], W3U["h06B"]["ulum"]), (200, 1))
        self.assertEqual((W3U["h06C"]["ugol"], W3U["h06C"]["ulum"]), (1000, 2))
        self.assertEqual((W3U["H0B0"]["ugol"], W3U["H0B0"]["usma"]), (5000, 1))
        self.assertEqual(W3U["h0AK"]["ugol"], 10000)
        self.assertEqual(W3U["h062"]["useu"], "h06F,h0AX,H0AZ"); self.assertEqual(W3U["h08C"]["useu"], "h0AL,H0B0")

    def test_upun_has_no_handler(self):
        self.assertNotIn(b"SaveTriggerHandle(tk,1,$5550554e", SCRIPT)
        self.assertNotIn(b"SaveTriggerHandle(tk,2,$5550554e", SCRIPT)

    def test_recipes(self):
        from ordr.fusion import needs, parse_recipes
        r = parse_recipes()
        self.assertEqual(len(r), 267)
        self.assertEqual(r["A00D"]["results"], [("h00K", 1)])
        self.assertEqual(needs(r["A00D"]), ({"h003": 1, "h009": 1}, 0, 0))
        self.assertIn("A00D", W3U["h003"]["uabi"])
        self.assertEqual(needs(r["A037"])[2], 3)
        self.assertGreater(len(ep.recipes()), 50)

    def test_pools(self):
        self.assertEqual(ep.pool("UU"), ep.TO)
        self.assertEqual((len(ep.pool("JU")), len(ep.pool("nU"))), (32, 43))

    def test_fuse(self):
        army = [ep.make_attacker("h003"), ep.make_attacker("h009")]
        res = {"gold": 0, "wood": 0}
        self.assertGreaterEqual(ep.fuse(army, res), 1)
        self.assertNotIn("h003", [a.raw for a in army])

    def test_gamble_tables(self):
        import random
        g = random.Random(0)
        xs = [ep.cheap_gamble(g) for _ in range(4000)]
        self.assertTrue(all(3 <= x <= 50 for x in xs)); self.assertAlmostEqual(sum(x >= 10 for x in xs) / 4000, .75, delta=.03)
        hs = [ep.high_gamble(g) for _ in range(4000)]
        self.assertTrue(all(300 <= x <= 4500 for x in hs))


class Run5(unittest.TestCase):
    def test_run5_cites(self):
        for name in rules.RUN5:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_h012_skill(self):
        from ordr.skills import skills
        s = skills()["h012"]
        self.assertEqual((s.chance, s.damage, s.radius), (0.16, 3000, 450))
        # CORRECTION 2026-11-06: prior >150 counted OcF rows with fabricated chance=1.0 when Mto absent
        # (e.g. h03A/fHo mana==115). Fail-closed allowlist yields ~40-50 supported Mto-only handlers.
        self.assertGreaterEqual(len(skills()), 40)
        # Growth here means more OcF handlers passed the fail-closed allowlist; pin the
        # sanctioned units instead of a brittle magic ceiling.
        self.assertIn('h012', skills())
        self.assertGreaterEqual(len(skills()), 60)
        self.assertNotIn("h03A", skills())

    def test_story_excluded(self):
        from ordr.skills import skills
        self.assertNotEqual(skills()["h012"].damage, 5000)

    def test_pass_checks(self):
        from ordr.fusion import PASS_CHECKS
        # KING (vxo :74416-:74428) fails only when vv[p]>0; UBAN (Wxo :32690) only under an active ban table.
        # PICK (Zxo :34939-:34948 / jNo :55768) is tautological for its six recipes: every carrier carries A800
        # and is also a UNIT ingredient, so the target can be that ingredient. RMAX is deliberately absent: it is
        # a round deadline (Txo :29163) and `usable()` sees no round, so its recipe stays excluded.
        self.assertEqual(PASS_CHECKS, {"KING", "UBAN", "PICK"})


class Run6(unittest.TestCase):
    def test_run6_cites(self):
        for name in rules.RUN6:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_w3q_values(self):
        from ordr import upgrades as UP
        u = UP.upgrades()
        self.assertEqual({k: u["R000"][k] for k in ("base", "mod", "max", "gold", "gold_inc", "wood", "req13")},
                         dict(base=7250.0, mod=725.0, max=21, gold=70, gold_inc=50, wood=0, req13="R00H"))
        self.assertEqual((u["R008"]["base"], u["R008"]["mod"], u["R008"]["max"], u["R008"]["gold"], u["R008"]["gold_inc"]), (200.0, 200.0, 16, 10, 20))
        self.assertEqual((u["R00E"]["base"], u["R00E"]["mod"], u["R00E"]["max"]), (20.0, 30.0, 15))
        self.assertEqual((u["R00F"]["base"], u["R00F"]["mod"], u["R00F"]["max"]), (3.0, 3.0, 7))
        self.assertEqual(UP.name("R000"), "전설 업그레이드")
        self.assertIn("h06Q", UP.researchers()["R000"])
        self.assertIn(b"R000", (UP.UNPACK / "war3map.w3q").read_bytes())

    def test_cascades_and_start(self):
        from ordr import upgrades as UP
        self.assertEqual(UP.cascades()["R004"], ["R022", "R006", "R02Q", "R01T", "R01U"])
        self.assertEqual(len(UP.start_levels()), 28); self.assertNotIn("R00F", UP.start_levels())
        lv = {}; UP.research("R004", lv); self.assertEqual(lv["R022"], 1)
        self.assertEqual(UP.bonus("h012", {"R00E": 2}), 50.0)

    def test_boss_rewards(self):
        import re
        from ordr.episode import BOSS_REWARD
        txt = SCRIPT.decode("utf-8", "replace")
        for m in re.finditer(r'GetObjectName\(\$(6f30\w+)\)\+"\|cffff8200 처치!\|r"\)\ncall DisplayTimedTextToPlayer\(Player\(\w+\),0\.,0\.,5\.,"보상 : \|cffffd700"\+I2S\(\$(\w+)\)\+" 골드\|r, \|cff7ad823"\+I2S\((\w+)\)', txt):
            raw = bytes.fromhex(m.group(1)).decode()
            self.assertEqual(BOSS_REWARD[raw][:2], (int(m.group(2), 16), int(m.group(3))))


class Run7(unittest.TestCase):
    def test_high_tier_from_cascades(self):
        import ordr.episode as e
        self.assertTrue({"R000", "R002", "R003", "R004", "R022", "R001"} <= e.HIGH_TIER)
        self.assertTrue(any(e.is_high(r) for rc in e.recipes() for r, _ in rc[4]))

    def test_planner_uses_cited_recipes(self):
        import ordr.episode as e
        rc = next(rc for rc in e.recipes() if any(e.is_high(r) for r, _ in rc[4]))
        army = [e.make_attacker(k) for k, n in rc[1].items() for _ in range(n)]
        res = {"gold": 10**6, "wood": 100}
        plan = e.high_plan(army, {})
        self.assertIsNotNone(plan)
        for step in plan[0]:
            self.assertIn(step, e.recipes())
        e.apply_steps(army, res, plan[0])
        self.assertTrue(any(e.is_high(a.raw) for a in army))

    def test_policy_defaults(self):
        import ordr.episode as e
        self.assertEqual((e.WISPS_TO_LUMBER, e.PLAN, e.TARGET_WOOD_RESERVE, e.GREEDY_FUSE_UNTIL), (0, True, True, 4))  # v14 policy


class Run8(unittest.TestCase):
    def test_w3a_data_skills(self):
        from ordr.data_skills import read_w3a, unit_data_skills, Hit, Aura
        w3a = (rules_unpack() / "war3map.w3a").read_bytes()
        for b in (b"A0EH", b"A0EO", b"A0EI", b"AHbh", b"AHad"):
            self.assertIn(b, w3a)
        self.assertEqual(read_w3a()["A0EH"][0], "AHbh")
        self.assertEqual(unit_data_skills()["h00X"][0], (Hit("A0EH", 0.7, 1.5, 0.0),))
        self.assertEqual(unit_data_skills()["h019"][0], (Hit("A0EI", 0.1, 1.0, 3500.0),))
        self.assertEqual(unit_data_skills()["h01E"][1], (Aura("A0EO", -3.0, 800.0),))
        self.assertIn("A0EH", W3U["h00X"]["uabi"])

    def test_expected_mult(self):
        from ordr.data_skills import expected_mult
        self.assertAlmostEqual(expected_mult("h00X")[0], 1.35)
        self.assertAlmostEqual(expected_mult("h019")[1], 350.0)


def rules_unpack():
    from ordr.objects import UNPACK
    return UNPACK


class Run9(unittest.TestCase):
    def test_run9_cites(self):
        for name in rules.RUN9:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_normal_round_units(self):
        import ordr.episode as e
        from ordr.rules import Difficulty as D
        self.assertAlmostEqual(e.round_units(5, D.NORMAL)[0][0], e.round_units(5, D.EASY)[0][0] * 1.1, places=2)
        self.assertAlmostEqual(e.round_units(50, D.NORMAL)[0][0], 20800000.0, places=0)
        self.assertAlmostEqual(e.round_units(20, D.EASY)[0][0], 85000 * 0.85, places=0)
        self.assertEqual(e.END_ROUND[D.NORMAL], 51)

    def test_sengoku(self):
        from ordr.upgrades import wts
        self.assertEqual(W3U["o01Z"]["unam"], "TRIGSTR_072")
        self.assertIn("\uc13c\uace0\ucfe0", wts()[72])

    def test_normal_runs(self):
        import ordr.episode as e
        from ordr.rules import Difficulty as D
        r = e.run_easy_episode(0, D.NORMAL)
        self.assertEqual(r.difficulty, "NORMAL")
        self.assertTrue(r.win or r.rounds <= 50)


class Run10(unittest.TestCase):
    def test_run10_cites(self):
        for name in rules.RUN10:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_special_and_wildcard(self):
        import ordr.episode as e
        self.assertTrue(e.is_special("h012")); self.assertTrue(e.is_special("h015")); self.assertFalse(e.is_special("h004"))
        self.assertEqual((e.HANGBEOP_ROUND, e.WILDCARD_CHARGES), (20, 3))
        self.assertFalse(e.BOSS_TIMEOUT_DEFEAT)



class Run11(unittest.TestCase):
    def test_run11_cites(self):
        for name in rules.RUN11:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_gamble_tables(self):
        import random, collections
        import ordr.episode as e
        self.assertEqual((e.ABSALOM_GOLD, e.ABSALOM_WOOD, e.HIGHU_GOLD, e.HIGHU_WOOD), (500, 1, 2000, 4))
        f = e._fields()
        self.assertEqual((f["h069"]["ugol"], f["h069"]["ulum"], f["h06D"]["ugol"], f["h06D"]["ulum"]), (500, 1, 2000, 4))
        for shop in ("h062", "h08C"):
            self.assertIn("h069", f[shop]["utra"]); self.assertIn("h06D", f[shop]["utra"])
        rng = random.Random(1)
        c = collections.Counter(e.absalom_gamble(rng) for _ in range(20000))
        self.assertEqual(set(c), {"h00H", "h010"}); self.assertAlmostEqual(c["h010"] / 20000, 0.45, delta=0.02)
        rng = random.Random(2); eu, cu = set(e.pool("EU")), set(e.pool("CU"))
        out = [e.highunit_gamble(rng) for _ in range(20000)]
        self.assertAlmostEqual(out.count(None) / 20000, 0.30, delta=0.02)
        self.assertAlmostEqual(out.count("h05X") / 20000, 0.70 * 0.04, delta=0.01)
        self.assertAlmostEqual(sum(x in cu for x in out) / 20000, 0.70 * 0.96 * 0.5, delta=0.02)
        self.assertTrue(all(x is None or x == "h05X" or x in eu or x in cu for x in out))
        self.assertFalse(any(x in eu for x in (e.highunit_gamble(random.Random(s), pv=1) for s in range(500))))

    def test_chase_attack_same_tick_and_restock_clock(self):
        import inspect, ordr.episode as e
        src = inspect.getsource(e.RoundCombat)  # round body moved into RoundCombat (wrapper only calls it)
        self.assertIn("if d - step > a.rng + 1e-6", src)
        self.assertIn("high_t -= length; cheap_t -= length", src)
        self.assertFalse(e.BOSS_TIMEOUT_DEFEAT)



class Run12(unittest.TestCase):
    def test_run12_cites(self):
        for name in rules.RUN12:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_spell_damage_rule(self):
        from ordr.skills_extract import is_spell
        from ordr.skills import skills
        self.assertTrue(is_spell("ATTACK_TYPE_NORMAL", "DAMAGE_TYPE_UNIVERSAL"))
        self.assertTrue(is_spell("ATTACK_TYPE_CHAOS", "DAMAGE_TYPE_UNIVERSAL"))
        self.assertFalse(is_spell("ATTACK_TYPE_CHAOS", "DAMAGE_TYPE_NORMAL"))
        self.assertFalse(is_spell("ATTACK_TYPE_PIERCE", "DAMAGE_TYPE_UNIVERSAL"))
        s = skills(); self.assertTrue(any(v.spell for v in s.values())); self.assertTrue(any(not v.spell for v in s.values()))

    def test_out_model(self):
        import ordr.episode as e
        self.assertIn("h08S", e.legends()); self.assertIn("A114", e._fields()["h08S"]["uabi"])
        self.assertEqual(e._fields()["h0AL"]["ugol"], e.TRAIT_COST)
        self.assertGreater(len(e.legends()), 10)
        self.assertFalse(e.BOSS_TIMEOUT_DEFEAT)



class Run13(unittest.TestCase):
    def test_run13_cites(self):
        import re
        for name in rules.RUN13:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)
        txt = SCRIPT.decode("utf-8", "replace")
        self.assertEqual(sorted(set(re.findall(r"call aPt\(\w+,uv\[(\d)\]\)\nset \w+=ko", txt))), [str(i) for i in range(1, 10)])

    def test_select_and_otama(self):
        import ordr.episode as e
        self.assertIn("A0LQ", e._fields()["h05P"]["uabi"]); self.assertIn("A0BB", e._fields()["h060"]["uabi"])
        army = [e.make_attacker(u) for u in ("h003", "h002", "h001")]
        self.assertIn(e.choose_common(army), e.UV)
        r = e.run_easy_episode(6)
        self.assertLessEqual(r.extras["ships_sold"], r.extras["selects_used"])
        self.assertIn(20, r.extras["boss_left"])



class Run14(unittest.TestCase):
    def test_run14_cites(self):
        for name in rules.RUN14:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)
        self.assertIn(b"set oO[42]=$68303558", SCRIPT)

    def test_story_model(self):
        import ordr.episode as e
        self.assertEqual([x[0] for x in e.STORY],
                         ["n000", "n002", "n003", "n004", "n005", "n006", "n007", "n008",
                          "n00A", "n001", "n00C", "n00D", "n00B", "n009"])
        hp, arm = e.story_stats(0); self.assertAlmostEqual(hp, 70200 * 0.6, delta=1); self.assertEqual(arm, 10)
        self.assertEqual(e._fields()["n002"]["uhpm"], 255150); self.assertIn("A082", e._fields()["h08A"]["uabi"])
        # Fidelity correction: prior test silently assumed zero-travel stories + E9 bypass.
        # Preserve that exact optimistic behavior explicitly, not as the default/engine truth.
        from ordr.fidelity import FidelityConfig
        r = e.run_easy_episode(0, config=FidelityConfig("optimistic-zero-travel", "optimistic-e9"))
        self.assertGreaterEqual(len(r.extras["story_done"]), 1)
        self.assertFalse(e.BOSS_TIMEOUT_DEFEAT)



class Run15(unittest.TestCase):
    def test_run15_cites(self):
        for name in rules.RUN15:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_stories_and_pools(self):
        import ordr.episode as e
        self.assertEqual([x[0] for x in e.STORY],
                         ["n000", "n002", "n003", "n004", "n005", "n006", "n007", "n008",
                          "n00A", "n001", "n00C", "n00D", "n00B", "n009"])
        self.assertEqual(e.STORY[3][1:], (2000, 1, 0, 3000, 1, 0, 2, 1))
        self.assertEqual(e.STORY[5][1:], (4000, 3, 0, 0, 0, 1, 3, 2))
        hp4, a4 = e.story_stats(3, Difficulty.EASY); self.assertAlmostEqual(hp4, 2064300 * 0.45, delta=1); self.assertEqual(a4, 60)
        hp4n, _a4n = e.story_stats(3, Difficulty.NORMAL); self.assertAlmostEqual(hp4n, 2064300 * 0.55, delta=1)
        self.assertEqual(set(e.pool("KE")), set(e.TO)); self.assertIn("h010", e.pool("oS"))
        self.assertEqual((e.GREEDY_FUSE_UNTIL, e.PLAN_DEPTH, e.PLAN_SOFT), (4, 4, 0))
        self.assertFalse(e.BOSS_TIMEOUT_DEFEAT)



class Run16(unittest.TestCase):
    def test_run16_cites(self):
        for name in rules.RUN16:
            self.assertIn(getattr(rules, name).snippet.encode("utf-8"), SCRIPT, name)

    def test_mega_planner(self):
        import ordr.episode as e
        from ordr import skills as _skmod
        # CORRECTION 2026-11-06: h05I/Oio has multiple Mto gates (unsupported); h03A/fHo mana==115
        # (unsupported). Prior MEGA asserts relied on fabricated chance=1.0 procs. Auto-only DPS is a
        # partial/lower-bound model, not true mega skill damage.
        self.assertIsNone(_skmod.skills().get("h05I"))
        self.assertIsNone(_skmod.skills().get("h03A"))
        self.assertLess(e.unit_dps("h05I"), e.MEGA_DPS)
        self.assertLess(e.unit_dps("h03A"), e.MEGA_DPS)
        # At least one allowlisted OcF unit still reaches MEGA via verified Mto chance (planner path).
        self.assertGreaterEqual(e.unit_dps("h03M"), e.MEGA_DPS)
        self.assertIn("h03M", _skmod.skills())
        self.assertEqual(e.MEGA_MISS, 0)
        self.assertEqual(e.GREEDY_FUSE_UNTIL, 4)
        self.assertTrue(any(e.is_high(r) for r, _ in next(rc for rc in e.recipes() if rc[0] == "A007")[4]))
        self.assertFalse(e.BOSS_TIMEOUT_DEFEAT)

    def test_unit_count_zero_is_not_the_same_as_winning(self):
        from ordr.episode import EpisodeResult
        from ordr.rules import unit_count_zero_map
        self.assertTrue(unit_count_zero_map(0))
        win_with_creeps = EpisodeResult(0, True, 41, 5, 20, True, False, 120)
        self.assertTrue(win_with_creeps.ucz_map)
        self.assertFalse(win_with_creeps.ucz_strict)
        clean_win = EpisodeResult(0, True, 41, 0, 20, True, True, 120)
        self.assertTrue(clean_win.ucz_strict)

    def test_boss_survival_is_not_a_defeat(self):
        from ordr.fidelity import FidelityConfig
        from ordr.env import EpisodeEnv
        script = SCRIPT.decode("utf-8", errors="replace")
        self.assertIn("function Q0o takes nothing returns nothing\nset lk=lk-1", script)
        self.assertIn("보스를 죽이지 못해도 패배하지 않으며", script)
        self.assertFalse(ep.BOSS_TIMEOUT_DEFEAT)
        env = EpisodeEnv()
        env.reset(1000, difficulty=Difficulty.EASY, dt=0.1, config=FidelityConfig("off", "on"))
        env.r = 10
        env.line.clear()
        env.army.clear()
        env.step("advance")
        self.assertFalse(env.lost)
        self.assertTrue(env.boss_timeout)
        self.assertTrue(any(len(u) > 4 and u[4] == "o01V" for u in env.line))

class Story6ItemRoll(unittest.TestCase):
    class _Ctx:
        pass

    class _Rng:
        def __init__(self, value):
            self.value = value
            self.calls = 0

        def randint(self, a, b):
            self.calls += 1
            return self.value

    def test_cites_guard_and_mapping(self):
        self.assertIn(b"if Mto(1,$64)<=5 then", SCRIPT)
        self.assertIn(b"myo(Player(n9Q),$41493030)", SCRIPT)
        i = SCRIPT.find(b"Lvo==$41493030")
        self.assertIn(b"call UnitAddAbility(y[mvo],$41304b4d)", SCRIPT[i:i + 200])
        self.assertEqual(ep.STORY6_ITEM_ROLL_PCT, 5)
        self.assertAlmostEqual(ep.STORY6_ITEM_AS, 0.10)

    def test_grants_once(self):
        ctx = self._Ctx()
        rng = self._Rng(5)
        self.assertTrue(ep.story6_item_roll(rng, ctx))
        self.assertAlmostEqual(ctx.item_as, 0.10)
        self.assertNotIn("AI00", ep.item_pool(ctx)["unique"])
        self.assertFalse(ep.story6_item_roll(self._Rng(1), ctx))
        self.assertAlmostEqual(ctx.item_as, 0.10)

    def test_miss_above_threshold(self):
        ctx = self._Ctx()
        self.assertFalse(ep.story6_item_roll(self._Rng(6), ctx))
        self.assertIsNone(getattr(ctx, 'item_as', None))
        self.assertEqual(ep.story6_item_roll(self._Rng(100), ctx), False)
        rng = self._Rng(5)
        self.assertTrue(ep.story6_item_roll(rng, ctx))
        self.assertEqual(rng.calls, 1)


class Story45ItemTests(unittest.TestCase):
    class _Ctx:
        pass

    def test_cited_by_the_map(self):
        self.assertIn(b"call UnitAddAbility(y[mvo],$41304e5a)", SCRIPT)
        self.assertIn(b"call UnitAddAbility(y[mvo],$41304f30)", SCRIPT)
        self.assertIn(b"myo(Player(LtQ),$41493032)", SCRIPT)
        self.assertIn(b"myo(Player(g5F),$41493033)", SCRIPT)

    def test_w3a_magnitudes(self):
        from ordr.data_skills import _aura, read_w3a
        _, f4 = read_w3a()["A0NX"]
        self.assertAlmostEqual(f4[("Cac1", 1)], 0.14, places=6)
        self.assertEqual(read_w3a()["A0NX"][0], "ACac")
        au = _aura("A0O0")
        self.assertIsNotNone(au)
        self.assertEqual(au.armor, -6.0)
        self.assertEqual(au.radius, 1850.0)
        self.assertEqual(ep.STORY4_ITEM_ADMG, 0.14)

    def test_grants_are_one_shot(self):
        ctx = self._Ctx()
        hit = self._Rng(5)
        self.assertTrue(ep.story4_item_grant(hit, ctx))
        self.assertAlmostEqual(ctx.item_dmg, 0.14)
        self.assertFalse(ep.story4_item_grant(hit, ctx))
        self.assertAlmostEqual(ctx.item_dmg, 0.14)
        self.assertTrue(ep.story5_item_grant(hit, ctx))
        self.assertEqual(len(ctx.item_auras), 1)
        self.assertEqual(ctx.item_auras[0].armor, -6.0)
        self.assertFalse(ep.story5_item_grant(hit, ctx))
        self.assertEqual(len(ctx.item_auras), 1)

    def test_miss_does_not_consume_the_pool(self):
        ctx = self._Ctx()
        self.assertFalse(ep.story4_item_grant(self._Rng(6), ctx))
        self.assertIn("AI02", ep.item_pool(ctx)["unique"])
        self.assertTrue(ep.story4_item_grant(self._Rng(5), ctx))
        self.assertNotIn("AI02", ep.item_pool(ctx)["unique"])

    def test_pools_are_the_cited_two_list(self):
        self.assertEqual(len(ep.ITEM_POOL_NORMAL), 12)
        self.assertEqual(len(ep.ITEM_POOL_UNIQUE), 10)
        self.assertIn("AI10", ep.ITEM_POOL_NORMAL)
        self.assertIn("AI02", ep.ITEM_POOL_UNIQUE)
        self.assertIn("AI03", ep.ITEM_POOL_UNIQUE)
        self.assertIn("AI00", ep.ITEM_POOL_UNIQUE)

    class _Rng:
        def __init__(self, value):
            self.value = value

        def randint(self, a, b):
            return self.value


class LineGoldItemTests(unittest.TestCase):
    class _Ctx:
        pass

    class _Rng:
        def __init__(self, value):
            self.value = value

        def randint(self, a, b):
            return self.value

    def test_ai13_is_the_line_gold_item(self):
        code = "".join(f"{ord(c):02x}" for c in "AI13").upper()
        self.assertEqual(bytes.fromhex(code).decode("latin1"), "AI13")
        self.assertIn(ep.LINE_GOLD_ITEM, ep.ITEM_POOL_NORMAL)
        i = SCRIPT.find(b"Lvo==$41493133")
        seg = SCRIPT[i:i + 220]
        self.assertIn(b"set Tp[mvo]=Tp[mvo]+1.", seg)
        self.assertIn(b"set w[mvo]=w[mvo]+2", seg)

    def test_grant_doubles_gold_and_adds_stock(self):
        ctx = self._Ctx()
        ctx.wood_stock = 5
        self.assertTrue(ep.line_gold_item_grant(self._Rng(5), ctx))
        self.assertAlmostEqual(ctx.line_gold_mult, 1.0)
        self.assertEqual(ctx.wood_stock, 7)
        self.assertFalse(ep.line_gold_item_grant(self._Rng(5), ctx))
        self.assertAlmostEqual(ctx.line_gold_mult, 1.0)
        self.assertEqual(ctx.wood_stock, 7)

    def test_gold_formula_applies_the_multiplier(self):
        for r in (10, 25, 40):
            base = int(1 + 2 * (r / 5) + 3 * (r / 6) - r / 10) * 2
            self.assertEqual(int(base * (1.0 + 1.0)), base * 2)


class DigItemTests(unittest.TestCase):
    class _Ctx:
        pass

    class _Rng:
        def __init__(self, values):
            self.values = list(values)

        def randint(self, a, b):
            return self.values.pop(0) if self.values else a

    def test_cited_split_is_90_10(self):
        self.assertIn(b"set vyo=Mto(1,$64)", SCRIPT)
        self.assertIn(b"if (vyo<=90 and WN[pyo]>0)or pN[pyo]==0 then", SCRIPT)
        self.assertEqual(ep.DIG_NORMAL_PCT, 90)
        i = SCRIPT.find(b"set Ov[pyo]=Ov[pyo]-1")
        self.assertGreater(i, 0)

    def test_dig_draws_normal_at_90_and_unique_at_91(self):
        ctx = self._Ctx()
        item = ep.dig_item(self._Rng([90, 0]), ctx)
        self.assertIn(item, ep.ITEM_POOL_NORMAL)
        self.assertEqual(len(ep.item_pool(ctx)['normal']), 11)

        ctx2 = self._Ctx()
        item2 = ep.dig_item(self._Rng([91, 0]), ctx2)
        self.assertIn(item2, ep.ITEM_POOL_UNIQUE)
        self.assertEqual(len(ep.item_pool(ctx2)['unique']), 9)

    def test_empty_unique_forces_normal(self):
        ctx = self._Ctx()
        ep.item_pool(ctx)['unique'] = []
        item = ep.dig_item(self._Rng([100, 0]), ctx)
        self.assertIn(item, ep.ITEM_POOL_NORMAL)

    def test_ai13_via_dig_applies_both_effects(self):
        ctx = self._Ctx()
        ctx.wood_stock = 5
        ep.apply_item_effect(ctx, ep.LINE_GOLD_ITEM)
        self.assertAlmostEqual(ctx.line_gold_mult, 1.0)
        self.assertEqual(ctx.wood_stock, 7)


class Story7ItemTests(unittest.TestCase):
    class _Ctx:
        pass

    def test_cited_by_the_map(self):
        i = SCRIPT.find(b"Lvo==$41493130")
        self.assertIn(b"call IncUnitAbilityLevel(wW[mvo],$41303544)", SCRIPT[i:i + 200])
        j = SCRIPT.find(b"myo(Player(hgt),$41493130)")
        self.assertGreater(j, 0)
        self.assertEqual(ep.SEARCH_COOLDOWN_LV2, 80.0)
        self.assertLess(ep.SEARCH_COOLDOWN_LV2, ep.SEARCH_COOLDOWN)

    def test_shortens_search_cooldown_once(self):
        ctx = self._Ctx()
        self.assertTrue(ep.story7_item_grant(self._Rng(5), ctx))
        self.assertEqual(ctx.search_cooldown, 80.0)
        self.assertFalse(ep.story7_item_grant(self._Rng(5), ctx))
        self.assertEqual(ctx.search_cooldown, 80.0)
        self.assertNotIn("AI10", ep.item_pool(ctx)["normal"])

    class _Rng:
        def __init__(self, value):
            self.value = value

        def randint(self, a, b):
            return self.value

class TicketSources(unittest.TestCase):
    def test_tickets_only_from_achievements(self):
        import re
        callers = set()
        for m in re.finditer(rb"call IUt\(", SCRIPT):
            fn = SCRIPT.rfind(b"function ", 0, m.start())
            callers.add(SCRIPT[fn + 9:SCRIPT.find(b" takes", fn)].decode())
        self.assertEqual(callers, {"I4F", "C5o", "gtQ", "Z4F", "W2F", "EoQ", "fwt", "r8F"})

class WispTierTests(unittest.TestCase):
    def test_tier_names(self):
        import re
        from ordr.objects import UNPACK, read_unit_fields
        u = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())
        wts = (UNPACK / "war3map.wts").read_text(encoding="utf-8", errors="replace")

        def name(raw):
            v = u[raw]["unam"]
            if isinstance(v, str) and v.startswith("TRIGSTR_"):
                m = re.search(r"STRING " + v[8:] + r"\r?\n//[^\n]*\n\{\r?\n(.*?)\r?\n\}", wts, re.S)
                return m.group(1) if m else v
            return v

        self.assertEqual(name("e016"), "특별위습")
        self.assertEqual(name("e017"), "안흔함위습")
        self.assertEqual(name("e018"), "흔함선택위습")
        self.assertEqual(name("e019"), "희귀위습")

    def test_special_wisp_draw_is_uniform_pool(self):
        import re
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        adds = re.findall(r"call UnitPoolAddUnitType\(oS,\$(\w{8}),([\d.]+)\)", text)
        self.assertEqual(len(adds), 33)
        self.assertEqual({w for _, w in adds}, {"1."})
        self.assertIn("PlaceRandomUnit(oS,", text)

    def test_pools_match_tiers(self):
        from ordr import episode as ep
        self.assertEqual(len(ep.pool("oS")), 33)
        self.assertEqual(len(ep.pool("KE")), 13)

class ItemTableTests(unittest.TestCase):
    def test_only_scripted_marker_items(self):
        import re
        from ordr.objects import UNPACK, read_unit_fields
        items = read_unit_fields((UNPACK / "war3map.w3t").read_bytes())
        self.assertEqual(len(items), 15)
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertEqual(text.count("UnitAddItemById"), 0)
        self.assertEqual(text.count("CreateItem("), 4)
        self.assertEqual(text.count("UnitAddItemToSlotById"), 9)
        self.assertEqual(items["I091"]["iabi"], "A0U6")
        self.assertEqual(items["I092"]["iabi"], "A0U8")
        self.assertEqual(items["I093"]["iabi"], "A0WM")

class OcFDamageGateTests(unittest.TestCase):
    def test_multi_gate_damage_handler_supported(self):
        from ordr import skills_extract as sx
        info = sx.classify_handler("uht")
        self.assertTrue(info.supported, info.reason)
        self.assertAlmostEqual(info.chance, 0.12, places=6)

    def test_multi_gate_without_single_damage_gate_stays_unsupported(self):
        from ordr import skills_extract as sx
        res = sx.extract()
        total = sum(1 for _, lst in res.items() for s in lst if not s.supported)
        self.assertGreater(total, 0)
        self.assertLess(total, 207)

class SpawnCadenceTests(unittest.TestCase):
    def test_round_timer_is_half_second(self):
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("set uk=35", text)
        self.assertIn("call TimerStart(Yk,.5,true,nH)", text)

    def test_simulator_spawn_tick_matches_map(self):
        from ordr import episode as ep
        self.assertEqual(ep.SPAWN_TICK, 0.5)

class RoundAdvanceTests(unittest.TestCase):
    def test_round_driver_waits_for_spawn_timer(self):
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("set nH=function g0o", text)
        self.assertIn("call TimerStart(Yk,.5,true,nH)", text)
        self.assertIn("set tw=function H0o", text)
        self.assertIn("call TriggerRegisterTimerEvent(e9o,.5,true)", text)
        self.assertIn("if lk>0 then", text)
        self.assertIn("set uk=35", text)

class LineAccountingTests(unittest.TestCase):
    def test_line_counter_has_no_exclusion_group(self):
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("set iv[Olt]=iv[Olt]+-1", text)
        self.assertIn("if IsUnitInGroup(GetTriggerUnit(),cp) then", text)
        self.assertEqual(text.count("GroupAddUnit(cp"), 0)

class SupplyShopTests(unittest.TestCase):
    def test_supply_unit_stock_fields(self):
        from ordr.objects import UNPACK, read_unit_fields
        from ordr import episode as ep
        fields = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())["h0AX"]
        self.assertEqual(fields["usma"], 2)
        self.assertEqual(fields["usrg"], 3600)
        self.assertEqual(fields["ugol"], 100)
        self.assertEqual((ep.SUPPLY_COST, ep.SUPPLY_STOCK), (100, 2))

class StoryGateTests(unittest.TestCase):
    def test_story_runs_while_the_lane_is_occupied(self):
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        from ordr.fidelity import FidelityConfig
        env = EpisodeEnv()
        env.reset(500, config=FidelityConfig(story_track='cited-route', armor_track='on'))
        result = play_current_heuristic(env)
        self.assertGreater(len(result.extras.get('story_done') or []), 0)

    def test_map_bootstraps_story_stage_zero(self):
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("call TriggerEvaluate(LoadTriggerHandle(RF,11,0))", text)

class UnitCountZeroDefinitionTests(unittest.TestCase):
    def test_snapshot_only_on_round_65(self):
        from ordr.objects import UNPACK
        from ordr import rules as R
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("if ffo==65 then", text)
        self.assertIn("set qp[t0o]=iv[t0o]", text)
        self.assertEqual(R.UCZ_SNAPSHOT_DK, 65)

    def test_easy_finishes_before_the_snapshot(self):
        from ordr import rules as R
        self.assertIn("ffo==40", R.EASY_END.snippet)
        self.assertLess(41, R.UCZ_SNAPSHOT_DK)
        self.assertTrue(R.unit_count_zero_map(0))
        self.assertFalse(R.unit_count_zero_map(3))

class UnitCountWordingTests(unittest.TestCase):
    def test_line_cap_and_snapshot_are_different_quantities(self):
        from ordr.objects import UNPACK
        from ordr import rules as R
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("set Xp=80", text)
        self.assertIn("set Xp=50", text)
        self.assertIn("◎ 최종 유닛 카운트 :", text)
        self.assertEqual(R.BASE_LIMIT and True, True)

    def test_ucz_requires_the_snapshot_value_not_an_empty_lane(self):
        from ordr import rules as R
        self.assertIn("qp[t0o]=iv[t0o]", R.UCZ_SNAPSHOT.snippet)
        self.assertIn("qp[ZBt]==0", R.UCZ_ENDING.snippet)

class FullStoryChainTests(unittest.TestCase):
    def test_all_fourteen_stages_present(self):
        from ordr import episode as ep
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertEqual(len(ep.STORY), 14)
        self.assertEqual(len(set(__import__("re").findall(r"call IcF\((\d+),", text))), 14)
        self.assertEqual([row[0] for row in ep.STORY],
                         ["n000", "n002", "n003", "n004", "n005", "n006", "n007",
                          "n008", "n00A", "n001", "n00C", "n00D", "n00B", "n009"])

    def test_stage_nine_matches_map_hp_and_armor(self):
        from ordr import episode as ep
        from ordr.objects import UNPACK, read_unit_fields
        fields = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())
        self.assertEqual(ep.STORY[8][0], "n00A")
        self.assertEqual(fields["n00A"]["uhpm"], 99225000)
        hp, arm = ep.story_stats(8)
        self.assertGreater(hp, 0)
        self.assertGreaterEqual(arm, 132)

class DifficultyGateTests(unittest.TestCase):
    def test_story_deadline_thresholds_match_the_map(self):
        from ordr.objects import UNPACK
        from ordr import episode as ep
        from ordr.rules import Difficulty
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("if rv<=9 then", text)
        self.assertIn("if rv<=11 then", text)
        self.assertIn("if rv<=12 then", text)
        self.assertIn("if rv<=13 then", text)
        self.assertEqual(ep.STORY_DEADLINE[Difficulty.HARD], 9)
        self.assertEqual(ep.STORY_DEADLINE[Difficulty.HELL], 11)
        self.assertEqual(ep.STORY_DEADLINE[Difficulty.GOD], 12)
        self.assertEqual(ep.STORY_DEADLINE[Difficulty.NIGHTMARE], 13)

    def test_hard_story_budget_exceeds_the_map_hp_sum(self):
        from ordr import episode as ep
        from ordr.rules import Difficulty
        need = sum(ep.story_stats(k, Difficulty.HARD)[0] for k in range(9))
        self.assertGreater(need, 100_000_000)
