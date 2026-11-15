from __future__ import annotations

from dataclasses import dataclass
from enum import IntEnum

# Difficulty mirrors the map's six-way picker: all six are selectable, not five.
# A5t sets the display string `mp` once per Lp branch (set mp= :5006 :5018 :5032 :5058 :5091 :5126)
# to 쉬움/보통/어려움/지옥/신/악몽; picker units u000-u005 (war3map.wts "난이도 - <name>") each
# click to Lp 1-6 at :25602/:25627/:25652/:25677/:25702/:25727. English member names are faithful
# (NORMAL=보통, HARD=어려움); KOREAN_NAME carries the map's own label.
# tests/test_difficulty_names_source.py re-parses the script and the string table, so a 5-vs-6 drift fails.


class Difficulty(IntEnum):
    EASY = 1
    NORMAL = 2
    HARD = 3
    HELL = 4
    GOD = 5
    NIGHTMARE = 6


KOREAN_NAME = {
    Difficulty.EASY: "쉬움",
    Difficulty.NORMAL: "보통",
    Difficulty.HARD: "어려움",
    Difficulty.HELL: "지옥",
    Difficulty.GOD: "신",
    Difficulty.NIGHTMARE: "악몽",
}


@dataclass(frozen=True)
class CitedRule:
    snippet: str
    note: str


EASY_CLEAR = CitedRule(
    "41라운드|r 진입시 클리어합니다.",
    "Easy stated clear is entering round 41.",
)
NORMAL_CLEAR = CitedRule(
    "50라운드|r 센고쿠 처치시 클리어합니다.",
    "Normal stated clear is killing Sengoku on round 50.",
)
HARD_COUNT = CitedRule(
    "유닛 카운트가 80으로 줄어듭니다.",
    "Hard line-count limit is 80.",
)
HELL_COUNT = CitedRule(
    "유닛 카운트가 70으로 줄어듭니다.",
    "Hell line-count limit is 70.",
)
GOD_LATE = CitedRule(
    "41라운드가 되어 유닛 카운트가 |cffff00ff55|r",
    "God limit becomes 55 when the round becomes 41.",
)
NIGHTMARE_LATE = CitedRule(
    "41라운드가 되어 유닛 카운트가 |cffff00ff50|r",
    "Nightmare limit becomes 50 when the round becomes 41.",
)
LOSS_MESSAGE = CitedRule(
    "자신의 라인 유닛이 |cff00ced1",
    "Defeat text names the line-count limit Xp.",
)
DEATH_INIT = CitedRule(
    "set wp[Aoo]=20",
    "Player setup sets the death counter to 20.",
)
ROUND_TIMER = CitedRule(
    "set Gv=32",
    "Non-boss round timer duration assigned as 32.",
)
ROUND_START = CitedRule(
    "call TimerStart(Mk,Gv,false,vH)",
    "Rounds 1-50 that are not boss rounds run the timer stored in Gv.",
)
LATE_ROUND_START = CitedRule(
    "call TimerStart(Mk,Gv,false,kH)",
    "Rounds after 50 run the same Gv timer, including boss rounds.",
)
BOSS_TIMER = CitedRule(
    "call TimerStart(Mk,60.,false,vH)",
    "Boss round timer is 60 seconds on the Dk<=50 path.",
)
WARNING_MARGIN = CitedRule(
    "if Dk<=40 then\nset O0o=15\nelse\nset O0o=10",
    "Warning fires at limit minus 15 through round 40, else minus 10.",
)

BASE_LIMIT = {
    Difficulty.EASY: 100,
    Difficulty.NORMAL: 100,
    Difficulty.HARD: 80,
    Difficulty.HELL: 70,
    Difficulty.GOD: 70,
    Difficulty.NIGHTMARE: 70,
}

LATE_LIMIT = {
    Difficulty.GOD: 55,
    Difficulty.NIGHTMARE: 50,
}

STARTING_DEATHS_RULE = CitedRule(
    "set wp[Aoo]=20",
    "Initialiser at :57267 (next to lp[Aoo]=21): each player starts with 20 death credits.",
)
STARTING_DEATHS = 20
LATE_ROUND = 41
PLAYERS = 4
NORMAL_SPAWNS = 35
EARLY_BOSS_SPAWNS = 1
LATE_BOSS_EXTRA = 1

SPAWN_NORMAL = CitedRule(
    "set Tk=35",
    "Rounds 1-50 that are not multiples of 10 spawn 35 line units.",
)
SPAWN_LATE = CitedRule(
    "set uk=35",
    "Rounds after 50 spawn 35 line units.",
)
SPAWN_EARLY_BOSS = CitedRule(
    "set Tk=1",
    "Rounds 1-50 that are multiples of 10 spawn one boss unit.",
)
LINE_DEATH = CitedRule(
    "set iv[Olt]=iv[Olt]+-1",
    "A line unit dying subtracts one from that player's line count.",
)


def spawns_per_player(round_number: int) -> int:
    if round_number <= 0:
        return 0
    # Pre-50 `%10` rounds spawn the boss INSTEAD of the wave (1 spawn). Post-50 boss rounds spawn the
    # wave plus a separate boss creature (`hp[Dk]` :52238 and `mv[Dk]` :52265/:52277), so the `%10`
    # rule must not apply above round 50 or rounds 55/60/65 double-count.
    is_early_boss = round_number % 10 == 0 and round_number <= 50
    base = EARLY_BOSS_SPAWNS if is_early_boss else NORMAL_SPAWNS
    extra = LATE_BOSS_EXTRA if round_number > 50 and round_number % 5 == 0 else 0
    return base + extra


def unit_count_limit(difficulty: Difficulty, round_number: int) -> int:
    if round_number >= LATE_ROUND and difficulty in LATE_LIMIT:
        return LATE_LIMIT[difficulty]
    return BASE_LIMIT[difficulty]


def warning_margin(round_number: int) -> int:
    if round_number <= 40:
        return 15
    return 10


def round_seconds(round_number: int) -> int:
    if 0 < round_number <= 50 and round_number % 10 == 0:
        return 60
    return 32


