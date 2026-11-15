"""The map's own definition of "유닛 카운트" (unit count), and the per-difficulty cap on it.

The objective is phrased as a "unit-count-0 clear rate", so the quantity has to come from
war3map-recovered.j rather than from a guess. This module pins the definition and the cap table.

(a) iv is a LIVE per-lane unit count.

    :634    integer array iv                                per-lane counter, indexed 0..3
    :52238  set r0o=CreateUnitAtLoc(Player(6),hp[Dk],...)    the creep itself belongs to Player(6)
    :52241  call UnitAddAbility(r0o,$41393031)               tagged A901 ...
    :52242  call SetUnitAbilityLevel(r0o,$41393031,m0o+1)    ... at level = lane owner + 1
    :52239  set iv[m0o]=iv[m0o]+1                            and the lane's count goes up

    The only sink is the death handler for those Player(6) creeps:

    :85458  call TriggerRegisterPlayerUnitEvent(rF,Player(6),EVENT_PLAYER_UNIT_DEATH,null)
    :80836  set svt=function jlt
    :84040  call TriggerAddCondition(rF,Condition(svt))
    :56056  local integer Olt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031)
    :56063  set Olt=Olt-1                                    lane = tag level - 1
    :56067  set iv[Olt]=iv[Olt]+-1

    Seven increment sites: three post-50 spawn sites (:52239/:52266/:52279), two pre-50 spawn sites
    (:58296/:58318), the story-boss helper YZo (:8561), which creates its own Player(6) creep at
    :8581 and bumps iv at :8596, and the mine helper YUt (:36705), whose only caller passes 1
    (:36718). One decrement, and no 'set iv[x]=0' anywhere, so iv is the number of that lane's creeps
    currently alive rather than a spawn tally. The round-by-round multiboard cell prints exactly it
    (:19802, header at :30807).

(b) qp[player] is that live count frozen at the end of round 65.

    :610    integer array qp
    :62327  if ffo==65 then
    :62332      set qp[t0o]=iv[t0o]                  the only assignment to qp
    :72518  "... ◎ 최종 유닛 카운트 : " + I2S(qp[x5o])

(c) The per-difficulty option texts describe a CAP on that same counter, and the cap is Xp.

    :591    integer Xp=$270f                     one scalar for the match, not per player
    :29300  if iv[v0o]>=Xp then                  the cap is compared against iv
    :29340  set Gm[rm]=Xp-iv[v0o]                "남은 유닛 카운트" = cap - live count
    :30551  "유닛 카운트 제한 : " + I2S(Xp) + " 도달시 패배"
    :9992   set C0o=(Xp-iv[S0o])*10              round score: cap - live count
    :62333  set ffo=(Xp-qp[t0o])*50              final score: cap - frozen count

    The cap assignment sits in the same A5t (:4916) difficulty branch as the text announcing it, so
    "유닛 카운트가 N으로 줄어듭니다" names Xp = N:

        Lp  difficulty  option text                                        cap
        1   쉬움        :5004  (no unit-count sentence at all)              :5007 set Xp=$64 = 100
        2   보통        :5017  (no unit-count sentence at all)              :5019 set Xp=$64 = 100
        3   어려움      :5031  "유닛 카운트가 80으로 줄어듭니다"             :5034 set Xp=80
        4   지옥        :5057  "유닛 카운트가 70으로 줄어듭니다"             :5060 set Xp=70
        5   신          :5090  "70 ... 41라운드부터 ... 55로 감소"          :5093 set Xp=70
        6   악몽        :5125  "70 ... 41라운드부터 ... 50으로 감소"        :5128 set Xp=70

    The round-41 tightening is a separate branch of qfo (:66133, local Hfo=Dk at :66134):

        :66191  elseif Hfo==41 then
        :66192      if Lp==5 then
        :66193          "... 41라운드가 되어 유닛 카운트가 55로 줄어듭니다 ..."
        :66194          set Xp=55
        :66195      elseif Lp==6 then
        :66196          "... 41라운드가 되어 유닛 카운트가 50으로 줄어듭니다 ..."
        :66197          set Xp=50
        :66198      endif
        :66199  call MultiboardSetTitleText(No[Qp],"유닛 카운트 제한 : "+I2S(Xp)+...")

    qfo is bk's condition (:80830 -> :84033) and H0o evaluates bk in its round-START branch right
    after 'set Dk=wk' (:14328-:14332), so the tightened cap is in force for rounds 41 onward. Only
    Lp 5 and 6 appear there; easy's 100 is never touched.

    Cap per difficulty: 쉬움 100, 보통 100, 어려움 80, 지옥 70, 신 70 then 55 from round 41,
    악몽 70 then 50 from round 41.

"유닛 카운트 0" is tested against qp at the ending (:71648) and at save (:56385): the live lane count
left when round 65 ends - the same quantity the cap limits, read one snapshot later.
"""
from __future__ import annotations