# --- unit_count_0 (resolved from map text, 2.331) ---
UCZ_SNAPSHOT = CitedRule(
    "set qp[t0o]=iv[t0o]",
    "o0o: on Dk==65 each active player's qp is set to the line count iv.",
)
UCZ_SNAPSHOT_ROUND = CitedRule(
    "if ffo==65 then",
    "The qp snapshot only happens when round Dk is 65.",
)
UCZ_ENDING = CitedRule(
    "if CO[ZBt] and qp[ZBt]==0 and GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING",
    "uBt (ending) announces 유닛 카운트 0 for each active user whose qp is 0.",
)
UCZ_ENDING_TEXT = CitedRule(
    "|cffff0000유닛 카운트 0|r |cff04ffc4을 달성하셨습니다!|r",
    "Ending text for unit count 0.",
)
UCZ_NIGHTMARE_BONUS = CitedRule(
    "if Lp==6 and qp[O9o]==0 then",
    "k9o (save): nightmare (Lp==6) with qp==0 grants +1 berry.",
)
UCZ_BONUS_TEXT = CitedRule(
    "최종 유닛 카운트 0을 달성하여",
    "Save bonus text: final unit count 0.",
)
ENDING_HOOK = CitedRule(
    "call TriggerAddCondition(FQ,Condition(Jpt))",
    "FQ runs Jpt, and Jpt is function uBt.",
)
ENDING_HOOK_FN = CitedRule("set Jpt=function uBt", "Jpt is uBt.")
EASY_END = CitedRule(
    "elseif ffo==40 then\nif Lp==1 then\nset lk=lk+1\nset Pp=true\ncall TriggerEvaluate(FQ)",
    "Easy ends (FQ -> uBt) in o0o when Dk==40 completes, i.e. entering 41.",
)
OVERFLOW_CHECK = CitedRule(
    "if iv[v0o]>=Xp then",
    "n0o: line count >= limit Xp costs one death (wp-1); wp<=0 loses.",
)
OVERFLOW_DEATH = CitedRule("set wp[v0o]=wp[v0o]-1", "Each overflow check removes one death.")
OVERFLOW_TIMER = CitedRule(
    "call TriggerRegisterTimerEvent(Rk,.5,true)",
    "Overflow check trigger Rk fires every 0.5s once nQ -> s0o re-enables it; U0o disables it at round start.",
)
OVERFLOW_WQ_CONDITION = CitedRule(
    "call TriggerAddCondition(WQ,Condition(jH))",
    "WQ evaluates jH (n0o): the cap check is a trigger condition, not a one-shot action.",
)
OVERFLOW_SPAWN_TICK = CitedRule(
    "call TriggerEvaluate(WQ)",
    "Every l0o/g0o spawn tick ends with TriggerEvaluate(WQ) (:58329 pre-50, :52306 post-50), i.e. n0o every 0.5s.",
)
OVERFLOW_ROUND_START = CitedRule(
    "call TriggerEvaluate(bk)",
    "H0o evaluates bk at round start (:14331); bk carries Condition(Fvt)=U0o, which calls n0o once.",
)
EASY_HP = CitedRule(
    "모든 라운드 유닛들의 체력이 15% 감소합니다.",
    "Easy (Lp==1) round units have 15% less HP.",
)
EASY_HP_FACTOR = 0.85
EASY_STORY_HP = CitedRule(
    "스토리의 체력이 20% 감소합니다",
    "Easy (Lp==1) story units also have 20% less HP.",
)
EASY_STORY_HP_FACTOR = 0.80
EASY_NO_BOSS_DEFEAT = CitedRule(
    "보스를 죽이지 못해도 패배하지 않으며",
    "Easy (Lp==1) does not lose the run when a boss survives the round.",
)
UCZ_SNAPSHOT_DK = 65


def unit_count_zero_map(qp_value: int) -> bool:
    """Map-literal: uBt checks qp[p]==0. qp defaults to 0 and is only set on Dk==65."""
    return qp_value == 0


# --- run 3 cites (episode v2) ---
SPAWN_TICK = CitedRule("call TimerStart(Kk,.5,true,SH)", "Line units spawn one per player every 0.5s (timer Kk).")
SPAWN_DONE = CitedRule("if Tk==0 then\ncall PauseTimer(Kk)\nset lk=lk-1\ncall TriggerEvaluate(nQ)",
                       "l0o: after the last spawn tick it evaluates nQ.")
NQ_HOOK = CitedRule("call TriggerAddCondition(nQ,Condition(Ivt))", "nQ runs Ivt.")
NQ_FN = CitedRule("set Ivt=function s0o", "Ivt is s0o.")
S0O_BODY = CitedRule("function s0o takes nothing returns nothing\ncall EnableTrigger(Rk)", "s0o enables Rk.")
RK_ONCE = CitedRule("function U0o takes nothing returns nothing\ncall n0o()\ncall DisableTrigger(Rk)",
                    "Rk action runs the overflow check n0o once then disables Rk.")
SPAWN_COUNT_AT_CREATE = CitedRule("set w0o=CreateUnit(Player(6),mv[Dk],b0o,y0o,bj_UNIT_FACING)\ncall SetUnitPathing(w0o,false)\nset iv[K0o]=iv[K0o]+1",
                                  "Line count iv rises when the unit is created.")
SPAWN_RECT_P0 = CitedRule("set cJ[0]=Dc", "Player 0 line units spawn at rect Dc center.")
LOOP_DC_LC = CitedRule("set lc=Rect(-5024.,3424.,-4960.,3488.)", "rect lc")
LOOP_AC = CitedRule("set ac=Rect(-2592.,3424.,-2528.,3488.)", "rect ac")
LOOP_VC = CitedRule("set Vc=Rect(-2592.,5600.,-2528.,5664.)", "rect Vc")
EASY_BOSS_HP_TECH = CitedRule("set W5t=Player(6)\ncall SetPlayerTechResearched(W5t,$52303042,1)",
                              "Easy researches R00B (rhpo -0.15) for Player(6), the line-unit owner.")
EASY_BOSS_ARMOR_TECH = CitedRule("set W5t=Player(6)\ncall SetPlayerTechResearched(W5t,$5230304f,3)",
                                 "Easy researches R00O (rarm) level 3 for Player(6).")