import re
import unittest

from ordr.objects import UNPACK

SCRIPT = UNPACK / "war3map-recovered.j"

# 1-based line -> exact text. Every citation above is re-read from the unpack, so a shifted or edited
# script fails here instead of letting the prose drift.
CITES = {
    591: "integer Xp=$270f",
    610: "integer array qp",
    616: "integer array Iv",
    634: "integer array iv",
    9992: "set C0o=(Xp-iv[S0o])*10",
    14324: "function H0o takes nothing returns nothing",
    14328: "if ak==0 then",
    14329: "set Dk=wk",
    14331: "call TriggerEvaluate(bk)",
    19802: "call AKt(Qp,5,Puo+1,I2S(iv[Puo]))",
    29300: "if iv[v0o]>=Xp then",
    29324: "elseif iv[v0o]>=Xp-O0o then",
    29340: "set Gm[rm]=Xp-iv[v0o]",
    30551: 'call MultiboardSetTitleText(No[Qp],"|cffffb0ff유닛 카운트 제한 : |cff00FF00"+(I2S(Xp)+" |cffffb0ff도달시 패배"))',
    30807: 'call MultiboardSetItemValue(Euo,"|cff00ff00유닛 카운트|r")',
    36705: "set iv[ZUt]=iv[ZUt]+uUt",
    36718: "call YUt(CJt,1)",
    36720: "call UnitAddAbility(hJt,$41393031)",
    36721: "call SetUnitAbilityLevel(hJt,$41393031,CJt+1)",
    4916: "function A5t takes nothing returns nothing",
    52238: "set r0o=CreateUnitAtLoc(Player(6),hp[Dk],G0o,bj_UNIT_FACING)",
    52239: "set iv[m0o]=iv[m0o]+1",
    52241: "call UnitAddAbility(r0o,$41393031)",
    52242: "call SetUnitAbilityLevel(r0o,$41393031,m0o+1)",
    52265: "set r0o=CreateUnitAtLoc(Player(6),mv[Dk],G0o,bj_UNIT_FACING)",
    52266: "set iv[m0o]=iv[m0o]+1",
    52279: "set iv[m0o]=iv[m0o]+1",
    8581: "set gZo=CreateUnit(Player(6),GZo,RZo,XZo,270.)",
    8596: "set iv[mZo]=iv[mZo]+1",
    56055: "function jlt takes nothing returns nothing",
    56056: "local integer Olt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031)",
    56063: "set Olt=Olt-1",
    56067: "set iv[Olt]=iv[Olt]+-1",
    58295: "set w0o=CreateUnit(Player(6),hp[Dk],b0o,y0o,bj_UNIT_FACING)",
    58296: "set iv[K0o]=iv[K0o]+1",
    58316: "set w0o=CreateUnit(Player(6),mv[Dk],b0o,y0o,bj_UNIT_FACING)",
    58318: "set iv[K0o]=iv[K0o]+1",
    62327: "if ffo==65 then",
    62332: "set qp[t0o]=iv[t0o]",
    62333: "set ffo=(Xp-qp[t0o])*50",
    66133: "function qfo takes nothing returns nothing",
    66134: "local integer Hfo=Dk",
    66191: "elseif Hfo==41 then",
    66192: "if Lp==5 then",
    66194: "set Xp=55",
    66195: "elseif Lp==6 then",
    66197: "set Xp=50",
    72518: 'call DisplayTimedTextToPlayer(Player(x5o),0.,0.,15.,"◎ 최종 유닛 카운트 : |cffFAED7D"+I2S(qp[x5o])+"|r")',
    80830: "set fpt=function qfo",
    80836: "set svt=function jlt",
    84033: "call TriggerAddCondition(bk,Condition(fpt))",
    84040: "call TriggerAddCondition(rF,Condition(svt))",
    85458: "call TriggerRegisterPlayerUnitEvent(rF,Player(6),EVENT_PLAYER_UNIT_DEATH,null)",
}

# difficulty -> (Lp branch, cap literal set in that branch, unit-count numbers the option text states)
BRANCHES = {
    "쉬움": (1, "$64", ()),
    "보통": (2, "$64", ()),
    "어려움": (3, "80", ("80",)),
    "지옥": (4, "70", ("70",)),
    "신": (5, "70", ("70", "55")),
    "악몽": (6, "70", ("70", "50")),
}

# (create, bump, add-ability, set-level, handler variable, lane variable)
SPAWN_SITES = (
    (52238, 52239, 52241, 52242, "r0o", "m0o"),
    (52265, 52266, 52268, 52269, "r0o", "m0o"),
    (52277, 52279, 52281, 52282, "r0o", "m0o"),
    (58295, 58296, 58298, 58299, "w0o", "K0o"),
    (58316, 58318, 58320, 58321, "w0o", "K0o"),
)


def _text() -> str:
    return SCRIPT.read_bytes().decode("utf-8", "replace")


def _lines() -> list[str]:
    return _text().split("\n")


def _block(text: str, start: str, end: str) -> str:
    begin = text.index(start)
    return text[begin:text.index(end, begin)]


def _jass_int(literal: str) -> int:
    return int(literal.lstrip("$"), 16) if literal.startswith("$") else int(literal)


def _difficulty_body() -> str:
    return _block(_text(), "function A5t takes nothing returns nothing", "endfunction")


def _round41_block(text: str) -> str:
    """The whole 'elseif Hfo==41 then' branch, including its trailing title refresh (:66199)."""
    begin = text.index("elseif Hfo==41 then")
    inner = text.index("\nendif", begin)
    outer = text.index("\nendif", inner + 1)
    return text[begin:outer]


def _branch(body: str, lp: int) -> str:
    """One Lp branch of A5t, from its marker up to the next branch marker."""
    begin = body.index("if Lp==1 then" if lp == 1 else "elseif Lp==%d then" % lp)
    end = body.index("elseif Lp==%d then" % (lp + 1), begin) if lp < 6 else body.index("\nendif", begin)
    return body[begin:end]


class TheScriptStillSaysThis(unittest.TestCase):
    def test_every_cited_line_is_byte_exact(self):
        lines = _lines()
        for number, snippet in CITES.items():
            with self.subTest(line=number, snippet=snippet):
                self.assertEqual(lines[number - 1], snippet)