START_WISPS = CitedRule("call DUt(Player(r9o),$65304958,5,GetRectCenterX(Kc),GetRectCenterY(Kc),bj_UNIT_FACING)",
                        "Each player starts with 5 e0IX random-unit wisps.")
WISP_SHIP = CitedRule("if Mto(1,$2710)<=24 then\nset gyt=$68303630", "Wisp: 24/10000 gives ship h060.")
WISP_BALANCE = CitedRule("elseif ModuloInteger(Oo[hyt]+1,2)==0 then", "Wisp: every other pick takes the less-picked of two po entries.")
WISP_HOLD = CitedRule("set Pyt=CreateUnit(Player(hyt),gyt,iyt,cyt,bj_UNIT_FACING)\ncall IssueImmediateOrder(Pyt,\"holdposition\")",
                      "Wisp unit is created and ordered to hold position.")
SUPPLY_UNIT = CitedRule("if Mto(1,$64)<=50 then\nset ACF=uv[Mto(1,9)]", "Supply: 50% common uv[1..9], else tO[0..12] (after 10/1000 ship).")
SUPPLY_UNCOMMON = CitedRule("set ACF=tO[Mto(0,12)]", "Supply uncommon pick.")
KILL_GOLD_FORMULA = CitedRule("set W0o=R2I(1.+2.*(W0o/5.)+3.*(W0o/6.)-W0o/10.)", "Kill gold base by round.")
SOLO_GOLD = CitedRule("추가로 |cffffd70010 골드|r를 획득합니다!", "Solo play (one player) grants +10 gold.")
SUPPLY_STOCK_FIELDS = "w3u h0AX usma=2 usrg=3600 (stock 2, replenish 3600s)"


# --- run 4 cites (episode v3: lumber, gambles, 조합) ---
ROUND_START_FN = CitedRule("function T0o takes nothing returns nothing\nlocal integer e0o\nif Dk<=0 or Dk>50 then", "T0o: round start for Dk 1..50.")
ROUND_WISPS = CitedRule("if Dk>1 then\nset e0o=0\nloop\nexitwhen e0o>=4\ncall yEt(Player(e0o),2)", "Every round Dk>1 (<=50) each player gets 2 e0IX wisps.")
ROUND_WISPS_POST_50 = CitedRule(
    "function L0o takes nothing returns nothing\nlocal integer P0o\nif Dk<=50 then\nreturn\nendif\nset lk=lk+1\nif Dk>1 then\nset P0o=0\nloop\nexitwhen P0o>=4\ncall yEt(Player(P0o),2)",
    "L0o :18879-18901, grant at :18889: rounds Dk>50 also give each player 2 e0IX wisps. L0o is registered on the "
    "same round-start trigger bk as T0o (:84044 Avt=L0o, :84046 vvt=T0o) and returns for Dk<=50, so the two "
    "functions are disjoint and together cover every round 2..66.")
ROUND_TIMER = CitedRule("set Tk=35\ncall TimerStart(Kk,.5,true,SH)", "T0o starts spawn timer Kk with 35 spawns (resolves A10).")
LCF_LUMBER = CitedRule("if Mto(1,$64)>33 then\nset wcF=Player(bcF)\ncall SetPlayerState(wcF,PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(wcF,PLAYER_STATE_RESOURCE_LUMBER)+1)", "lcF: wisp -> 1 lumber when Mto(1,100)>33.")
LCF_GOLD = CitedRule("set DcF=75*Dk", "lcF otherwise pays 75*Dk gold.")
SHOP_START = CitedRule("set Vs[r9o]=CreateUnit(Player(r9o),$68303632", "Each player starts with shop h062 (w3u useu h06F,h0AX,H0AZ; utra h06D,h06B,h06C,h069).")
GAMBLE_FAIL = CitedRule("set PE[DnF]=PE[DnF]+1\nif Mto(1,$64)<=15 then", "dnF (h06B): 15% fail.")
GAMBLE_SHIP = CitedRule("if Mto(1,$64)<=2 then\nset GE[DnF]=GE[DnF]+1", "dnF: then 2% ship h060.")
GAMBLE_UU = CitedRule("set bj_lastCreatedUnit=PlaceRandomUnit(UU,Player(DnF)", "dnF uncommon branch draws pool UU.")
POOL_UU = CitedRule("call UnitPoolAddUnitType(UU,$6830304d,1.)", "Pool UU (13 uncommons, weight 1) = tO list.")
POOL_JU = CitedRule("call UnitPoolAddUnitType(JU,$6830314b,1.)", "Pool JU (32 특별 units, weight 1).")
POOL_NU = CitedRule("call UnitPoolAddUnitType(nU,$68303958,1.)", "Pool nU (43 희귀 units, weight 1).")
CHEAP_HOOK = CitedRule("call Kdt(13,$68303646,txt)", "h06F sale runs txt=Eoo.")
CHEAP_WIN = CitedRule("if Mto(1,$64)>25 then\nset Coo=Mto(10,50)", "Eoo: 75% pays 10..50 gold.")
CHEAP_FAIL = CitedRule("set Coo=Mto(3,5)", "Eoo: else 3..5 gold.")
HIGH_HOOK = CitedRule("call Kdt(13,$4830415a,oxt)", "H0AZ sale runs oxt=Loo.")
HIGH_WIN = CitedRule("if Mto(1,$64)>30 then\nset Joo=Mto($1f4,$1194)", "Loo: 70% pays 500..4500.")
HIGH_FAIL = CitedRule("set Joo=Mto($12c,$190)", "Loo: else 300..400.")
HIGH_CAP = CitedRule("if Vp[Uoo]>=$88b8 then", "Loo: after 35000 cumulative payout the shop graduates.")
HIGH_GRAD = CitedRule("set Vs[Uoo]=CreateUnit(Player(Uoo),$68303843,ioo,coo,bj_UNIT_FACING)", "Graduation replaces the shop with h08C (useu h0AL,H0B0).")
WOOD_SHOP = CitedRule("set w[Uoo]=w[Uoo]+5\ncall AddUnitToStock(Vs[Uoo],$6830414b,w[Uoo],7)", "h0AK (10000 gold -> 1 lumber) stock w[p]+5 after graduation.")
RARE_HOOK = CitedRule("call Kdt(13,$48304230,Fxt)", "H0B0 sale runs Fxt=JnF.")
RARE_PICK = CitedRule("if Mto(1,$64)<=99 then\nset bj_lastCreatedUnit=PlaceRandomUnit(nU,Player(nnF),CnF,SnF,bj_UNIT_FACING)", "JnF: 99% pool nU else kU.")
MID_HOOK = CitedRule("call Kdt(14,$68303643,Nxt)", "h06C training runs Nxt=ICF.")
MID_FAIL = CitedRule("set rE[qnF]=rE[qnF]+1", "ICF counter, followed by Mto(1,100)<=30 fail.")
MID_SHIP = CitedRule("if Mto(1,$3e8)<=45 then", "ICF: 45/1000 ship.")
MID_JU = CitedRule("set bj_lastCreatedUnit=PlaceRandomUnit(JU,Player(qnF),fnF,tCF,bj_UNIT_FACING)", "ICF: else pool JU.")
FUSION_CAST = CitedRule("set pI=GetSpellAbilityId()", "A1o: casting a recipe ability starts fusion l0t.")
FUSION_FLOW = CitedRule("if not OBo(pI,D0t) then\nreturn false\nendif\ncall SBo(pI,D0t)\ncall iBo(pI,D0t)", "l0t: check all reqs (tk1), consume (tk2), create results (tk3).")
FUSION_UNIT_CHECK = CitedRule("set lxo=lxo-ayt(iP[GetPlayerId(wxo)],Dxo,Rw)", "UNIT req: owned count must cover fj.")
FUSION_UPUN = CitedRule("elseif pwt==$5550554e then", "UPUN appears only in display Ewt; no tk[1]/tk[2] handler is registered for it.")
FUSION_GOLD = CitedRule("set Exo=Exo-GetPlayerState(Sxo,PLAYER_STATE_RESOURCE_GOLD)", "GOLD req check.")
FUSION_WOOD = CitedRule("set Bxo=Bxo-GetPlayerState(Hxo,PLAYER_STATE_RESOURCE_LUMBER)", "WOOD req check.")
FUSION_RESULT = CitedRule("set eNo=CreateUnit(XNo,gNo,YNo,MNo,bj_UNIT_FACING)", "Result units created.")
FUSION_TABLE = CitedRule("call SaveInteger(Ik,Hj,Bj,$6830304b)", "Recipe table example: A00D -> h00K (h003+h009).")
SHOP_FIELDS = "w3u: h06F ugol10 usrg11 (no usma); H0AZ ugol500 usma7 usrg9; h06B ugol200 ulum1; h06C ugol1000 ulum2; H0B0 ugol5000 usma1; h0AK ugol10000 usma7"