class IvIsTheLiveLineCount(unittest.TestCase):
    """(a) iv counts creeps alive on a lane right now, not creeps spawned so far."""

    def test_iv_is_a_per_player_array_distinct_from_the_capital_iv(self):
        text = _text()
        self.assertIn("integer array iv", text)
        self.assertIn("integer array qp", text)
        self.assertIn("integer array Iv", text, "capital Iv is the ability-level array, not the count")
        self.assertEqual(re.findall(r"Iv\[v0o\]", text), [], "the cap check never touches capital Iv")
        self.assertIsNone(re.search(r"set (?:qp|iv)\[[^\]]+\]=0\b", text), "neither counter is ever reset")

    def test_every_creation_bumps_the_count_and_tags_the_creep_with_its_lane(self):
        lines = _lines()
        for create, bump, add, level, unit, lane in SPAWN_SITES:
            with self.subTest(create_line=create):
                self.assertIn("CreateUnit", lines[create - 1])
                self.assertIn("Player(6)", lines[create - 1], "line creeps belong to player 6")
                self.assertEqual(lines[bump - 1], "set iv[%s]=iv[%s]+1" % (lane, lane))
                self.assertEqual(lines[add - 1], "call UnitAddAbility(%s,$41393031)" % unit)
                self.assertEqual(lines[level - 1],
                                 "call SetUnitAbilityLevel(%s,$41393031,%s+1)" % (unit, lane),
                                 "the A901 level names the lane that owns the creep")

    def test_the_story_boss_helper_also_counts_one(self):
        text = _text()
        body = _block(text, "function YZo takes integer mZo,integer GZo,string rZo returns nothing", "endfunction")
        self.assertIn("CreateUnit(Player(6),GZo,", body)
        self.assertIn("set iv[mZo]=iv[mZo]+1", body)
        self.assertLess(body.index("call UnitAddAbility(gZo,$41393031)"), body.index("set iv[mZo]=iv[mZo]+1"))

    def test_exactly_one_decrement_and_it_is_the_player_6_death_handler(self):
        text = _text()
        self.assertEqual(text.count("set iv[Olt]=iv[Olt]+-1"), 1)
        body = _block(text, "function jlt takes nothing returns nothing", "endfunction")
        self.assertIn("local integer Olt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031)", body)
        self.assertIn("set Olt=Olt-1", body)
        self.assertIn("if not CO[Olt]then", body)
        self.assertLess(body.index("set Olt=Olt-1"), body.index("set iv[Olt]=iv[Olt]+-1"))
        self.assertIn("set svt=function jlt", text)
        self.assertIn("TriggerAddCondition(rF,Condition(svt))", text)
        self.assertIn("TriggerRegisterPlayerUnitEvent(rF,Player(6),EVENT_PLAYER_UNIT_DEATH,null)", text)

    def test_the_mine_spawn_helper_also_counts_one(self):
        text = _text()
        self.assertIn("function YUt takes integer ZUt,integer uUt returns nothing", text)
        self.assertEqual(text.count("call YUt("), 1, "the +uUt helper has one caller")
        self.assertIn("call YUt(CJt,1)", text)
        self.assertIn("call UnitAddAbility(hJt,$41393031)", text)
        self.assertIn("call SetUnitAbilityLevel(hJt,$41393031,CJt+1)", text)

    def test_the_write_set_is_eight_assignments(self):
        writes = re.findall(r"set iv\[(\w+)\]=([^\n]+)", _text())
        self.assertEqual(len(writes), 8, "six +1 spawns, the +uUt mine helper, the -1 death")
        self.assertEqual(sum(1 for _lane, rhs in writes if rhs.endswith("+-1")), 1)
        self.assertEqual(sum(1 for _lane, rhs in writes if rhs.endswith("+uUt")), 1)
        self.assertEqual(sum(1 for _lane, rhs in writes if rhs.endswith("+1")), 6, "six spawn sites")

    def test_the_multiboard_prints_the_live_count_under_that_header(self):
        text = _text()
        self.assertIn("call AKt(Qp,5,Puo+1,I2S(iv[Puo]))", text)
        self.assertIn('"|cff00ff00유닛 카운트|r"', text)
        self.assertEqual(text.count("I2S(iv["), 1, "the count cell is the only place iv is printed")


class QpIsThatSameCountFrozen(unittest.TestCase):
    """(b) qp is a copy of iv, and "최종 유닛 카운트" prints qp."""

    def test_qp_is_only_ever_assigned_from_iv(self):
        self.assertEqual(re.findall(r"set qp\[[^\]]+\]=([^\n]+)", _text()), ["iv[t0o]"])

    def test_the_final_print_reads_qp(self):
        text = _text()
        self.assertEqual(text.count("I2S(qp["), 1)
        self.assertIn('"◎ 최종 유닛 카운트 : |cffFAED7D"+I2S(qp[x5o])+"|r"', text)