# --- run 5: attack-proc skills (skills_extract.py / skills.py) and extra recipe checks ---
SKILL_DISPATCH = CitedRule("call TriggerEvaluate(LoadTriggerHandle(b,0,GetUnitTypeId(GetAttacker())))", "tLt: on every attack, run the handler registered for the attacker unit type.")
SKILL_REG_H012 = CitedRule("call OcF($68303132,Zf)", "OcF registers h012's attack handler Zf.")
SKILL_FN_H012 = CitedRule("set Zf=function fxF", "Zf = fxF.")
SKILL_CHANCE_H012 = CitedRule("if Mto(1,$64)<=16 then\ncall TriggerExecute(FS)", "h012: 16% proc.")
SKILL_AOE_H012 = CitedRule("call hft(tNF,450.,", "h012 proc radius 450.")
SKILL_DMG_H012 = CitedRule("call aVo(LoadUnitHandle(KR,0,as*$1f4),GetEnumUnit(),3000.,1.,1.,ATTACK_TYPE_NORMAL,DAMAGE_TYPE_UNIVERSAL)", "h012 proc deals 3000*yto(1,1) to each enum unit.")
SKILL_STORY_GUARD = CitedRule("$41393034)>0 then", "A904 story guard; branches behind it are skipped by the extractor.")
SKILL_DB = CitedRule("set DB=function QNF", "DB = QNF (damage callback).")
RECIPE_KING = CitedRule("if vv[pxo]>0 then", "KING check (vxo) only fails under 패왕의길 항법 (vv>0).")
RECIPE_UBAN = CitedRule("return (not RLt(drF,qrF))and mLt(drF,qrF)", "UBAN check (Wxo->frF) fails only for units in ban tables.")
RUN5 = ["SKILL_DISPATCH","SKILL_REG_H012","SKILL_FN_H012","SKILL_CHANCE_H012","SKILL_AOE_H012","SKILL_DMG_H012","SKILL_STORY_GUARD","SKILL_DB","RECIPE_KING","RECIPE_UBAN"]

# --- run 6: upgrades (w3q + MSF cascades + start levels) and boss rewards ---
UPG_RESEARCH = CitedRule("call SetPlayerTechResearched(ZSF,YSF,GetPlayerTechCount(ZSF,uSF,true)+1)", "MSF: research finish sets level = count+1.")
UPG_CASCADE_R004 = CitedRule("if GetResearched()==$52303034 then\ncall SetPlayerTechResearched(ZSF,$52303232,GetPlayerTechCount(ZSF,$52303232,true)+1)", "R004 (제한) cascades +1 to R022,R006,R02Q,R01T,R01U.")
UPG_CASCADE_R000 = CitedRule("if GetResearched()==$52303030 then\ncall SetPlayerTechResearched(ZSF,$52303256", "R000 (전설) cascades to R02V,R01X,R01J,R01Z,R02B,R02S,R01Y,R001.")
UPG_CASCADE_R002 = CitedRule("if GetResearched()==$52303032 then\ncall SetPlayerTechResearched(ZSF,$52303233", "R002 (불멸) cascades to R023,R020.")
UPG_CASCADE_R003 = CitedRule("if GetResearched()==$52303033 then\ncall SetPlayerTechResearched(ZSF,$52303043", "R003 (초월) cascades to R00C,R005,R02W,R00D,R02J.")
UPG_LAB = CitedRule("set TC[r9o]=CreateUnit(Player(r9o),$68303651", "Each player starts with researcher h06Q (and h06R next line).")
UPG_START_R000 = CitedRule("call SetPlayerTechResearched(g9o,$52303030,1)", "Start: R000 (and 27 others) set to level 1.")
BOSS20_KILL = CitedRule('GetObjectName($6f303157)+"|cffff8200 처치!|r"', "r20 boss o01W kill handler.")
BOSS20_GOLD = CitedRule("call SetPlayerState(Ggt,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(Ggt,PLAYER_STATE_RESOURCE_GOLD)+$5dc)", "o01W reward 1500 gold.")
BOSS20_R00H = CitedRule("call SetPlayerTechResearched(Player(mgt),$52303048,1)", "o01W grants R00H (unlocks upgrade levels >=13 via greq lvl13).")
RUN6 = ["UPG_RESEARCH","UPG_CASCADE_R004","UPG_CASCADE_R000","UPG_CASCADE_R002","UPG_CASCADE_R003","UPG_LAB","UPG_START_R000","BOSS20_KILL","BOSS20_GOLD","BOSS20_R00H"]

# --- run 9: normal difficulty + boss timeout ---
NORMAL_SETUP = CitedRule('elseif Lp==2 then\ncall DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|cffffd70050\ub77c\uc6b4\ub4dc|r \uc13c\uace0\ucfe0 \ucc98\uce58\uc2dc \ud074\ub9ac\uc5b4\ud569\ub2c8\ub2e4.")', "A5t Lp==2 (보통) setup.")
NORMAL_LINE_TECHS = CitedRule("set W5t=Player(6)\ncall SetPlayerTechResearched(W5t,$5230304e,1)\nset W5t=Player(6)\ncall SetPlayerTechResearched(W5t,$52303041,1)", "Normal: Player(6) gets R00N (boss rhpo 0.0) and R00A lvl1 (line rhpo +0.1); R00O lvl3 as easy.")
NORMAL_END = CitedRule("elseif ffo==50 then\nif not gp then\nset lk=lk+1\nset Pp=true\ncall TriggerEvaluate(FQ)", "o0o: when round 50 ends and gp is false (Lp 1/2), the game clears.")
ROUND_END_YK = CitedRule("else\ncall TriggerEvaluate(yk)\nset ak=0", "H0o: alternate timer ticks evaluate yk (round end).")
BOSS_TIMEOUT_REG = CitedRule("call TriggerAddCondition(yk,Condition(dpt))", "Vfo (dpt) runs at every round end; no Lp guard.")
BOSS_TIMEOUT_FN = CitedRule("set dpt=function Vfo", "dpt = Vfo.")
BOSS_TIMEOUT = CitedRule('if Ct[afo]!=0 then\ncall DisplayTimedTextToPlayer(Player(afo),0.,0.,10.,"|cffa29091[\ud328\ubc30]|r \ubcf4\uc2a4\ub97c \uc2dc\uac04\ub0b4\uc5d0 \uc7a1\uc9c0 \ubabb\ud574 |cffff0000\ud328\ubc30|r\ud558\uc168\uc2b5\ub2c8\ub2e4.")\ncall Xlo(afo)', "Boss alive at end of a boss round -> player eliminated.")
BOSS_CT_INC = CitedRule("set Ct[K0o]=Ct[K0o]+1", "Boss spawn increments Ct (all difficulties).")
BOSS_CT_DEC = CitedRule("set Ct[plt]=Ct[plt]-1", "Boss death decrements Ct.")
RUN9 = ["NORMAL_SETUP","NORMAL_LINE_TECHS","NORMAL_END","ROUND_END_YK","BOSS_TIMEOUT_REG","BOSS_TIMEOUT_FN","BOSS_TIMEOUT","BOSS_CT_INC","BOSS_CT_DEC"]

# --- run 10: 항법 긴급소집 wildcard, select wisps, trait points ---
HANGBEOP_GATE = CitedRule("if Dk<20 then", "HPo/ALo: 항법 only from round 20.")
HANGBEOP_CHOOSE = CitedRule("local integer aPo=S2I(BlzGetTriggerSyncData())", "HPo: chosen index from UI sync (NAVI_1IDX) -> UPo(aPo, player).")
HANGBEOP_SYNC = CitedRule('call AcF("NAVI_1IDX",Dxt)', "NAVI_1IDX sync -> Dxt = HPo.")
WILDCARD_GRANT = CitedRule("call mkF(wW[EPo],$41303943,true)\ncall SetUnitAbilityLevel(wW[EPo],$41303943,3)", "UPo SPo==2 (긴급소집): A09C wildcard with 3 charges.")
WILDCARD_SPECIAL = CitedRule("if GetUnitAbilityLevel(icF,$41304241)<=0 and GetUnitTypeId(icF)!=$68303143 and GetUnitTypeId(icF)!=$68303135 then", "RcF: target must be 특별 (A0BA, or h01C/h015).")
WILDCARD_CLONE = CitedRule("set bj_lastCreatedUnit=CreateUnit(Player(PcF),GetUnitTypeId(icF),LcF,mcF,bj_UNIT_FACING)", "RcF: creates a copy of the target unit type.")
SELECT_WISP = CitedRule("if GetUnitTypeId(GetTriggerUnit())!=$65303138 then", "e018 흔함선택위습 handlers (CKt etc.) turn it into a chosen common (not used by policy yet).")
TRAIT_BUY = CitedRule('"|cffa548fc[\uc544\uc774\ud15c \uad6c\ub9e4]|r |cff1e90ff\ud2b9\uc131\ud3ec\uc778\ud2b8 1|r \ud68d\ub4dd"', "h0AL (15000g at h08C) gives 1 trait point (FOOD_USED); not used by policy yet.")
RUN10 = ["HANGBEOP_GATE","HANGBEOP_CHOOSE","HANGBEOP_SYNC","WILDCARD_GRANT","WILDCARD_SPECIAL","WILDCARD_CLONE","SELECT_WISP","TRAIT_BUY"]