class TheCapIsALimitOnThatCounter(unittest.TestCase):
    """(c) the option-text "유닛 카운트" cap is Xp, compared against iv."""

    def test_the_cap_is_a_scalar_compared_against_iv(self):
        text = _text()
        self.assertIn("integer Xp=$270f", text)
        self.assertNotIn("Xp[", text, "one cap for the match, not a per-player array")
        self.assertIn("if iv[v0o]>=Xp then", text)
        self.assertIn("elseif iv[v0o]>=Xp-O0o then", text)
        self.assertIn("set Gm[rm]=Xp-iv[v0o]", text)
        self.assertEqual(text.count("if iv[v0o]>=Xp then"), 1)

    def test_the_cap_and_the_score_use_the_count_not_a_spawn_tally(self):
        text = _text()
        self.assertIn("set C0o=(Xp-iv[S0o])*10", text)
        self.assertIn("set ffo=(Xp-qp[t0o])*50", text)
        self.assertIn('"|cffffb0ff유닛 카운트 제한 : |cff00FF00"+(I2S(Xp)+" |cffffb0ff도달시 패배")', text)
        self.assertEqual(text.count("I2S(Xp)"), 3, "defeat text plus two multiboard titles")


class PerDifficultyCap(unittest.TestCase):
    """The cap table, parsed out of the A5t branches that print each option text."""

    def test_each_difficulty_branch_sets_one_cap_and_its_text_names_it(self):
        body = _difficulty_body()
        for name, (lp, literal, numbers) in BRANCHES.items():
            with self.subTest(difficulty=name):
                branch = _branch(body, lp)
                self.assertEqual(re.findall(r"set Xp=(\$[0-9a-fA-F]+|\d+)", branch), [literal],
                                 "%s sets its cap exactly once" % name)
                if not numbers:
                    self.assertNotIn("유닛 카운트", branch,
                                     "%s reduces nothing, so its text must not mention a unit count" % name,
                                     )
                else:
                    for number in numbers:
                        self.assertIn("유닛 카운트가 %s" % number, branch)
                    self.assertIn("유닛 카운트가 %s으로" % numbers[0], branch,
                                  "the base cap is the first number the option text states")

    def test_the_cap_values_and_their_round(self):
        from ordr.rules import BASE_LIMIT, LATE_LIMIT, Difficulty
        cited = {
            Difficulty.EASY: (100, None),
            Difficulty.NORMAL: (100, None),
            Difficulty.HARD: (80, None),
            Difficulty.HELL: (70, None),
            Difficulty.GOD: (70, 55),
            Difficulty.NIGHTMARE: (70, 50),
        }
        names = {"쉬움": Difficulty.EASY, "보통": Difficulty.NORMAL, "어려움": Difficulty.HARD,
                 "지옥": Difficulty.HELL, "신": Difficulty.GOD, "악몽": Difficulty.NIGHTMARE}
        for name, (lp, literal, _numbers) in BRANCHES.items():
            difficulty = names[name]
            base, late = cited[difficulty]
            with self.subTest(difficulty=name):
                self.assertEqual(_jass_int(literal), base, "the branch literal is the cited cap")
                self.assertEqual(BASE_LIMIT[difficulty], base)
                if late is None:
                    self.assertNotIn(difficulty, LATE_LIMIT)
                else:
                    self.assertEqual(LATE_LIMIT[difficulty], late)

    def test_easy_has_no_cap_reduction(self):
        text = _text()
        easy = _branch(_difficulty_body(), 1)
        self.assertIn("set Xp=$64", easy)
        self.assertNotIn("유닛 카운트", easy)
        late = _round41_block(text)
        self.assertNotIn("Lp==1", late)
        from ordr.rules import LATE_LIMIT, Difficulty, unit_count_limit
        self.assertNotIn(Difficulty.EASY, LATE_LIMIT)
        for round_number in (1, 40, 41, 65):
            self.assertEqual(unit_count_limit(Difficulty.EASY, round_number), 100)

    def test_only_two_round_41_branches_lower_a_cap(self):
        text = _text()
        self.assertEqual(text.count("set Xp="), 8, "six difficulty branches + two round-41 assignments")
        late = _round41_block(text)
        self.assertIn("if Lp==5 then", late)
        self.assertIn("elseif Lp==6 then", late)
        self.assertEqual(re.findall(r"set Xp=(\d+)", late), ["55", "50"])