# --- RUN11: gold/lumber -> power sinks (h069, h06D), trait/out (cited, out not modeled) ---
ABSALOM_REG = CitedRule("call Kdt(14,$68303639,Qxt)", "h069 (500g+1 lumber, utra of h062/h08C) handled by Qxt.")
ABSALOM_FN = CitedRule("set Qxt=function mnF", "Qxt = mnF.")
ABSALOM_ROLL = CitedRule("set CE[hnF]=CE[hnF]+1\nif Mto(1,$64)<=55 then", "mnF: 55% fail.")
ABSALOM_FAIL = CitedRule("set bj_lastCreatedUnit=CreateUnit(Player(hnF),$68303048,inF,cnF,bj_UNIT_FACING)", "fail -> h00H 좀비 consolation.")
ABSALOM_WIN = CitedRule("set bj_lastCreatedUnit=CreateUnit(Player(hnF),$68303130,inF,cnF,bj_UNIT_FACING)", "success -> h010 압살롬.")
HIGHU_REG = CitedRule("call Kdt(14,$68303644,Ixt)", "h06D (2000g+4 lumber) handled by Ixt.")
HIGHU_FN = CitedRule("set Ixt=function YnF", "Ixt = YnF.")
HIGHU_FAILROLL = CitedRule("set EE[GnF]=EE[GnF]+1\nif Mto(1,$64)<=30 then", "YnF: 30% fail.")
HIGHU_FAIL = CitedRule("set bj_lastCreatedUnit=CreateUnit(Player(GnF),$68303647,rnF,RnF,bj_UNIT_FACING)", "fail -> h06G 행운의 토큰 (no attack; modeled as nothing).")
HIGHU_RAYLEIGH = CitedRule("if pv[GnF]!=1 and Mto(1,$64)<=4 then", "4% h05X unless pv==1.")
HIGHU_XN = CitedRule("set XnF=50", "EU vs CU split 50/50 (0 if pv==1).")
HIGHU_EU = CitedRule("set bj_lastCreatedUnit=PlaceRandomUnit(EU,Player(GnF),rnF,RnF,bj_UNIT_FACING)", "-> EU (특별) pool.")
HIGHU_CU = CitedRule("set bj_lastCreatedUnit=PlaceRandomUnit(CU,Player(GnF),rnF,RnF,bj_UNIT_FACING)", "-> CU (희귀) pool.")
HIGHU_EXCHANGE_BAN = CitedRule("set pv[hPo]=3\ncall SetPlayerTechMaxAllowed(Player(hPo),$68303644,0)", "환전소 항법 disables h06D (policy does not pick it).")
TRAIT_REG = CitedRule("call Kdt(13,$6830414c,fst)", "h0AL sold -> fst.")
TRAIT_FN = CitedRule("set fst=function VMt", "fst = VMt (+1 FOOD_USED).")
OUT_REG = CitedRule("call Kdt(12,$41313134,A8)", "A114 cast -> A8.")
OUT_FN = CitedRule("set A8=function out", "A8 = out.")
OUT_LEGEND = CitedRule("if GetUnitAbilityLevel(GetSpellTargetUnit(),$41393132)<=0 then", "out: target must be 전설 (A912); own or Player(7) unit.")
OUT_SPEND = CitedRule("call SetPlayerState(GetTriggerPlayer(),PLAYER_STATE_RESOURCE_FOOD_USED,GetPlayerState(GetTriggerPlayer(),PLAYER_STATE_RESOURCE_FOOD_USED)-1)", "out spends 1 trait point then TriggerExecute(Zt) (W8 action not decoded -> not modeled).")
RUN11 = ["ABSALOM_REG","ABSALOM_FN","ABSALOM_ROLL","ABSALOM_FAIL","ABSALOM_WIN","HIGHU_REG","HIGHU_FN","HIGHU_FAILROLL","HIGHU_FAIL","HIGHU_RAYLEIGH","HIGHU_XN","HIGHU_EU","HIGHU_CU","HIGHU_EXCHANGE_BAN","TRAIT_REG","TRAIT_FN","OUT_REG","OUT_FN","OUT_LEGEND","OUT_SPEND"]


# --- RUN12: out decode, lumber sources (cited; some not modeled), spell-damage armor rule ---
OUT_ZT = CitedRule("call TriggerAddAction(Zt,W8)", "out -> TriggerExecute(Zt) -> W8.")
OUT_W8 = CitedRule("set W8=function Fut", "W8 = Fut (미러미러열매 복사).")
OUT_COPY = CitedRule("call BBF(as,2,CreateUnitAtLoc(GetOwningPlayer(LoadUnitHandle(KR,0,as*$1f4)),GetUnitTypeId(LoadUnitHandle(KR,0,as*$1f4+1)),LoadLocationHandle(ZR,0,as*$1f4),bj_UNIT_FACING))", "Fut stage 2: caster owner gets a unit of the target's type.")
OUT_REMOVE = CitedRule("call tso(LoadUnitHandle(KR,0,as*$1f4))", "caster (h08S) is removed (tso = hide+kill).")
OUT_OWNER = CitedRule("if GetOwningPlayer(GetSpellTargetUnit())!=Player(7) and GetOwningPlayer(GetSpellTargetUnit())!=GetTriggerPlayer() then", "target: own or Player(7) recipe-board unit.")
SELL_UNCOMMON = CitedRule("안흔함 유닛을 판매하여 |cff7ad823목재 1개|r 획득!", "s9F (A0B8 on 안흔함): Mto(1,$64)<=50 -> yEt 1 (:69315/:69317), then an independent Mto(1,$64)<=20 -> lumber (:69321) that runs on BOTH outcomes. Modelled as sell:uncommon:<uid>; the earlier NOT-modeled note is superseded - the grant is implemented. Whether to spend a copy on the sale is the player's decision, exposed as a policy action; no built-in policy decides it.")
SELL_SHIP = CitedRule("해적선 유닛을 판매하여 |cffff8200선택위습 1개|r 및 |cff7ad823목재 1개|r 획득!", "w5o: ship sale -> 1 select wisp + 1 lumber; NOT modeled.")
OTAMA_LUMBER = CitedRule("call SetPlayerState(Player(tbo),PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(Player(tbo),PLAYER_STATE_RESOURCE_LUMBER)+16)", "Fbo: h05P 오타마 A0LQ on own unit -> +16 lumber (once); NOT modeled.")
CREEP1 = CitedRule("|cffff00001단계 크립|r을 사냥하여 모든 플레이어에게 |cffffd7001000 골드|r 와 |cff7ad8231 목재|r를 지급합니다.", "vDt: n00E (360000 HP, armor 27) -> 1000g+1 lumber, spawns n00F; NOT modeled (army leaves line).")
CREEP2 = CitedRule("|cffff00002단계 크립|r을 사냥하여 |cff7ad8237 목재|r 획득!", "EDt: n00F (1,000,000 HP, armor 125) -> 7 lumber or ship+2; NOT modeled.")
DMG_AVO = CitedRule("call UnitDamageTarget(eVo,TVo,lVo,true,false,wVo,DVo,WEAPON_TYPE_WHOKNOWS)", "aVo passes the handler's attacktype/damagetype; E9 reads them per proc.")
RUN12 = ["OUT_ZT","OUT_W8","OUT_COPY","OUT_REMOVE","OUT_OWNER","SELL_UNCOMMON","SELL_SHIP","OTAMA_LUMBER","CREEP1","CREEP2","DMG_AVO"]


# --- RUN13: ship sale -> select wisp, e018 choose uv[1..9], 오타마 lumber ---
SHIP_SALE_REG = CitedRule("call Kdt(12,$41304242,rWt)", "A0BB (ship sell) -> rWt.")
SHIP_SALE_FN = CitedRule("set rWt=function w5o", "rWt = w5o.")
SHIP_SALE_WISP = CitedRule("call XEt(Player(K5o),1)", "w5o: +1 select wisp (XEt creates e018).")
SHIP_SALE_WOOD = CitedRule("call SetPlayerState(y5o,PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(y5o,PLAYER_STATE_RESOURCE_LUMBER)+1)", "w5o: +1 lumber.")
XET_E018 = CitedRule("call DUt(mEt,$65303138,GEt,rEt,REt,bj_UNIT_FACING)", "XEt spawns GEt e018 select wisps.")
SELECT_UV1 = CitedRule("call aPt(OKt,uv[1])", "CKt (region Ki): e018 -> uv[1]; sibling handlers cover uv[1..9] (all 9 commons choosable).")
OTAMA_REG = CitedRule("call Kdt(12,$41304c51,NFt)", "A0LQ -> NFt.")
OTAMA_FN = CitedRule("set NFt=function Fbo", "NFt = Fbo.")
OTAMA_OWN = CitedRule("if GetOwningPlayer(GetSpellTargetUnit())==Player(tbo) then", "Fbo: target own unit -> +16 lumber, A0LQ removed (once).")
RUN13 = ["SHIP_SALE_REG","SHIP_SALE_FN","SHIP_SALE_WISP","SHIP_SALE_WOOD","XET_E018","SELECT_UV1","OTAMA_REG","OTAMA_FN","OTAMA_OWN","OTAMA_LUMBER"]


# --- RUN14: story chain (stories 1-3), dwt trait->select wisp, reroll (cited, not modeled) ---
STORY_START = CitedRule("call TriggerEvaluate(LoadTriggerHandle(RF,11,0))", "r7F (oQ, evaluated at A5t game setup) spawns story 1.")
STORY_SOLO = CitedRule("elseif m7F==1 then\ncall SetPlayerTechResearched(Player(5),$5230324b,1)\ncall SetPlayerTechResearched(Player(5),$52303252,1)\ncall SetPlayerTechResearched(Player(5),$52303231,1)", "solo: R02K/R02R/R021 (rhpo -5/-10/-25%) on story units.")
STORY1_SPAWN = CitedRule("local unit R7F=CreateUnit(Player(5),$6e303030,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)", "story 1 n000 로그타운 at Oc.")
STORY1_REWARD = CitedRule("call SetPlayerState(P7F,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(P7F,PLAYER_STATE_RESOURCE_GOLD)+$b4)\ncall XEt(Player(U7F),3)", "180g + 3 select wisps.")
STORY1_MVP = CitedRule("call CuF(Player(TY),$1f4)\ncall yEt(Player(TY),1)", "MVP: +500g, +1 random wisp.")
STORY1_NEXT = CitedRule("set WS[0]=aY\ncall L7F()\ncall TriggerEvaluate(qF)\ncall TriggerEvaluate(LoadTriggerHandle(RF,11,1))", "completion -> next story.")
STORY2_LINK = CitedRule("call IcF(1,HNt)", "index 1 -> HNt.")
STORY2_SPAWN = CitedRule("local unit x1F=CreateUnit(Player(5),$6e303032,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)", "story 2 n002 알라바스타.")
STORY2_REWARD = CitedRule("call SetPlayerState(I1F,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(I1F,PLAYER_STATE_RESOURCE_GOLD)+$320)\ncall XEt(Player(f7F),3)", "800g + 3 select wisps.")
STORY2_MVP = CitedRule("call CuF(Player(dY),$5dc)\ncall yEt(Player(dY),1)", "MVP +1500g +1 random wisp.")
STORY3_SPAWN = CitedRule("local unit Y1F=CreateUnit(Player(5),$6e303033,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)", "story 3 n003 하늘섬.")
STORY3_REWARD = CitedRule("call SetPlayerState(Z1F,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(Z1F,PLAYER_STATE_RESOURCE_GOLD)+$3e8)\ncall XEt(Player(G1F),4)", "1000g + 4 select wisps (+2 e017 via mUt, not modeled).")
STORY3_MVP = CitedRule("call CuF(Player(WM),$9c4)\ncall yEt(Player(WM),1)", "MVP +2500g +1 random wisp.")
DWT_REG = CitedRule("call Kdt(12,$41303832,Oxt)", "A082 (on 도움소 h08A) -> Oxt.")
DWT_FN = CitedRule("set Oxt=function dwt", "Oxt = dwt.")
DWT_XET = CitedRule("call XEt(Player(Bwt),1)", "dwt: 1 trait point -> 1 select wisp.")
REROLL_COUNT = CitedRule("set Cv[Aoo]=2", "A0YE reroll: 2 uses per player.")
REROLL_RANGE = CitedRule("set wCF=Mto(0,41)", "reroll draws oO[0..41]; h05X is oO[42] -> reroll can never give h05X (not modeled).")
RUN14 = ["STORY_START","STORY_SOLO","STORY1_SPAWN","STORY1_REWARD","STORY1_MVP","STORY1_NEXT","STORY2_LINK","STORY2_SPAWN","STORY2_REWARD","STORY2_MVP","STORY3_SPAWN","STORY3_REWARD","STORY3_MVP","DWT_REG","DWT_FN","DWT_XET","REROLL_COUNT","REROLL_RANGE"]