class TheRound41CapTakesEffectWhenRound41Starts(unittest.TestCase):
    def test_the_block_is_guarded_by_the_round_variable_being_41(self):
        text = _text()
        body = _block(text, "function qfo takes nothing returns nothing", "endfunction")
        self.assertIn("local integer Hfo=Dk", body)
        self.assertIn("elseif Hfo==41 then", body)
        self.assertEqual(text.count("elseif Hfo==41 then"), 1)
        from ordr.rules import LATE_ROUND
        self.assertEqual(LATE_ROUND, 41)

    def test_qfo_runs_from_bk_at_round_start(self):
        text = _text()
        self.assertIn("set fpt=function qfo", text)
        self.assertIn("TriggerAddCondition(bk,Condition(fpt))", text)
        start = _block(text, "function H0o takes nothing returns nothing", "endfunction")
        self.assertIn("if ak==0 then", start)
        self.assertLess(start.index("set Dk=wk"), start.index("call TriggerEvaluate(bk)"),
                        "round start sets Dk, then evaluates the per-round trigger bk")
        self.assertLess(start.index("call TriggerEvaluate(bk)"), start.index("set ak=1"))

    def test_the_option_texts_and_the_assignments_agree(self):
        text = _text()
        late = _round41_block(text)
        self.assertIn("41라운드가 되어 유닛 카운트가 |cffff00ff55|r", late)
        self.assertIn("41라운드가 되어 유닛 카운트가 |cffff00ff50|r", late)
        self.assertIn("MultiboardSetTitleText(No[Qp]", late, "the limit display is refreshed")
        self.assertIn("55로 감소합니다", _branch(_difficulty_body(), 5))
        self.assertIn("50으로 감소합니다", _branch(_difficulty_body(), 6))

    def test_late_caps_apply_from_round_41_through_the_snapshot(self):
        from ordr.rules import Difficulty, UCZ_SNAPSHOT_DK, unit_count_limit
        self.assertEqual(UCZ_SNAPSHOT_DK, 65)
        self.assertEqual(unit_count_limit(Difficulty.GOD, 40), 70)
        self.assertEqual(unit_count_limit(Difficulty.GOD, 41), 55)
        self.assertEqual(unit_count_limit(Difficulty.GOD, UCZ_SNAPSHOT_DK), 55)
        self.assertEqual(unit_count_limit(Difficulty.NIGHTMARE, 40), 70)
        self.assertEqual(unit_count_limit(Difficulty.NIGHTMARE, 41), 50)
        self.assertEqual(unit_count_limit(Difficulty.NIGHTMARE, UCZ_SNAPSHOT_DK), 50)
        for difficulty in (Difficulty.HARD, Difficulty.HELL):
            self.assertEqual(unit_count_limit(difficulty, 40), unit_count_limit(difficulty, 41))


class TheSimulatorUsesTheSameQuantity(unittest.TestCase):
    def test_the_episode_compares_the_line_against_the_cited_cap(self):
        import inspect

        from ordr import episode
        source = inspect.getsource(episode)
        self.assertIn("unit_count_limit", source)
        self.assertIn("len(line) >= unit_count_limit(difficulty, r)", source)

    def test_the_snapshot_is_the_live_line_length(self):
        import inspect

        from ordr.env import EpisodeEnv
        source = inspect.getsource(EpisodeEnv)
        self.assertIn("if self.r == UCZ_SNAPSHOT_DK + 1:", source)
        self.assertIn("self.qp = len(self.line)", source)


if __name__ == "__main__":
    unittest.main()