# --- RUN15: stories 4-6 rewards, e016/e017 pools, 항법 alternatives ---
STORY4_SPAWN = CitedRule("local unit O5F=CreateUnit(Player(5),$6e303034,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)", "story 4 n004 워터세븐.")
STORY4_GOLD = CitedRule("call SetPlayerState(A5F,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(A5F,PLAYER_STATE_RESOURCE_GOLD)+$7d0)", "story4: 2000g.")
STORY4_WOOD = CitedRule("call SetPlayerState(A5F,PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(A5F,PLAYER_STATE_RESOURCE_LUMBER)+1)", "story4: +1 lumber.")
STORY4_UNITS = CitedRule("call mUt(Player(I5F),1)\nset A5F=Player(I5F)\nset Q5F=GetRectCenterX(Qc)\nset p5F=GetRectCenterY(Qc)\ncall DUt(A5F,$65303136,2,Q5F,p5F,bj_UNIT_FACING)", "story4: 1 e017 + 2 e016.")
STORY4_MVP = CitedRule("call CuF(Player(hM),$bb8)\ncall yEt(Player(hM),1)", "story4 MVP: +3000g +1 random wisp.")
STORY5_SPAWN = CitedRule("local unit B5F=CreateUnit(Player(5),$6e303035,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)", "story 5 n005 스릴러바크.")
STORY5_GOLD = CitedRule("call SetPlayerState(Z5F,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(Z5F,PLAYER_STATE_RESOURCE_GOLD)+$bb8)", "story5: 3000g.")
STORY5_UNITS = CitedRule("call mUt(Player(g5F),2)\nset Z5F=Player(g5F)\nset Y5F=GetRectCenterX(Qc)\nset M5F=GetRectCenterY(Qc)\ncall DUt(Z5F,$65303136,2,Y5F,M5F,bj_UNIT_FACING)", "story5: 2 e017 + 2 e016.")
STORY5_MVP = CitedRule("call CuF(Player(YM),$1388)\ncall yEt(Player(YM),1)", "story5 MVP: +5000g +1 random wisp.")
STORY6_SPAWN = CitedRule("local unit g9Q=CreateUnit(Player(5),$6e303036,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)", "story 6 n006 샤봉디제도.")
STORY6_GOLD = CitedRule("call SetPlayerState(C9Q,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(C9Q,PLAYER_STATE_RESOURCE_GOLD)+$fa0)", "story6: 4000g.")
STORY6_WOOD = CitedRule("call SetPlayerState(C9Q,PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(C9Q,PLAYER_STATE_RESOURCE_LUMBER)+3)", "story6: +3 lumber.")
STORY6_UNITS = CitedRule("call mUt(Player(n9Q),2)\nset C9Q=Player(n9Q)\nset E9Q=GetRectCenterX(Qc)\nset U9Q=GetRectCenterY(Qc)\ncall DUt(C9Q,$65303136,3,E9Q,U9Q,bj_UNIT_FACING)", "story6: 2 e017 + 3 e016.")
STORY6_MVP = CitedRule("call XEt(Player(BM),1)", "story6 MVP: +1 select wisp (no CuF).")
E016_POOL = CitedRule("set bj_lastCreatedUnit=PlaceRandomUnit(oS,Player(lxF),axF,VxF,bj_UNIT_FACING)", "e016 특별위습 -> random from oS (not choosable).")
E017_POOL = CitedRule("set bj_lastCreatedUnit=PlaceRandomUnit(KE,Player(ljF),ajF,VjF,bj_UNIT_FACING)", "e017 안흔함위습 -> random from KE (=TO commons-tier 안흔함).")
HANGBEOP_ILSEOK = CitedRule("set Fv[EPo]=\"일석이조\"", "UPo SPo==1: 일석이조 (retro yEt from counters); not selected by policy.")
HANGBEOP_TRAITENG = CitedRule("set Fv[EPo]=\"특성공학\"", "UPo SPo==3: +1 trait, disables A082; worse than 긴급소집 on 32-seed (18 vs 22).")
RUN15 = ["STORY4_SPAWN","STORY4_GOLD","STORY4_WOOD","STORY4_UNITS","STORY4_MVP","STORY5_SPAWN","STORY5_GOLD","STORY5_UNITS","STORY5_MVP","STORY6_SPAWN","STORY6_GOLD","STORY6_WOOD","STORY6_UNITS","STORY6_MVP","E016_POOL","E017_POOL","HANGBEOP_ILSEOK","HANGBEOP_TRAITENG"]

#

# --- RUN16: single 항법 latch; no second late 항법 ---
NAVI_TREES = CitedRule(
    "call AcF(\"NAVI_1IDX\",Dxt)\ncall AcF(\"NAVI_2IDX\",lxt)\ncall AcF(\"NAVI_3IDX\",axt)\ncall AcF(\"NAVI_4IDX\",Vxt)\ncall AcF(\"NAVI_5IDX\",Hxt)",
    "five NAVI sync channels (연합/other trees).",
)
NAVI_LATCH = CitedRule(
    "if DW[VPo]then\nreturn\nendif\nset DW[VPo]=true\ncall UPo(aPo,VPo)",
    "HPo NAVI_1: DW latch => only one 항법; no second late pick.",
)
RUN16 = ["NAVI_TREES", "NAVI_LATCH"]
