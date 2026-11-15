"""Easy-episode simulator v4 (solo player 0). Map-cited mechanics; remaining non-map
items are listed in ASSUMPTIONS / ENGINE_DEFAULTS / POLICY and written to every eval log."""
from __future__ import annotations

import math
import random
import struct
from dataclasses import dataclass, field

from ordr.skills import expected_proc_dps, skills, proc_amount, proc_combat_damage, proc_area_damage
from ordr.combat import (A11S_ITEM_GROWTH, A11S_UNIT_GROWTH, STARTING_A11S_LEVEL, a11s_recipe_delta,
                         damage_scale, effective_a11s_level)
from ordr.fidelity import FidelityConfig
from ordr.unit_state import attacker_skill
from ordr import upgrades as UP
from ordr.data_skills import expected_mult, multi_targets, unit_data_skills
from ordr.fusion import IFCT_LV_STEP, charge_need, ifct_rows, needs, parse_recipes, usable
from ordr.objects import UNPACK, read_boss_unit_ids, read_round_unit_ids, read_unit_fields
from ordr.rules import LATE_ROUND, STARTING_DEATHS, UCZ_SNAPSHOT_DK, CitedRule, Difficulty, round_seconds, unit_count_limit, unit_count_zero_map

# player-0 loop (enter-region chain Dc->lc->ac->Vc->Dc, rect centers)
DC = (-4960.0, 5632.0); LC = (-4992.0, 3456.0); AC = (-2560.0, 3456.0); VC = (-2560.0, 5632.0)
LOOP = [DC, LC, AC, VC, DC]
PO = ["h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006"]  # set po[0..8]
UV = ["h003", "h002", "h001", "h007", "h004", "h008", "h005", "h009", "h006"]  # set uv[1..9]
EVOLUTION_TABLE = ['h00M', 'h00A', 'h00O', 'h00C', 'h00D', 'h00I', 'h00N', 'h00E', 'h00G', 'h00J', 'h00K', 'h00L', 'h00F']  # tO[0..12] :13440
EVOLUTION_EXP_TARGET = 140      # ddt :49385 if JQ[Vdt]==$8c
EVOLUTION_TAG_ABILITY = 0x41393031  # ddt :49373 GetUnitAbilityLevel(unit, $41393031) 'A9A1'
EVOLUTION_FADE_STEPS = 100     # adt :35822 ig reaches $64 before the unit is replaced
Q004_REWARD = 'e017'           # OLo :22507 GetObjectName($65303137) = 안흔함위습 (w3u unit)
Q006_REWARD = 'e019'           # vso :74365 GetObjectName($65303139) = 희귀위습 (w3u unit)
Q005_ABILITY = 0x41303943      # sXo :69795 FXo -> ability 'A09C' level +1 on wW[p]
WILDCARD_CHARGES_PER_LEVEL = 1  # :69775 +1 per grant; :26753 spends one charge per duplication

WILDCARD_SPECIAL_TAG = 0x41304241  # :26736 'A0BA' marks an eligible 'special' unit
WILDCARD_SPECIAL_UNITS = ('h01C', 'h015')  # :26737-:26738 additional eligible rawcodes
Q014_TIER = 4                  # IVo :16048 Ev[p]>=4
Q014_ROYAL_LOADERS = 2         # "기록지침 :: [로얄로더] 2개 획득" (:16053)
Q014_ABILITY = 0x41305830      # oVo :16038 mkF(wW[p],'A0C0'); SetUnitAbilityLevel(...,2)
Q014_ABILITY_LEVEL = 2
Q015_TIER = 3                  # UjF :30406 Ev[p]>=3
Q015_TRAITS = 1                # "보상 : 특성포인트 1개 획득" (:30411)
Q007_TIER = 4                  # SGo :27392 Xv[p]>=4 (one per story stage cleared)
Q007_E018 = 1                  # ""+GetObjectName($65303138)+" 1개 획득" (:27397)
TO = ["h00M", "h00A", "h00O", "h00C", "h00D", "h00I", "h00N", "h00E", "h00G", "h00J", "h00K", "h00L", "h00F"]
SHIP = "h060"
GAMBLE_ITEM = "h06C"  # Zyt: the 1-in-10000 e0IX special is GetObjectName($68303630)=h06C (유닛도박), and
# only a non-h06C result receives the A032/A54J ability, which is why the map tests gyt!=$68303630.
START_GOLD = 50 + 10  # STARTING_GOLD_GRANT + SOLO_GOLD (solo: one active player)
START_CHCT = 2  # `set Kp[Aoo]=2` (:57273): 변화가능 횟수 charges the player holds from game start. Cxo (:8803)
# rejects a CHCT requirement when `Kp[nxo] < wj`; oNo (:62878) spends it with `set Kp[tNo]=Kp[tNo]-fxo`.
SUPPLY_COST, SUPPLY_REFUND, SUPPLY_STOCK = 100, 30, 2
SPAWN_TICK = 0.5
CHECK_DELAY = 0.5   # model slack for the measured spawn window (SPAWN_TICK*(spawns+1)+CHECK_DELAY), not a
# map value: the source ends spawning immediately (Tk==0 -> PauseTimer, lk-1, TriggerEvaluate(nQ) at
# :58279-:58281). It no longer gates the unit-count cap: n0o runs every 0.5s all round (RoundCombat._tick).
BOSS_HP_MULT = 1.0 - 0.15   # R00B rhpo gba1 -0.15, only on units listing R00B in upgr
ROUND_WISPS = 2             # T0o: Dk>1 and Dk<=50 -> yEt(Player(p),2)
GAMBLE_GOLD, GAMBLE_WOOD = 200, 1   # h06B ugol 200 ulum 1 (usma 99)
CHEAP_COST, CHEAP_RESTOCK = 10, 11.0  # h06F ugol 10 usrg 11
HIGH_COST, HIGH_STOCK, HIGH_RESTOCK, HIGH_CAP = 500, 7, 9.0, 35000  # H0AZ ugol 500 usma 7 usrg 9; Loo cap $88b8
RARE_COST = 5000             # H0B0 ugol 5000 usma 1, sold by h08C after H0AZ graduation
MID_GOLD, MID_WOOD = 1000, 2 # h06C ugol 1000 ulum 2
WOOD_BUY_COST, WOOD_BUY_STOCK = 10000, 5  # h0AK ugol 10000; Loo: w[p]=w[p]+5 then AddUnitToStock(Vs,h0AK,w[p],7)
LUMBER_FROM = 3   # POLICY: from this round every round wisp goes to lcF (tunable)

# --- Income the DEFAULT configuration does not pay (documented gap, not a to-do) ---------------------------
# The modelled income is: start gold (economy.STARTING_GOLD_GRANT + SOLO_GOLD), kill gold (rules.KILL_GOLD_FORMULA
# 1+2*floor(r/5)+3*floor(r/6)-floor(r/10) at :63868), round wisps (T0o + L0o, i.e. ROUND_WISPS above), boss kill
# rewards (BOSS_REWARD), story payouts when the story track is on, and voluntary shop/gamble proceeds. It is NOT the
# map's total income. The seven sources below are real and cited, and each is absent from a default run - four because
# FidelityConfig gates them off, one because no controller issues the action, two because no code exists at all. Do
# not add them to a baseline measurement silently: turning any of them on changes every number in FIDELITY_STATUS.
#
# status values: 'gated-off'  = handler is coded but unreachable under the default FidelityConfig;
#                'unreachable' = reachable in principle, but no shipped controller picks it;
#                'absent'     = no simulator code at all.
INCOME_NOT_IN_DEFAULT = (
    dict(name='정의의 문 파괴 도전과제', handler='CVt :8462-:8495', cite=':8491',
         amount='20,000 gold per active player (+ 2 e018 select wisps :8490)',
         status='gated-off',
         why="coded as hidden reward 'door' (env._hidden_reward); gated by FidelityConfig.hidden_track, "
             "default 'off' (fidelity.py:19)"),
    dict(name='황금 종 도전과제', handler='rmt :68744-:68772 -> mmt :68716-68743', cite=':68725',
         amount='3,000 gold per active player (+ 1 e0IX random wisp at :68724)',
         status='gated-off',
         why="coded as hidden reward 'bell' (env._hidden_reward pays 3000 gold + 1 select wisp); gated by "
             "FidelityConfig.hidden_track, default 'off' (fidelity.py:19)"),
    dict(name='3단계 크립 사냥', handler='JDt :16766-:16772', cite=':16769',
         amount='5,000 gold + 1 lumber, paid to the player whose unit lands the kill',
         status='gated-off',
         why="coded as hidden reward 'creep3' (env._hidden_reward); gated by FidelityConfig.hidden_track, "
             "default 'off'; the creep itself is air-only in the map"),
    dict(name='콤푸 환전 (Vio)', handler='Vio :31529-:31555', cite=':31545',
         amount='5,000 gold on an Mto(1,10) >= 6 roll (6/10), 1 콤푸 charge per roll',
         status='unreachable',
         why="modelled (env._exchange 'A0CI': v>=6 -> +5000 gold); needs heritage 환전소 (navi:PPo:3) and an "
             "exchange action, and the teacher/learner controllers never issue one"),
    dict(name='클리크 제압', handler='ugo :72115-:72124', cite=':72122 (CuF :7567)',
         amount='3,000 gold + 4 lumber',
         status='absent',
         why='no simulator code; not a hidden-quest reward and not a controller action'),
    dict(name='모리아 처치', handler='Mgo :20712-:20723', cite=':20719 (CuF :7567)',
         amount='3,000 gold + 3 lumber + 1 e016',
         status='absent',
         why='no simulator code; not a hidden-quest reward and not a controller action'),
    dict(name='스토리 14단계 보상', handler='ordr/story_rewards.py STAGES (n000..n009)', cite='story_rewards.py',
         amount='88,980 gold total (76,480 all-player + 12,500 MVP) + 32 lumber across the 14 stages',
         status='gated-off',
         why="fully coded in story_rewards.py; gated by FidelityConfig.story_track, default 'off' "
             "(fidelity.py:17), which env turns into story_enabled=False (env.py:121)"),
)

# One-off gold in the rows above, i.e. gold a default-configuration run never sees:
# 20,000 + 3,000 + 5,000 + 3,000 + 3,000 + 88,980 = 122,980 gold (plus 5,000 per 콤푸 roll, unbounded by policy).
# The modelled income is therefore NOT the map's income: a normal run pays ~100 round wisps + kill gold + boss
# rewards and stops there. Any single "map income" figure quoted for this simulator (5,796 included) is a
# modelled subtotal, never the map's total.
INCOME_NOT_IN_DEFAULT_GOLD = 20000 + 3000 + 5000 + 3000 + 3000 + 88980  # = 122,980


def read_pool(name: str) -> list:
    import re
    text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
    return [bytes.fromhex(h).decode() for h in re.findall(r"call UnitPoolAddUnitType\(" + name + r",\$(\w{8}),1\.\)", text)]


_POOLS: dict = {}


def pool(name: str) -> list:
    if name not in _POOLS:
        _POOLS[name] = read_pool(name)
    return _POOLS[name]

PENDING_FIDELITY = (
    "(resolved 2026-11-08) Oc story rect travel IS implemented: portals.story_route builds the story_pad_to_oc leg and "
    "story_engage_seconds charges it; the earlier 'A24 travel to Oc NOT implemented' note was stale",
    "Story/armor uncertainty tracks and seed protocol implemented; pathing, full WC3 damage semantics, step API unresolved",
    "Skill support fix (2026-11-06): h03A/fHo no longer fabricated as chance=1.0; see A16 fail-closed",
    (
        "AWAITING USER (2026-11-06): hard Lp==3 boss HP. The map text says '\ubaa8\ub4e0 \uc801\ub4e4\uc758 \uccb4\ub825\uc774 \uc99d\uac00\ud558\uba70 "
        "\ubcf4\uc2a4 \uc720\ub2db\ub4e4\uc758 \uccb4\ub825\uc774 40% \uc99d\uac00\ud569\ub2c8\ub2e4' (line 5031) - a boss-specific +40%. No JASS "
        "SetUnitMaxLife/#41 tech applies it separately, so the current model applies only the granted rhpo techs "
        "(R00K/R00O on the boss upgr list) giving x3.000 on o01V/o01W/o01X. Whether the +40% is an additional "
        "multiplier (x4.2) or is the R00K tech's own description is unresolved; asked the user, no answer yet."
    ),
)

ASSUMPTIONS = (
    "A1' POLICY: all player units are moved to rect lc center (corner of the cited loop) and hold there. "
    "MEASURED COST (2026-11-08): the cited lane perimeter is 9184 and the longest army range is ~1150, so stationing at ONE corner lets the "
    "army reach only 25.1% of the loop (13.7% at range 625). Supported alternative: ctx.station_of splits the army across the four cited "
    "SEGS corner centres, giving 97.5% coverage at range 1150; measured on hard that lowers the peak line 337 -> 257 and restores the death "
    "budget. Default remains single-corner so existing certifications stay reproducible; see FIDELITY_STATUS for the comparison.",
    "A3' target = nearest line unit in range (WC3 acquisition, not map); hits are instant (missile travel ignored)",
    "A7 per-round Player(6) upgrades beyond the easy branch (R024/R00J/R00S/R00A...) not applied on easy (only set in other Lp branches / events)",
    "A8 partial skills: selected w3a bash/crit/auras via A20 and supported OcF via A16 only; other abilities/effects unmodeled. No rigorous performance lower bound; 조합 only UNIT/GOLD/WOOD/CHCT recipes (222/267 usable; 143 also carry an ingredient caster)",
    "A9 missing ua1d/ua1s in w3u use WC3 base defaults 1/1 (base-unit SLK not in unpack)",
    "A10 (resolved) spawn timer Kk is started by T0o at round start (ROUND_TIMER cite)",
    "A11 h06F has no usma in w3u (engine default); modeled as 1 in stock, +1 every usrg=11s",
    "A18 upgrades: ratx (attack damage) only; bonus at level L = gba + gmo*(L-1) (WC3 upgrade semantics); other effect slots (e.g. Rugf default gef1 not overridden in map) not modeled; research is instant (gtib 0) and bought at round start",
    "A19 boss kill rewards (600/1500/2500/4000/4500 gold, 2/2/3/4/4 lumber, R00H at r20) credited when the boss dies on our line; A901 owner check assumed satisfied",
    "A20 w3a-native Bash (AHbh Hbh1 chance%, Hbh2 multiplier, Hbh3 flat) / Crit (AOcr) per attack, enemy armor auras (AHad Had1<0, atar enemies, aare radius) centred on our corner; distinct aura ids stack, same id once; abilities whose fields are base defaults (absent from map) skipped",
    "A21 boss rounds: units chase the boss at w3u umvs and attack in range (player micro); other rounds stay at the corner",
    "A22 easy line-unit -15% HP (text only) not applied: no Player(6) tech for it found; only R00B on bosses",
    "A23 항법 at r20 start: 연합세력 긴급소집 chosen (HPo/NAVI_1IDX); 3 A09C wildcards each clone the best owned 특별 unit (RcF); Player(7) recipe-board targets not used by the compat heuristic (Hv board, USF :29747; exposed only as wildcard_board:<raw>)",
    "A16 triggered attack skills (OcF): FAIL-CLOSED allowlist — only handlers whose first executable gate is a sole Mto(1,$64|$3e8)<=N with no mana/conditional equality gate are supported; chance never defaults to 1.0 when missing/complex. Unsupported handlers (e.g. h03A/fHo mana==115) are excluded from skills()/score/combat; resulting skill coverage is PARTIAL (excluded damage unknown, not true zero; not a rigorous performance bound). Supported example: h012/fxF chance=0.16. Damage/radius still extracted for provenance; unsupported_count() reports coverage. Secondary effects ignored; w3a-native bash/crit via A20",
    "A17 KING/UBAN recipe checks pass (no 항법 vv[p], no ban entries in tables a/l on easy without 변질 mode)",
    "A15 w[p] (h0AK stock) assumed 0 before graduation, so 5 after (Loo adds 5)",
    "A14 shop stock start: H0AZ/h06F/H0B0 begin at full stock (usma; h06F 1) and refill 1 per usrg (engine stock rules, usst not set)",
    "A13 kill-gold and wisp/fusion bookkeeping applied between ticks without build/cast time",
    "A25 weapon fields absent from war3map.w3u are SENTINELS, not inherited base-SLK values (the base SLK is not in the unpack and no Reforged-labelled source gives hrif's range): ua1r -> UA1R_MISSING=0.0 (the unit can only hit a target exactly on its station, so it effectively never fires) and ua1b -> UA1B_MISSING=0. episode.missing_weapon_fields() records every rawcode built with such a fallback; reachable defects are h011 (oS/JU/EU + recipe A01P, no ua1r) and h05P (VE/kU, no ua1b, no ua1r), pinned by tests/test_advance_engine_approx.py. This understates h011's lane damage; it is a map-data defect, not an engine residual",
)
ENGINE_DEFAULTS = (
    "E9 UNVERIFIED optimistic-e9 track: bypass armor for the historical extraction candidate tag; aVo passes attack=true/ranged=false and original attack/damage types, which does not establish engine mitigation semantics",
    "E7 chase: a unit that closes to attack range in a tick may attack that tick (v9 chase-lock bug: units trailed a moving boss just out of range)",
    "E8 shop restock timers (H0AZ/h06F) run on game time across rounds (v9 bug: round-local clock stalled H0AZ restock/graduation)",
    "E1 armor reduction 0.06*def/(1+0.06*def) (game constant; no war3mapMisc located in unpack)",
    "E2 attack type vs defense type 'normal' multiplier 1.0 (game constant)",
    "E5 research cost for next level = gglb + gglm*current_level (WC3 per-level increment); lumber glmb",
    "E6 Bash/Crit damage multiplier applies to the whole attack (dmg*mult + bonus) before armor; multiplier 0 means none",
    "E4 armor applies to a proc only when the map's own DAMAGE_TYPE_* argument is physical: aVo forwards it to UnitDamageTarget unchanged (war3map-recovered.j:4479-4483) and IHo to UnitDamagePointLoc (:5325-5329), so UNIVERSAL/MAGIC bypass armor. Map evidence it is engine-side: NORMAL+UNIVERSAL twin hits at :18251-18252, :35392-35393, :71771-71772, and xTo (:15916-15939) dividing GetEventDamage() back through the armor factor. armor_track='legacy-all-procs' restores the pre-fix all-proc model; undecoded damage types stay armor-scaled (fail-closed) and are counted in fidelity provenance",
    "E3 R00O rarm level 3 -> +0.1 armor (gba1 0.1, no gmo1)",
)
POLICY = ("all round wisps->units (WISPS_TO_LUMBER=0; lcF unused); target-directed 조합 toward the closest 전설+ recipe (protect its ingredients/leaves) then greedy 조합 scored at prospective upgrade levels; research h06Q/h06R by DPS-gain per gold; buy supply h0AX while stock; "
          "h06B when gold>=200 & lumber>=1; h06F whenever stocked & gold>=10; greedy 조합: apply any usable recipe "
          "whose result DPS exceeds the consumed ingredients' DPS, repeat until none")


def _fields():
    if not hasattr(_fields, "c"):
        _fields.c = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())
    return _fields.c


# eq=False: list.remove/index act on the exact unit object, never on an equal-looking unit with other state.
@dataclass(eq=False)


class Attacker:
    raw: str
    dmg: int
    dice: int
    sides: int
    cd: float
    rng: float
    ready: float = 0.0
    uid: int = field(default=0, compare=False)  # episode id assigned by EpisodeEnv (unit_state.assign_ids); 0 = none yet
    ability_levels: dict = field(default=None, compare=False)  # per-unit ability levels changed by traits
    removed: frozenset = field(default=None, compare=False)  # cast abilities removed from this unit
    abilities: frozenset = field(default=frozenset(), compare=False)  # script-granted (UnitAddAbility) abilities, e.g. A0YE


# Step43 unit-data sentinels. war3map.w3u is a MODIFICATION table: a weapon field absent for a new rawcode
# means "not overridden", and the base SLK that would supply the inherited value is not in the unpack, so
# make_attacker cannot know the unit's real range/damage. These constants are documented sentinels, never data:
#   UA1R_MISSING: the unit can only attack a target standing exactly on its station -> effectively never fires.
#   UA1B_MISSING: the unit's base attack deals no damage.
# Every construction that hits a sentinel is recorded in MISSING_WEAPON_FIELDS, so the defect cannot stay silent;
# tests/test_advance_engine_approx.py pins the exact rawcode set reachable from the pools/recipes.
UA1R_MISSING = 0.0
UA1B_MISSING = 0
MISSING_WEAPON_FIELDS: dict = {}


def missing_weapon_fields() -> dict:
    """raw -> weapon fields war3map.w3u never overrides, i.e. the unit was built with a sentinel fallback."""
    return dict(MISSING_WEAPON_FIELDS)


def make_attacker(raw: str) -> Attacker:
    f = _fields()[raw]
    dmg = f.get("ua1b")
    rng = f.get("ua1r")
    missing = tuple(name for name, value in (("ua1b", dmg), ("ua1r", rng)) if value is None)
    if missing:
        MISSING_WEAPON_FIELDS[raw] = missing
    return Attacker(raw, UA1B_MISSING if dmg is None else int(dmg), int(f.get("ua1d") or 1), int(f.get("ua1s") or 1),
                    float(f.get("ua1c") or 1.0), UA1R_MISSING if rng is None else float(rng))


_ROUND = {}


# Difficulty techs granted when a difficulty is chosen, read from the script's Lp branches
# (Lp == Difficulty.value) at :5003 and :5016. Most go to Player(6) (the line/boss owner), but
# R01D/R00Y on easy and R01E/R00Z on normal are researched for Player(5) instead (:5008-5009,
# :5020-5021); this table merges both players' grants because the simulator has one line owner.
#
#   :5003 Lp==1  R01D 1, R00Y 1, R00O 3, R00B 1
#   :5016 Lp==2  R01E 1, R00Z 1, R00O 3, R00N 1, R00A 1
# R01D/R00Y/R01E/R00Z were missing before 2026-11-09 and all four carry gef1=rhpo, so their absence
# understated line-unit HP on easy and normal. The higher difficulties were already transcribed in full.
# R00O is level 3 on easy/normal (not 1); every other entry here except hard+ is level 1.
LINE_TECHS = {Difficulty.EASY: {"R01D": 1, "R00Y": 1, "R00O": 3, "R00B": 1},
              Difficulty.NORMAL: {"R01E": 1, "R00Z": 1, "R00O": 3, "R00N": 1, "R00A": 1},
              Difficulty.HARD: {"R024": 1, "R00O": 2, "R00K": 1, "R00T": 1, "R00V": 2, "R00U": 2, "R00W": 2, "R00A": 5},
              Difficulty.HELL: {"R024": 2, "R00O": 1, "R00J": 7, "R00L": 1, "R00A": 10, "R00T": 2, "R00V": 5, "R00U": 5, "R00W": 7},
              Difficulty.GOD: {"R01R": 1, "R024": 3, "R00O": 1, "R00J": 10, "R00M": 1, "R00A": 14, "R00T": 3, "R00V": 6, "R00U": 7, "R00W": 8},
              Difficulty.NIGHTMARE: {"R01R": 1, "R024": 3, "R00J": 11, "R02M": 1, "R00A": 15, "R00T": 4, "R00V": 6, "R00U": 8, "R00W": 9}}
# Story deadline: round 35, read from o0o's `elseif ffo==35 then` branch (:62253, ffo=Dk=round).
# Each sub-branch keys on Lp == Difficulty.value and force-loses unless the story counter has passed:
#   :62254 Lp==3 / :62255 rv<=9   어인섬      :62266 Lp==4 / :62267 rv<=11 드레스로자
#   :62278 Lp==5 / :62279 rv<=12  홀케이크섬  :62290 Lp==6 / :62291 rv<=13 와노쿠니
# Easy/normal (Lp==1/2) have no branch. The defeat text (DisplayTimedTextToForce, "[패배] ... 35라운드") names
# the island boss per difficulty. Enforced only when the story is simulated: with story_track='off' nothing is
# cleared, so a story deadline the run never gets to attempt would be an unconditional round-35 loss.
STORY_DEADLINE = {Difficulty.HARD: 9, Difficulty.HELL: 11, Difficulty.GOD: 12, Difficulty.NIGHTMARE: 13}
WISP_GRANT = {Difficulty.HARD: 2, Difficulty.HELL: 2, Difficulty.GOD: 1, Difficulty.NIGHTMARE: 0}


def legend_pool() -> list:
    import re as _re
    text = (UNPACK / "war3map-recovered.j").read_text(encoding="utf-8", errors="replace")
    codes = _re.findall(r"UnitPoolAddUnitType\(cW,\$([0-9a-f]{8})", text)
    return [bytes.fromhex(h).decode("latin-1") for h in codes]
END_ROUND = {Difficulty.EASY: LATE_ROUND, Difficulty.NORMAL: 51, Difficulty.HARD: 66, Difficulty.HELL: 66, Difficulty.GOD: 66, Difficulty.NIGHTMARE: 66}
BOSS_TIMEOUT_DEFEAT = False
CHASE_BOSS = True  # A21 policy
# POLICY (not a map rule): share of the army detached to the story zone on story-deadline difficulties.
# Units in the detachment skip lane attacks and fight the story; 0 disables the split entirely.
STORY_SPLIT_MODE = 'dps'  # 'dps' | 'single_target' (sends non-AoE units to the story, keeps AoE on the lane)
STORY_SPLIT = 0.10  # best on a 20-seed sweep: hard median story stage 5 -> 6 and 8.9M -> 13.7M story damage
# (0.15 looked best on 12 seeds but is noise; 0.25+ regresses). See FIDELITY_STATUS.
HANGBEOP_ROUND = 20   # HPo: 항법 selectable when Dk>=20 (NAVI_1IDX sync -> UPo(choice))
HANGBEOP = "긴급소집"  # UPo SPo==2: A09C wildcard +3 charges; RcF clones an owned '특별' unit (A0BA or h01C/h015)
WILDCARD_CHARGES = 3


def is_special(raw: str) -> bool:
    return raw in ("h01C", "h015") or "A0BA" in str(_fields().get(raw, {}).get("uabi", "")).split(",")


# ---------------------------------------------------------------------------------------------
# Sell spells: one handler per unit rarity, dispatched by the ability the unit itself carries.
#
# Every sell button in the map is a cast on the unit being sold. The cast event runs gdt (:53120
# `call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))`), and init binds one handler per
# ability id (:83543-:83548). Therefore the rarity of a sale is exactly the sell ability in the unit's
# own w3u `uabi` - there is no separate rarity table in the script, and no unit carries two of these
# tags (checked over all 1408 w3u entries: 0 units match two tags).
#
#   :83543 Kdt(12,$41303947,cWt)  cWt=G5o :13251  흔함    every 3rd sale pays yEt 1 (+35% lumber)
#   :83544 Kdt(12,$41304238,PWt)  PWt=s9F :69309  안흔함  Mto(1,100)<=50 -> yEt 1; Mto(1,100)<=20 -> lumber
#   :83545 Kdt(12,$41304241,LWt)  LWt=V5o :31016  특별    yEt 1; Mto(1,100)<=35 -> lumber
#   :83546 Kdt(12,$41304239,mWt)  mWt=A9F :5312   희귀    yEt 2 + lumber 1, no roll
#   :83547 Kdt(12,$41303830,GWt)  GWt=g5o :52399  노획물  Mto(1,100)<=37 -> yEt 1 (then Mto(1,100)<=40 -> lumber)
#   :83548 Kdt(12,$41304242,rWt)  rWt=w5o :74464  해적선  XEt 1 + lumber 1 (already modelled as sell_ship)
#
# h01C/h015 are '특별' only for the RcF wildcard clone (:26741 checks the raw, not A0BA) and carry no sell
# ability, so is_special() is NOT the sell classification. Only the w3u tag is.
# ---------------------------------------------------------------------------------------------
SELL_TAGS = {
    "A09G": "common",    # :83543 G5o :13251 (recycle:<uid>)
    "A0B8": "uncommon",  # :83544 s9F :69309
    "A0BA": "special",   # :83545 V5o :31016
    "A0B9": "rare",      # :83546 A9F :5312
    "A080": "loot",      # :83547 g5o :52399
    "A0BB": "ship",      # :83548 w5o :74464
}
# yEt(...) amounts per handler: A9F `call yEt(Player(x9F),2)` :5319; V5o `call yEt(Player(D5o),1)` :31023;
# s9F `call yEt(Player(F9F),1)` :69317; g5o `call yEt(Player(r5o),1)` :52407.
SELL_WISPS = {"rare": 2, "special": 1, "uncommon": 1, "loot": 1}
# Winning roll per handler: s9F `if Mto(1,$64)<=50 then` :69315; g5o `if Mto(1,$64)<=37 then` :52405;
# V5o and A9F pay their wisps with no roll (:31023, :5319).
SELL_WISP_CHANCE = {"rare": 100, "special": 100, "uncommon": 50, "loot": 37}
# Lumber rolls: s9F `if Mto(1,$64)<=20 then` :69321; g5o `if Mto(1,$64)<=40 then` :52408;
# V5o `if Mto(1,$64)<=35 then` :31024; A9F adds 1 with no roll :5321.
SELL_LUMBER_CHANCE = {"rare": 100, "special": 35, "uncommon": 20, "loot": 40}


def sell_tag(raw: str) -> str | None:
    """Rarity of the unit's sell ability (:83543-:83548), or None when the map gives it no sell button."""
    for ability in unit_abilities(raw):
        tag = SELL_TAGS.get(ability)
        if tag is not None:
            return tag
    return None


SELL_RARITIES = ("rare", "special", "uncommon", "loot")  # the four unmodelled faucets (common/ship already exist)


def sell_value(rarity: str) -> float:
    """Expected random wisps a sale of this rarity pays: yEt amount x the handler's own chance.

    A sale consumes exactly one unit and pays this many e0IX draws, so a value >= 1 is unit-neutral or
    better and a value < 1 destroys units on average. POLICY reads this to decide whether a surplus unit
    is worth selling; the number itself is the map's (ep.SELL_WISPS / ep.SELL_WISP_CHANCE).
    """
    return SELL_WISPS[rarity] * SELL_WISP_CHANCE[rarity] / 100.0


_WISP_DPS = None


def wisp_draw_dps(levels: dict | None = None) -> float:
    """Mean planned DPS of what ONE random wisp (e0IX) becomes, over the commons it draws.

    A sale replaces a unit with `sell_value(tag)` random wisp draws, so the DPS a sale can possibly
    buy back is `sell_value(tag) * wisp_draw_dps()`. Comparing that against the sold unit's own DPS is
    the only way to tell a value-preserving sale from unit destruction, and it is derived from the
    model's own numbers rather than tuned.
    """
    global _WISP_DPS
    if _WISP_DPS is None:
        _WISP_DPS = sum(unit_dps(r, None) for r in UV) / len(UV)
    return _WISP_DPS


_INGREDIENTS = None


def recipe_ingredients() -> frozenset:
    """Raws some usable recipe consumes. A unit outside this set has no 조합 use at all."""
    global _INGREDIENTS
    if _INGREDIENTS is None:
        _INGREDIENTS = frozenset(k for _ab, un, _g, _w, _out in recipes() for k in un)
    return _INGREDIENTS


DEBUG = False


def _speed(raw: str) -> float:
    return float(_fields()[raw].get("umvs") or 0)  # Vfo: boss alive at end of a boss round -> Xlo (all difficulties)


def _tech_mods(raw: str, techs: dict) -> tuple[float, float]:
    """(hp multiplier, armor add) from Robs rhpo/rarm techs listed in the unit's upgr (level L: gba + gmo*(L-1))."""
    from ordr.upgrades import read_w3q, _s
    hp, arm = 1.0, 0.0; ups = str(_fields()[raw].get("upgr", "")).split(",")
    for tid, L in techs.items():
        if tid not in ups:
            continue
        o, f = read_w3q()[tid]
        for i in (1, 2, 3, 4):
            e = _s(f.get((f"gef{i}", 0), ""))
            if e not in ("rhpo", "rarm"):
                continue
            v = round(float(f.get((f"gba{i}", 0), 0) or 0), 6) + round(float(f.get((f"gmo{i}", 0), 0) or 0), 6) * (L - 1)  # float32 -> decimal
            if e == "rhpo":
                hp += v
            else:
                arm += v
    return hp, arm


def _tech_speed(raw: str, techs: dict) -> float:
    from ordr.upgrades import read_w3q, _s
    spd = 0.0
    ups = str(_fields()[raw].get("upgr", "")).split(",")
    for tid, L in techs.items():
        if tid not in ups or tid not in read_w3q():
            continue
        _o, f = read_w3q()[tid]
        for i in (1, 2, 3, 4):
            e = _s(f.get((f"gef{i}", 0), ""))
            if e != "rmvx":
                continue
            spd += float(f.get((f"gba{i}", 0), 0) or 0) + float(f.get((f"gmo{i}", 0), 0) or 0) * (L - 1)
    return spd


def round_spawns(r: int, difficulty: Difficulty = Difficulty.EASY) -> list[tuple[float, float, int, str]]:
    """(hp, armor, movespeed, rawcode) per spawn for round r, in the map's creation order.

    Rounds 1-50 divisible by 10 spawn the boss and nothing else: `set Tk=1` (:28070) leaves the wave loop
    in the `else` branch (:58309) unreached, so `CreateUnit(Player(6),hp[Dk],...)` (:58295) is the round's
    only unit.

    Rounds above 50 divisible by 5 are boss rounds as well (:18896 `if ModuloInteger(Dk,5)==0 and Dk>50
    then set Zk=1`). There `Zk` is spent on the round's first timer tick by the `Zk>0` branch (:52230), which
    creates one boss per living player from `hp[Dk]` (:52238), and that branch does NOT skip the wave loop
    at :52259 - it sits outside the if/elseif - so `mv[Dk]` (:52265) still spawns the round's 35 units.
    Composition is boss first (:52238) then 35 wave units (:52265), not boss-instead-of-wave.
    """
    if (r, difficulty) not in _ROUND:
        script = (UNPACK / "war3map-recovered.j").read_bytes()
        u = _fields()
        if r <= 50 and r % 10 == 0:
            raws = [read_boss_unit_ids(script)[r]]
        else:
            raws = [read_round_unit_ids(script)[r]] * 35
            if r > 50 and r % 5 == 0:
                # spawn_hit_points (:106) puts the post-50 boss FIRST, and round_unit_hp reads the boss
                # for any %10 round; keep this list's order identical so both agree on spawn ordering.
                raws.insert(0, read_boss_unit_ids(script)[r])
        out = []
        for raw in raws:
            f = u[raw]
            hm, am = _tech_mods(raw, LINE_TECHS[difficulty])
            hp = float(f["uhpm"]) * hm; arm = float(f.get("udef") or 0) + am
            out.append((hp, arm, int(float(f.get("umvs") or 300) + _tech_speed(raw, LINE_TECHS[difficulty])), raw))
        _ROUND[(r, difficulty)] = out
    return _ROUND[(r, difficulty)]


def round_units(r: int, difficulty: Difficulty = Difficulty.EASY) -> list[tuple[float, float, int]]:
    """(hp, armor, movespeed) per spawn for round r; composition is round_spawns'."""
    return [(hp, arm, sp) for hp, arm, sp, _raw in round_spawns(r, difficulty)]


def armor_mult(a: float) -> float:
    return 1.0 - (0.06 * a) / (1 + 0.06 * a) if a >= 0 else 2 - 0.94 ** (-a)


SEGS = [(LOOP[i], LOOP[i + 1], math.dist(LOOP[i], LOOP[i + 1])) for i in range(4)]
PERIM = sum(s[2] for s in SEGS)


def pos_at(s: float) -> tuple[float, float]:
    s %= PERIM
    for a, b, L in SEGS:
        if s <= L:
            t = s / L
            return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
        s -= L
    return DC


@dataclass


class EpisodeResult:
    seed: int
    win: bool
    rounds: int
    final_count: int
    deaths_left: int
    ucz_map: bool
    ucz_strict: bool
    max_count: int
    units: list = field(default_factory=list)
    gold: int = 0
    wood: int = 0
    fusions: int = 0
    procs: int = 0
    researched: int = 0
    high_made: int = 0
    high_research_gold: int = 0
    upgrades: dict = field(default_factory=dict)
    boss_timeout: bool = False
    difficulty: str = "EASY"
    extras: dict = field(default_factory=dict)


def evolution_pick_mto(roll) -> str:
    """Rqt :22067 — CreateUnit(Player, tO[Mto(0,12)], ...)."""
    return EVOLUTION_TABLE[_shared_mto(roll, 0, 12)]


def wisp_pick_mto(roll, counts: dict, picks: list, special: str = GAMBLE_ITEM) -> str:
    """Zyt :34970 — every branch draws from the shared OI through `roll.step()`.

    Mto(lo,hi) over an already-stepped OI is the engine expression from :4111; the parity test uses
    Oo+1 so open N=1 takes the single-draw branch. With ModuloInteger implemented as the engine's
    guarded remainder, OI is in [0, $7fffffff) and every draw lands inside [lo,hi].
    """
    def mto(lo, hi):
        oi = roll.step()
        return int(oi / 0x7FFFFFFF * (abs(hi - lo) + 1)) + lo

    if mto(1, 10000) <= 24:
        return special
    if (picks[0] + 1) % 2 == 0:
        g = mto(0, 8)
        r2 = mto(0, 8)
        while r2 == g:
            r2 = mto(0, 8)
        pick = PO[g] if counts.get(PO[g], 0) <= counts.get(PO[r2], 0) else PO[r2]
    else:
        g = mto(0, 8)
        pick = PO[g]
    counts[pick] = counts.get(pick, 0) + 1
    picks[0] += 1
    return pick


def wisp_pick(rng: random.Random, counts: dict, picks: list, special: str = GAMBLE_ITEM) -> str:
    # Zyt :34976 Mto(1,$2710)<=24 -> gyt=$68303630 = 'h060' (ship). Step 27: GAMBLE_ITEM='h06C' is a legacy known-wrong
    # decode kept for compat fixtures; autonomous passes special=SHIP. Parity counter Oo not advanced on this branch.
    if rng.randint(1, 10000) <= 24:
        return special
    if (picks[0] + 1) % 2 == 0:
        g = rng.randint(0, 8); r2 = rng.randint(0, 8)
        while r2 == g:
            r2 = rng.randint(0, 8)
        pick = PO[g] if counts.get(PO[g], 0) <= counts.get(PO[r2], 0) else PO[r2]
    else:
        pick = PO[rng.randint(0, 8)]
    counts[pick] = counts.get(pick, 0) + 1
    picks[0] += 1
    return pick


def _shared_mto(roll, lo, hi):
    """Mto(lo,hi) on an already-stepped OI (:4111). The range fallback is a contract check for injected

    raw rolls; on the map LCG a correct modulo keeps every draw inside [lo,hi]."""
    oi = roll.step()
    v = int(oi / 0x7FFFFFFF * (abs(hi - lo) + 1)) + lo
    return v if lo <= v <= hi else lo


def gamble_pick_mto(roll, choice, special: str = GAMBLE_ITEM):
    """dnF :49515 — PE+1 then Mto(1,$64)<=15 fail, <=2 ship, <=50 uv[Mto(1,9)], else PlaceRandomUnit.

    `choice` supplies the PlaceRandomUnit stand-in pool draw; that call is not a Mto site and stays
    outside the shared OI.
    """
    if _shared_mto(roll, 1, 100) <= 15:
        return None
    if _shared_mto(roll, 1, 100) <= 2:
        return special
    if _shared_mto(roll, 1, 100) <= 50:
        return UV[_shared_mto(roll, 1, 9) - 1]
    return choice()


def gamble_pick(rng: random.Random):
    """dnF (h06B): 15% fail, then 2% ship, then 50% uv[Mto(1,9)], else PlaceRandomUnit(UU) (A12)."""
    if rng.randint(1, 100) <= 15:
        return None
    if rng.randint(1, 100) <= 2:
        return SHIP
    if rng.randint(1, 100) <= 50:
        return UV[rng.randint(1, 9) - 1]
    return rng.choice(pool("UU"))


ABSALOM_GOLD, ABSALOM_WOOD = 500, 1   # h069 ugol 500 ulum 1 (utra of h062/h08C)
HIGHU_GOLD, HIGHU_WOOD = 2000, 4      # h06D ugol 2000 ulum 4 (utra of h062/h08C)
GAMBLE_ORDER = ("h06C", "h06D")  # POLICY v10: lumber goes to these in order
PV = 0  # 도박광 sub-항법 not chosen (pv[p] default)


TRAIT_COST = 15000  # h0AL ugol 15000 (h08C useu, after graduation) -> VMt: FOOD_USED +1
OUT_CASTER = "h08S"  # 샬롯 브륄레 (전설) has A114 -> out -> Zt -> Fut: copy target type (own or Player(7) recipe board), caster removed (tso)
USE_OUT = True


SELL_SHIPS = False  # w5o (A0BB on 해적선) CAN pay +1 select wisp (XEt -> e018) +1 lumber, but selling hurts every
# difficulty measured. easy seeds 1000-1011: sell on 39.2 turns -> 5/12 wins, mean 37.92; off -> 12/12, 41.0.
# hard: off 0/12 mean 35.0, on 0/12 mean 32.83 (32.4 sold). nightmare: off 0/12 mean 35.0, on 0/12 mean 28.33
# (27.3 sold). The sold ship is often part of the plan target, so the payout is paid for with the
# line-holding unit. Left off until a policy can sell only genuinely surplus ships.
OTAMA = "h05P"        # Fbo (A0LQ) on own unit: +16 lumber, ability removed (once per 오타마)
USE_OTAMA = True
GREEDY_FUSE_UNTIL = 4  # POLICY: stop greedy 조합 from this round (target-directed only).
# 2026-11-09 probe (autonomous + teacher, easy, seeds 1000-1011): 4 -> 6/12 wins, mean 38.33;
# 20 -> 8/12, 39.75. Not adopted: this 12-seed sample disagrees with the larger recorded sweep below
# (where 4 scores best at 13 strict wins and 8 scores 15 but collapses the plan-path tests), so the
# small experiment is a sample, not a reason to move the constant.
GREEDY_FUSE_UNTIL_LEGACY = 4  # eval path: 8 measured +2/100 on validation (61->63) but -19/100 on train (69->50),
# a net loss, so the two paths stay equal. Revisit only with a split-aware sweep.
# Measured 20-seed curve after the rare-shop fix: 4->13, 6->11, 8->15, 10->13, 12->7, 14->9, None->2 strict wins.
# 8 scores best but collapses the plan-path tests because the round-8 plan is already satisfied, so it stays a documented
# candidate rather than the default until that path is reworked.


def high_miss(have: dict) -> int:
    best = 99
    for rc in recipes():
        if any(is_high(r) for r, _ in rc[4]):
            h2 = dict(have); best = min(best, sum(_miss(k, h2, PLAN_DEPTH) for k, n in rc[1].items() for _ in range(n)))
    return best


def choose_common(army: list) -> str:
    """e018 (CKt..: uv[1..9] chosen by region) -> the common that most reduces the closest 전설+ recipe's missing leaves."""
    have: dict = {}
    for a in army:
        have[a.raw] = have.get(a.raw, 0) + 1
    def score(c):
        h = dict(have); h[c] = h.get(c, 0) + 1
        return (high_miss(h), have.get(c, 0))
    return min(UV, key=score)


# Story chain (A5t -> oQ -> r7F -> RF,11,0 spawns n000 at Oc; each completion evaluates RF,11,k+1).
# (unit, all-player gold, lumber, select wisps XEt, MVP gold CuF, MVP random wisps yEt, MVP select wisps XEt)
STORY = [
    ("n000", 180, 0, 3, 500, 1, 0, 0, 0),   # story1: 180g + 3 e018; MVP 500g + yEt 1
    ("n002", 800, 0, 3, 1500, 1, 0, 0, 0),  # story2
    ("n003", 1000, 0, 4, 2500, 1, 0, 0, 0), # story3: +4 e018 (e017 x2 via mUt not counted here — see STORY3_E017)
    ("n004", 2000, 1, 0, 3000, 1, 0, 2, 1), # story4: 2000g+1 lumber + 2 e016 + 1 e017; MVP 3000g + yEt 1
    ("n005", 3000, 1, 0, 5000, 1, 0, 2, 2), # story5: 3000g+1 lumber + 2 e016 + 2 e017; MVP 5000g + yEt 1
    ("n006", 4000, 3, 0, 0, 0, 1, 3, 2), # story6: 4000g+3 lumber + 3 e016 + 2 e017; MVP +1 e018 (no CuF)
    ("n007", 0, 0, 0, 0, 0, 0, 0, 0),  # story7  임펠다운   (stage 6, IcF 6 -> vtQ)
    ("n008", 0, 0, 0, 0, 0, 0, 0, 0),  # story8  마린포드   (stage 7, IcF 7 -> VtQ)
    ("n00A", 0, 0, 0, 0, 0, 0, 0, 0),  # story9  어인섬     (stage 8, IcF 8 -> ioQ) - hard's rv<=9 gate
    ("n001", 0, 0, 0, 0, 0, 0, 0, 0),  # story10 펑크해저드 (stage 9, IcF 9 -> Z8F)
    ("n00C", 0, 0, 0, 0, 0, 0, 0, 0),  # story11 드레스로자 (stage 10, IcF 10 -> W4F) - hell's rv<=11 gate
    ("n00D", 0, 0, 0, 0, 0, 0, 0, 0),  # story12 홀케이크섬 (stage 11, IcF 11 -> e4F) - god's rv<=12 gate
    ("n00B", 0, 0, 0, 0, 0, 0, 0, 0),  # story13 와노쿠니   (stage 12, IcF 12 -> C2F) - nightmare's rv<=13 gate
    ("n009", 0, 0, 0, 0, 0, 0, 0, 0),  # story14 에그헤드   (stage 13, IcF 13 -> d2F)
]
STORY3_E017 = 2  # story3 also grants mUt(...,2) e017 (안흔함위습) — applied with story 3 reward
STORY6_ITEM_ROLL_PCT = 5  # h9Q (story 6 reward): `if Mto(1,$64)<=5 then` -> myo(Player(n9Q),$41493030)
STORY6_ITEM_AS = 0.10  # $41493030 = AI00 -> Gvo adds A0KM; w3a Oae2=0.10 (allied attack-speed aura)


def story_payout_table(story_track, sp_mode=None) -> str:
    """Which reward table a completed story stage pays: `'STAGES'` (cited) or `'STORY'` (legacy).

    STAGES (ordr/story_rewards.py) is the source-verified table: all 14 completion handlers
    (L7F :71349, s1F :63899, u1F :17741, v5F :7581, H5F :70446, X9Q :19932, NtQ :23745, wtQ :15268,
    EoQ :38262, r8F :71427, I4F :4760, Z4F :28249, W2F :29351, a2F :65124). It is paid by the spatial
    'exclusive' mode and by story_track='cited-route', whose whole claim is the cited route; the spatial
    gate itself exists for story positioning (portal/walk/one-entity combat), not for the table choice.

    The legacy STORY tuple keeps the pre-citation 6-stage pricing for optimistic-zero-travel (the
    unverified duty model that never claimed source fidelity) and for the archived compat snapshots.
    Its stages 7-14 are all-zero rows, so that track pays nothing for them - a known, recorded gap.
    """
    if sp_mode == 'exclusive' or story_track == 'cited-route':
        return 'STAGES'
    return 'STORY'

QUEST_SPECS = {
    "Q001": (("A907",), (), 1, 0, False),   # 유닛조합(제한)  yUo: ability A907 -> e018 x1
    "Q002": (("A0QH",), (), 1, 0, False),   # 유닛조합(왜곡)  FAo: ability A0QH -> e018 x1
    "Q017": (("A909",), (), 0, 5, False),   # 유닛조합(신비)  ppo: ability A909 -> lumber 5
    "Q008": (("A07O",), (), 2, 0, True),    # 유닛조합(초월)  GWF: ability A07O + hero -> e018 x2
    "Q009": (("A905",), (), 2, 0, False),   # 유닛조합(불멸)  vAo: ability A905 -> e018 x2
    "Q010": (("A906",), (), 2, 0, False),   # 유닛조합(영원)  WHt: ability A906 -> e018 x2
    "Q003": ((), ("h067", "h08O", "H0BK"), 3, 0, False),  # 유닛조합(아이템) Kpo: type in set -> e018 x3
}
QUEST_SLOTS = 3  # dA[player*3 + slot]: three quest slots per player

HIDDEN_TARGETS = {  # cited HIDDEN_UNITS below; reachable only by air / terrain-ignoring movement
    "creep1": ("n00E", 360000.0, 27.0, "creep1", None),
    "creep2": ("n00F", 1000000.0, 125.0, "creep2", None),
    "creep3": ("n00G", 1200000.0, 150.0, "creep3", None),
    "seaking": ("o02N", 36000000.0, 141.0, "seaking", None),
    "bell": ("B005", 6500000.0, 0.0, "bell", None),
    "door": ("B004", 300000000.0, 0.0, "door", None),
    "ghosts": ("B008", 10000.0, 0.0, "ghosts", None),
    "alabasta": ("n002", 255150.0, 29.0, "alabasta", 9),
    "dressrosa": ("n00C", 140000000.0, 210.0, "dressrosa", 30),
    "admiral": ("o02Q", 33700000.0, 140.0, "admiral", None),
}
HIDDEN_UNITS = {
    "creep1": CitedRule("set PDt=CreateUnit(Player(5),$6e303045,iDt,cDt,bj_UNIT_FACING)",
                        "Hidden creep 1 unit n00E is spawned by the map."),
    "creep2": CitedRule("set pDt=CreateUnit(Player(5),$6e303046,WDt,ADt,bj_UNIT_FACING)",
                        "Hidden creep 2 unit n00F is spawned by the map."),
    "creep3": CitedRule("set SDt=CreateUnit(Player(5),$6e303047,kDt,nDt,bj_UNIT_FACING)",
                        "Hidden creep 3 unit n00G is spawned by the map."),
    "seaking": CitedRule("set tC=CreateUnit(Player(5),$6f30324e,GetRectCenterX(tc),GetRectCenterY(tc),315.)",
                         "Sea king unit o02N is spawned by the map."),
    "bell": CitedRule("set rh=CreateDestructable($42303035,-9152.,-10432.,60.000,1.000,0)",
                      "Golden bell destructable B005 is created by the map."),
    "door": CitedRule("set Gh=CreateDestructable($42303034,9536.,-704.,180.000,1.300,0)",
                      "Justice door destructable B004 is created by the map."),
    "ghosts": CitedRule("set Rh=CreateDestructableZ($42303038,9280.,6528.,172.8,60.000,1.000,0)",
                        "Ghost ship destructable B008 is created by the map."),
    "admiral": CitedRule("call JcF($6f303251,tT)",
                         "Admiral unit o02Q is created through the JcF reward path."),
    "alabasta": CitedRule("local unit x1F=CreateUnit(Player(5),$6e303032,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)",
                          "Alabasta story target n002 is spawned at the Oc rect centre."),
    "dressrosa": CitedRule("local unit s4F=CreateUnit(Player(5),$6e303043,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)",
                           "Dressrosa story target n00C is spawned at the Oc rect centre."),
}

HIDDEN_REQUIRES = {"admiral": ("door",)}  # BUt: 정의의 문 파괴후 해군대장 처치

HERITAGE = {  # PPo: JPo branch -> (name, shops disabled via SetPlayerTechMaxAllowed(...,0))
    1: ("카지노", ("h06B", "h06C")),
    2: ("리스크헷지", ()),
    3: ("환전소", ("h06D",)),
}


_ABIL: dict[str, frozenset] = {}


def unit_abilities(raw: str) -> frozenset:
    if raw not in _ABIL:
        f = _fields().get(raw) or {}
        _ABIL[raw] = frozenset(x for x in str(f.get("uabi", "")).split(",") if x)
    return _ABIL[raw]


def is_hero_unit(raw: str) -> bool:
    """IsUnitType(UNIT_TYPE_HERO): the map's own test (dco :49318) is backed by the hero proper-name field.

    `upro` is set only for hero units. `ubld` cannot be used: every unit carries it and non-heroes set
    it to 0 (H0B0 ubld=0, no upro), so testing mere presence called ordinary units heroes.
    """
    f = _fields().get(raw) or {}
    return f.get('upro') not in (None, '', 0)


FAST_UNIQUE_ABILITY = "A0B9"  # Cqt: FirstOfGroup(vI) has A0B9 and Dk<8 -> e018 x1
FAST_UNIQUE_DEADLINE = 8
TODAY_ONLY_SELECT_WISPS = 11  # fjF: qt[player]>=11 before Dk<15 -> e018 x3
TODAY_ONLY_DEADLINE = 15
Q002_ATTEMPTS = 9  # QIo :24937 `if EJ[FIo]>=9`
Q002_LUMBER = 3  # QIo :24937 `call Z6F(Player(FIo),3)`
Q000_UNIQUES = 2  # pkF :64637 `if hv[WkF]>=2 then`
Q000_WISPS = 1  # NkF :64629 `call yEt(Player(xkF),1)`
Q000_E018 = 2  # NkF :64628 `call XEt(Player(xkF),2)`
Q003_TIER = 4  # pro :64964 `if PE[p]>=4 and rE[p]>=4 and EE[p]>=4`
Q003_E018 = 2  # pro :64972 `call XEt(Player(Wro),2)`
SEARCH_COOLDOWN = 100.0  # w3a A05D acdn level 1 (level 2 = 80.0)
SEARCH_COOLDOWN_LV2 = 80.0  # A05D level 2 acdn; AI10 ($41493130 -> IncUnitAbilityLevel(wW,A05D)) raises it
STORY7_ITEM_RAW = "AI10"  # story 7 reward: myo(Player(hgt),$41493130), guarded by HaveSavedBoolean so one-shot
# Story 4/5 item rewards. myo() looks the id up in the player's pool and applies exactly that item, so these are
# deterministic once granted: AI02 = A0NX (ACac Cac1=0.14, attack damage +14%), AI01 = A0NZ (AUau Uau1=0.0, no effect),
# AI03 = A0O0 (AHad Had1=-6.0, aare=1850, atar=enemies -> enemy armour -6 inside 1850).
STORY_ITEM_ROLL_PCT = 5  # every story item reward is wrapped in `if Mto(1,$64)<=5 then`; the roll only decides whether to
# attempt - myo() itself decides success by pool membership, so 5% is not the whole rule.
# Two shared pools (myo searches WN first, then pN):
#   jN/WN normal pool (12): AI04..AI15
#   nN/pN unique pool (10): AI00,AI01,AI02,AI03,AI16..AI21
# Vvo() swap-removes the entry, so each item is obtainable exactly once per player no matter which path claims it
# (story 5% roll, 꾸러미상자 uyo, or 유니크 발굴 Uyo which draws a random index from the unique pool).
ITEM_POOL_NORMAL = ("AI04", "AI05", "AI06", "AI07", "AI08", "AI09", "AI10", "AI11", "AI12", "AI13", "AI14", "AI15")
ITEM_POOL_UNIQUE = ("AI00", "AI01", "AI02", "AI03", "AI16", "AI17", "AI18", "AI19", "AI20", "AI21")
STORY4_ITEM_ABILITY = "A0NX"
STORY4_ITEM_ADMG = 0.14
STORY5_ITEM_ABILITY = "A0O0"
# AI13 (`$41493133`): `set Tp[mvo]=Tp[mvo]+1.` (line-kill gold +100%) and `set w[mvo]=w[mvo]+2` (lumber stock +2, cap 7).
LINE_GOLD_ITEM = "AI13"
LINE_GOLD_ITEM_BONUS = 1.0
LUMBER_STOCK_ITEM_BONUS = 2
# AI19 (`$41493139`) `set Iv[mvo]=Iv[mvo]+5` and AI20 (`$41493230`) `set lp[mvo]=lp[mvo]+5`.
LINE_COUNT_ITEM_BONUS = 5
LINE_HP_ITEM_BONUS = 5
# 아이템 발굴 (`jyo`): `set vyo=Mto(1,$64)` then `if (vyo<=90 and WN[pyo]>0)or pN[pyo]==0` -> draw from the NORMAL pool
# at a random index, else from the UNIQUE pool. So 90% of digs are normal-pool items and 10% unique, with a forced
# normal draw when the unique pool is empty.
DIG_NORMAL_PCT = 90
# DAo(player,index,kind): the `kind` argument selects which ability-stack counter is incremented; `jyo` (dig) decrements
# Ov[] and `Mpo` spends 4 at once, so each 발굴 charge is one dig.
DIG_STACK_MAX = 10

# 베리 shop cosmetics (TDo :28427): dE id -> cost/name/ability. Costs :84696-:84702; names :84703-:84709; ft[] :84689-:84695.
BERRY_SKINS = {
    20: {'name': '흰색 날개', 'cost': 50, 'ability': 'A0JX'},   # ft[0]=$41304a58
    21: {'name': '검은색 날개', 'cost': 50, 'ability': 'A0JY'},  # $41304a59
    22: {'name': '파란색 날개', 'cost': 50, 'ability': 'A0JZ'},  # $41304a5a
    23: {'name': '물 날개', 'cost': 100, 'ability': 'A0U3'},    # $41305533
    24: {'name': '불 날개', 'cost': 100, 'ability': 'A0U5'},    # $41305535
    25: {'name': '개인 오라', 'cost': 100, 'ability': 'AXYZ'},   # $4158595a
    26: {'name': '배틀 오라', 'cost': 150, 'ability': 'A0UZ'},   # $4130555a
}


# Warehouse (A07Y/A0TJ): commons in the warehouse carry A0TJ after WNF :32072; jNF :55750 restores A07Y.
WAREHOUSE_STORE_XY = (-4768.0, 3007.0)  # uW[0]=gh centre X, centre Y-225 :81197/:32080
WAREHOUSE_TAKE_XY = (-4768.0, 3232.0)   # uW[0] centre :81197/:55758
MW_SWITCH_XY = (-5088.0, 2992.0)        # MW[0]=Ri centre :81235

def unit_in_warehouse(unit) -> bool:
    """True when the unit carries A0TJ (창고 나가기) — i.e. it is inside the warehouse."""
    abs_ = getattr(unit, 'abilities', None) or ()
    return 'A0TJ' in abs_


def is_air_unit(unit) -> bool:
    f = _fields().get(unit.raw) or {}
    if str(f.get("umvt", "")).strip() == "fly":
        return True
    return "A1BE" in unit_abilities(unit.raw)


def has_air_unit(army) -> bool:
    return any(is_air_unit(a) for a in army)


def quest_met(code: str, army) -> bool:
    abils, types, _w, _l, hero = QUEST_SPECS[code]
    for a in army:
        if types and a.raw in types:
            return True
        if any(ab in unit_abilities(a.raw) for ab in abils):
            if not hero or is_hero_unit(a.raw):
                return True
    return False
GAMBLE_UNTIL = 10  # heuristic stops round-boundary gambles from this round (POLICY v10)
HIGH_TRACK_BONUS = 0.0  # policy: extra score for fusion outputs that carry a high-tier upgrade track
PROTECT_AURAS = False  # r16: refuse to consume negative-armor aura units for non-aura outputs
PLAN_TARGET_RAW = None  # if set, plan only recipes producing this raw (r15: h031 focus experiment)
BUY_HIGH = False  # heuristic buys H0AZ while ungraduated (r14: unlocks graduation and wood buying)
PLAN_DEPTH = 4  # leaf search depth for 전설 recipes (was 3).
# 2026-11-09 sweeps on hard, seeds 1000-1007: depth 4 and 6 both 0/8 wins at 35.0 rounds with 14.9
# fusions; PLAN_SOFT 3 is worse (8.8 fusions). The hard wall is not reachable by planner-depth tuning.
PLAN_SECOND = True  # after high_made>=1 keep picking next 전설 target
PLAN_SOFT = 0  # miss<=SOFT compete on result DPS (0 = strict fewest-missing)
SECOND_MIN_DPS = 100000  # after first high unit, only chase recipes >= this planned DPS
MEGA_DPS = 1000000  # 제한/top 전설 class (h05I/h0AI …); h03A OcF unsupported (mana gate) — auto-only DPS is NOT mega
FIRST_MIN_DPS = 0  # when no high yet, skip recipes below this DPS among min-miss
MEGA_MISS = 0  # chase mega only when fully assemblable (miss==0)
HANGBEOP_LATE = 28  # fire 긴급소집 by this round even if waiting for story specials
DELAY_WILDCARD = False  # 64-seed: delay did not beat immediate r20 clone
PLAN_ALPHA = 2.0  # score = dps / (miss+1)^alpha after first high
PLAN_BEAM = 1  # multi-target beam hurt clear on 64-seed grid; keep 1
# POLICY SWITCH (experiment only, NOT a fidelity rule): how pick_target ranks 전설+ candidates.
#   'miss_first'   - today's behaviour: fewest missing steps, then highest DPS inside that pool.
#   'dps_per_miss' - value the completed plan: max dps / (1 + missing) over every candidate, so a
#                    zero-gold commons-only recipe (h03M, ~23 fusions) can outrank a nearer
#                    rare-pool target when its finished unit is worth more per step spent.
# Default is the unchanged ranking; nothing changes unless an eval script sets ep.PLAN_RANK.
PLAN_RANK = 'miss_first'
PLAN_RANKS = ('miss_first', 'dps_per_miss')

STORY_SOLO_TECHS = {"R02K": 1, "R02R": 1, "R021": 1}  # r7F m7F==1 -> Player(5) researches all three (story HP x0.6)
STORY_DIFF_TECHS = {Difficulty.EASY: {"R014": 1, "R00Y": 1}, Difficulty.NORMAL: {"R01E": 1, "R00Z": 1}}  # Player(5) difficulty branch

H0AW_GOLD, H0AW_WOOD, H0AW_CHANCE, H0AW_CAP = 3500, 5, 15, 16
H0AW_CONSOLATION = "h06G"

# 이세계 unit array `wv[0..13]` (:13678-:13691). These 14 exist in NO player shop and no `useu`/`utra`
# list: their only sources are the mode's gambling handler wnF (:75154 `CreateUnit(...,wv[Mto(0,13)],...)`)
# and the exchange handler sco (:69851, 20 콤푸). h0aw_pool() re-reads the same array from the script;
# this tuple is the pinned decode so a moved/renamed block fails loudly.
ISEKAI_UNITS = ['h06U', 'h06V', 'h070', 'h06T', 'h09L', 'h06Z', 'h073', 'h09K',
                'h06Y', 'h071', 'h072', 'h06W', 'h065', 'h06X']  # :13678-:13691
ISEKAI_SUCCESS = 15        # :75128 set KnF=15
ISEKAI_HEDGE = 15          # :75148 set Bx[MnF]=Bx[MnF]+15 (pv==2 리스크헷지)
ISEKAI_EXCHANGE_COST = 20  # sco :69842 if GetItemCharges(Yp[oco])<20
ISEKAI_FAIL_UNIT = 'h06G'  # :75143 CreateUnit(...,$68303647) = h06G consolation


def isekai_draw(draw, pv: int = 0, bx: int = 0):
    """wnF draw sequence (:75128-:75157); returns (raw, branch, bx_after).

    `:75137 if Mto(1,$64)>KnF then` is the FAIL branch (success needs <= KnF). A fail grants either the
    casino pick - `:75138 if pv[MnF]==1 and Mto(1,2)==1` -> `:75139 CreateUnit(...,oO[Mto(0,41)],...)`
    plus A0YE (:75140) - or the h06G consolation (:75143); a pv==2 fail then adds 15 to Bx (:75148).
    Success resets Bx (:75153) and creates `wv[Mto(0,13)]` (:75154) with A0YZ (:75155).

    Draw order is short-circuit: Mto(1,2) is only drawn when pv==1, and the wv pick only on success.
    Every draw is the shared map OI (Mto :4111) - the handler has no PlaceRandomUnit and no python rng.
    """
    knf = ISEKAI_SUCCESS + (bx if pv == 2 else 0)          # :75134-:75136
    if draw(1, 100) > knf:                                 # :75137
        bx_after = bx + ISEKAI_HEDGE if pv == 2 else bx    # :75147-:75149
        if pv == 1 and draw(1, 2) == 1:                    # :75138
            idx = draw(0, 41)
            return OO[idx if 0 <= idx <= 41 else 0], 'casino', bx_after   # :75139-:75140
        return ISEKAI_FAIL_UNIT, 'fail', bx_after          # :75143
    idx = draw(0, 13)                                      # :75154
    return ISEKAI_UNITS[idx if 0 <= idx <= 13 else 0], 'unit', 0      # :75152-:75155


def isekai_draw_mto(roll, pv: int = 0, bx: int = 0):
    """isekai_draw on the shared map OI (Mto :4111); out-of-range draws clamp like _shared_mto."""
    return isekai_draw(lambda lo, hi: _shared_mto(roll, lo, hi), pv, bx)


def h0aw_pool() -> list:
    import re as _re
    text = (UNPACK / "war3map-recovered.j").read_text(encoding="utf-8", errors="replace")
    pairs = sorted((int(n), h) for n, h in _re.findall(r"set wv\[(\d+)\]=\$([0-9a-fA-F]{8})", text))
    return [bytes.fromhex(h).decode("latin-1") for _, h in pairs]

STORY_ALL_PLAYER_YET = {0: 71407, 1: 63957, 2: 17800}  # n7F / H7F / c1F call sites (stage index -> line)
STORY_OC_CENTER = (-6768.0, -5072.0)  # GetRectCenter(Oc), Oc=Rect(-6880,-5184,-6656,-4960) :81295; spawn Z7F :34048
USE_STORY = True  # legacy master disable; per-run config defaults to story off
USE_DWT = True
STORY_DUTY = 1.0  # optimistic-zero-travel ONLY: idle-lane ticks; no supported route/duty timing


def story_stats(k: int, difficulty: Difficulty | None = None) -> tuple:
    techs = dict(STORY_SOLO_TECHS)
    if difficulty is not None:
        techs.update(STORY_DIFF_TECHS.get(difficulty, {}))
    raw = STORY[k][0]; f = _fields()[raw]; hm, am = _tech_mods(raw, techs)
    return float(f["uhpm"]) * hm, float(f.get("udef") or 0) + am


def legends() -> list:
    return [u for u, d in _fields().items() if "A912" in str(d.get("uabi", "")).split(",")]


def absalom_gamble(rng: random.Random) -> str:
    """mnF (h069): Mto(1,100)<=55 -> h00H 좀비 (consolation) else h010 압살롬 (특별)."""
    return "h00H" if rng.randint(1, 100) <= 55 else "h010"


def highunit_gamble(rng: random.Random, pv: int = PV):
    return highunit_gamble_branch(rng, pv)[0]


def highunit_gamble_branch(rng: random.Random, pv: int = PV):
    """Same draws as highunit_gamble, plus the YnF branch: 'fail', 'h05X', 'EU', 'CU' (only CU gets A0YE, :33840)."""
    if rng.randint(1, 100) <= 30:
        return None, 'fail'
    if pv != 1 and rng.randint(1, 100) <= 4:
        return "h05X", 'h05X'
    xn = 0 if pv == 1 else 50
    return (rng.choice(pool("EU")), 'EU') if rng.randint(1, 100) <= xn else (rng.choice(pool("CU")), 'CU')


def mid_gamble(rng: random.Random):
    """ICF (h06C): Mto(1,100)<=30 fail; Mto(1,1000)<=45 ship; else PlaceRandomUnit(JU)."""
    if rng.randint(1, 100) <= 30:
        return None
    if rng.randint(1, 1000) <= 45:
        return SHIP
    return rng.choice(pool("JU"))


def mid_gamble_mto(roll, choice, special: str = GAMBLE_ITEM):
    """ICF :15625 — Mto(1,$64)<=30 fail, Mto(1,$3e8)<=45 ship, else PlaceRandomUnit(JU)."""
    if _shared_mto(roll, 1, 100) <= 30:
        return None
    if _shared_mto(roll, 1, 1000) <= 45:
        return special
    return choice()


def highunit_gamble_branch_mto(roll, choice, pv: int = PV):
    """YnF :33800 — Mto(1,$64)<=30 fail; pv!=1 then Mto(1,$64)<=4 h05X; then Mto(1,$64)<=0/50 EU else CU."""
    if _shared_mto(roll, 1, 100) <= 30:
        return None, 'fail'
    if pv != 1 and _shared_mto(roll, 1, 100) <= 4:
        return "h05X", 'h05X'
    xn = 0 if pv == 1 else 50
    if _shared_mto(roll, 1, 100) <= xn:
        return choice("EU"), 'EU'
    return choice("CU"), 'CU'


def rare_pick_branch_mto(roll, choice):
    """JnF :17598 — Mto(1,$64)<=99 PlaceRandomUnit(nU) else PlaceRandomUnit(kU)."""
    if _shared_mto(roll, 1, 100) <= 99:
        return choice("nU"), 'nU'
    return choice("kU"), 'kU'


def rare_pick(rng: random.Random) -> str:
    """JnF (H0B0): Mto(1,100)<=99 -> PlaceRandomUnit(nU) else kU."""
    return rare_pick_branch(rng)[0]


def rare_pick_branch(rng: random.Random):
    """Same draws as rare_pick; branch 'nU' gets A0YE unless h05X (JnF :17599-:17600), 'kU' gets none."""
    if rng.randint(1, 100) <= 99:
        return rng.choice(pool("nU")), 'nU'
    return rng.choice(pool("kU")), 'kU'


def read_oo():
    """oO[0..41] (war3map-recovered.j :13486-:13527): lCF reroll result table (oO[42]=h05X is outside Mto(0,41))."""
    import re as _re
    from ordr.trait_use import _map_text
    vals = dict((int(i), bytes.fromhex(h).decode()) for i, h in _re.findall(r"set oO\[(\d+)\]=\$(\w{8})", _map_text()))
    return [vals[i] for i in range(42)]


OO = read_oo()


def rare_reroll_pick_mto(roll, caster_raw: str) -> str:
    """lCF :58546-:58549 — loop wCF=Mto(0,41) (draw :58547) exitwhen oO[wCF]!=bCF."""
    while True:
        w = _shared_mto(roll, 0, 41)
        if OO[w] != caster_raw:
            return OO[w]


def rare_reroll_pick(rng: random.Random, caster_raw: str) -> str:
    """lCF :58546-:58549: loop wCF=Mto(0,41) exitwhen oO[wCF]!=bCF."""
    while True:
        w = rng.randint(0, 41)
        if OO[w] != caster_raw:
            return OO[w]


def high_gamble(rng: random.Random) -> int:
    """Loo (H0AZ): Mto(1,100)>30 pays Mto(500,4500) else Mto(300,400)."""
    return rng.randint(500, 4500) if rng.randint(1, 100) > 30 else rng.randint(300, 400)


def cheap_gamble(rng: random.Random) -> int:
    """Eoo (h06F): Mto(1,100)>25 pays Mto(10,50), else Mto(3,5)."""
    return rng.randint(10, 50) if rng.randint(1, 100) > 25 else rng.randint(3, 5)


def supply_pick(rng: random.Random) -> str:
    if rng.randint(1, 1000) <= 10:
        return SHIP
    if rng.randint(1, 100) <= 50:
        return UV[rng.randint(1, 9) - 1]
    return TO[rng.randint(0, 12)]


_RECIPES = None
_RECIPE_CHARGES = None


def recipe_charges() -> dict:
    """ability id -> CHCT charges one application spends (only the recipes that carry a CHCT requirement)."""
    global _RECIPE_CHARGES
    if _RECIPE_CHARGES is None:
        _RECIPE_CHARGES = {ab: charge_need(rc) for ab, rc in parse_recipes().items() if charge_need(rc)}
    return _RECIPE_CHARGES


def charge_cost(ability: str) -> int:
    """CHCT charges `ability` costs; 0 for every recipe without a CHCT requirement."""
    return recipe_charges().get(ability, 0)


_RECIPE_IFCT = None


def recipe_ifct_rows() -> dict:
    """ability id -> IFCT requirement rows (only recipes with IFCT; all six IF01-IF06 carry exactly one)."""
    global _RECIPE_IFCT
    if _RECIPE_IFCT is None:
        _RECIPE_IFCT = {ab: ifct_rows(rc) for ab, rc in parse_recipes().items() if ifct_rows(rc)}
    return _RECIPE_IFCT


def ifct_lv(res: dict) -> int:
    """Player's IFCT lumber inflation Lv[p]: never initialised in the map, so it starts at 0; WNo :32097 adds
    Pv[p]=5 (:57282) per IFCT application."""
    return int(res.get('ifct_lv', 0))


def wood_cost(ability: str, base_wood: int, res: dict, lv: int | None = None) -> int:
    """Lumber one application of `ability` needs now: recipes() carries the Lv=0 cost; every IFCT row adds the
    running Lv[p] (cxo :38615 / WNo :32096) and advances it by Pv (:32097) for a following row."""
    rows = recipe_ifct_rows().get(ability, 0)
    cur = ifct_lv(res) if lv is None else lv
    extra = 0
    for _ in range(rows):
        extra += cur
        cur += IFCT_LV_STEP
    return base_wood + extra


def _spend_ifct(ability: str, res: dict) -> None:
    rows = recipe_ifct_rows().get(ability, 0)
    if rows:
        res['ifct_lv'] = ifct_lv(res) + IFCT_LV_STEP * rows


def charges(res: dict) -> int:
    """Player-held 변화가능 횟수 (Kp[p]).

    A res dict that does not track the counter still means the map's starting balance: :57273 gives
    every active player `set Kp[Aoo]=2` before any recipe can run, so the default is START_CHCT, not 0.
    """
    return int(res.get('chct', START_CHCT))


def can_pay(res: dict, steps: list) -> bool:
    """True when `res` covers every step's gold, lumber (incl. IFCT inflation, cxo :38615) and CHCT charges
    (Cxo :8803, oNo :62878)."""
    lv = ifct_lv(res); wood = 0
    for s in steps:
        wood += wood_cost(s[0], s[3], res, lv)
        lv += IFCT_LV_STEP * recipe_ifct_rows().get(s[0], 0)
    return (res['gold'] >= sum(s[2] for s in steps) and res['wood'] >= wood
            and charges(res) >= sum(charge_cost(s[0]) for s in steps))


_GATED = None


def gated_recipes() -> dict:
    """Step35/38: recipes gated by SKPT (yxo :78725 / SNo :27487), RMAX (Txo :29163), and/or ITEM (rxo :69224).
    ability -> (ability, units, gold, wood, results, skpt_need, rmax_round, item_need). Kept out of recipes() so the
    compat regression path is unchanged; the autonomous env offers them through its gate."""
    global _GATED
    if _GATED is None:
        from ordr.fusion import rmax_round, skpt_need, usable_gated
        from ordr.item_flags import item_need
        u = _fields(); out = {}
        for ab, rc in parse_recipes().items():
            if not usable_gated(rc):
                continue
            un, g, w = needs(rc)
            if not un or not all(r in u for r, _ in rc["results"]):
                continue
            out[ab] = (ab, un, g, w, rc["results"], skpt_need(rc), rmax_round(rc), item_need(rc))
        _GATED = out
    return _GATED


def recipes():
    global _RECIPES
    if _RECIPES is None:
        u = _fields(); rs = parse_recipes(); casters = {}
        for k, f in u.items():
            for a in str(f.get("uabi", "")).split(","):
                casters.setdefault(a, set()).add(k)
        _RECIPES = []
        for ab, rc in rs.items():
            if not usable(rc):
                continue
            un, g, w = needs(rc)
            if not un or not all(r in u for r, _ in rc["results"]):
                continue
            if REQUIRE_CASTER:
                cast = casters.get(ab, set()) & set(un)
                if not cast:
                    continue
            _RECIPES.append((ab, un, g, w, rc["results"]))
    return _RECIPES


PLAN = True
REQUIRE_CASTER = False  # the map has TWO recipe paths: a unit-cast ability path and a command-triggered one
# (`l0t` :4332 -> `OBo` :4244, gated only by `ok[recipe]` boolean + ingredient counts, no caster needed).
# `P4o` :23940 sets `pI=$59593131` and calls `l0t`, and :44668 `SaveBoolean(ok,$59593131,1,true)`
# activates exactly that pattern, so requiring a caster drops 73 real recipes - including YY11 -> h03M.
# Measured: REQUIRE_CASTER=True yields 143 recipes, False yields 220 with h03M present (216 before the CHCT
# requirement type joined the modeled set; see ordr.fusion.usable).
# CHCT (변화가능 횟수) recipes stay in this list and are gated per player: `env.res['chct']` starts at
# START_CHCT (:57273) and Cxo (:8803) / oNo (:62878) check and spend it.
DATA_SKILLS = True  # w3a Bash/Crit/enemy-armor aura (A20)
CHCT_TARGETS = False
# POLICY switch, not a map rule. CHCT (변화가능 횟수) recipes are correctly usable now - the player holds two
# charges from :57273 and Cxo :8803 / oNo :62878 check and spend them - but the 전설+ plan ranks candidates by
# `_miss`, which counts UNIT ingredients only and ignores lumber. A0K6 (h023 + 10 lumber + 1 charge -> h0CK,
# 231,876 planned DPS) therefore scores miss=1 from round 1 and outranks every reachable target, so the plan
# parks on a step it can never pay for.
#
# Measured on the EASY eval path (autonomous + policy + held wisps, seeds 1000-1099, 6000-step guard):
#   CHCT_TARGETS=True  -> clear 0.02, ucz_strict 0.02, mean rounds 28.26, mean fusions 17.3, 0 h0CK built
#   CHCT_TARGETS=False -> clear 0.14, ucz_strict 0.09, mean rounds 33.17, mean fusions 33.0 (the baseline)
# The regression is the TARGET, not the craft: seed 1003 holds A0K6 from r1 to r11 and A0K3 after, fusing 13
# times where the baseline fuses 52 and clears. With the four CHCT recipes removed from ep.recipes() the same
# run reproduces the baseline exactly (clear 0.14, strict 0.09, the same 14 winning seeds), so the charge
# plumbing itself is neutral and only candidate selection moves.
#
# The binding constraint is lumber and it is structural: 0 of 100 episodes ever hold h023 and 10 lumber at the
# same time, and peak lumber over seeds 1000-1099 is 8. The held-wisp track spends every round wisp on
# open_wisp, so `_apply_income` never reaches the lcF :58916 roll and WISPS_TO_LUMBER is dead there; the only
# lumber is quest/story payout. Even forcing both round wisps onto the roll (WISPS_TO_LUMBER=2) leaves peak
# lumber at 4 and still builds 0 h0CK, because the held track zeroes pending_wisps before that loop.
#
# Flip this to True to reproduce the 0.02 measurement. Recipes stay fully usable either way: fuse:<ability>,
# available_fuses and chain building all see A0K6; only the 전설+ target picker skips CHCT recipes while the
# switch is off, so target selection keeps the measured baseline.
TARGET_WOOD_RESERVE = True  # v13: with greedy off + stories, reserving lumber for the 전설 target wins (v6 note superseded)
WISPS_TO_LUMBER = 0  # per round from r>=LUMBER_FROM; remaining wisps become units (matches POLICY text)
LUMBER_SCHEDULE_FROM = 0  # 0 = use LUMBER_FROM; >0 delays wisp->lumber conversion to that round
_LEVELS: dict = {}  # current episode's upgrade levels (single-threaded sim)
# boss kill rewards (rgt-style handlers): boss raw -> (gold, lumber, tech granted)
BOSS_REWARD = {"o01V": (600, 2, None), "o01W": (1500, 2, "R00H"), "o01X": (2500, 3, None), "o01Y": (4000, 4, None), "o01Z": (4500, 4, None)}
RESEARCHABLE = sorted(u for u, rs in UP.researchers().items() if ("h06Q" in rs or "h06R" in rs) and u in UP.upgrades())


def unit_dps(raw: str, levels: dict | None = None) -> float:
    a = make_attacker(raw); lv = _LEVELS if levels is None else levels
    m, b = expected_mult(raw) if DATA_SKILLS else (1.0, 0.0)
    return ((a.dmg + UP.bonus(raw, lv) + a.dice * (a.sides + 1) / 2) * m + b) / max(a.cd, 0.01) + expected_proc_dps(raw, a.cd)


HIGH_TIER = {"R000", "R002", "R003", "R004"} | {c for k in ("R000", "R002", "R003", "R004") for c in UP.cascades().get(k, [])}


def is_high(raw: str) -> bool:
    return any(x in HIGH_TIER for x in UP.applies().get(raw, ()))


def prospective_levels(have_r00h: bool) -> dict:
    """Planning-only: every researchable upgrade (and its cascade children) at the max level the R00H gate allows."""
    lv = dict(_LEVELS)
    for u in RESEARCHABLE:
        up = UP.upgrades()[u]; cap = up["max"] if (have_r00h or not up["req13"]) else 12
        while lv.get(u, 0) < cap:
            UP.research(u, lv)
    return lv


def research_gain(army: list, uid: str, levels: dict) -> float:
    after = dict(levels); UP.research(uid, after)
    return sum((UP.bonus(a.raw, after) - UP.bonus(a.raw, levels)) / max(a.cd, 0.01) for a in army)


def choose_next_upgrade(army: list, res: dict, levels: dict, have_r00h: bool):
    """Select the next h06Q/h06R research buy_upgrades would take, without applying it."""
    best = None
    for u in RESEARCHABLE:
        lv = levels.get(u, 0)
        if not UP.can_research(u, lv, have_r00h):
            continue
        g, w = UP.next_cost(u, lv)
        if res["gold"] < g or res["wood"] < w:
            continue
        gain = research_gain(army, u, levels)
        if gain <= 0:
            continue
        score = gain / max(g, 1)
        if best is None or score > best[0]:
            best = (score, u, g, w)
    if not best:
        return None
    return best[1]


def buy_upgrades(army: list, res: dict, levels: dict, have_r00h: bool, spent: list | None = None) -> int:
    """Spend gold on h06Q/h06R researches (cited w3q costs) by best DPS-gain per gold."""
    n = 0; bon = {}
    while True:
        u = choose_next_upgrade(army, res, levels, have_r00h)
        if not u:
            return n
        lv = levels.get(u, 0)
        g, w = UP.next_cost(u, lv)
        if u in HIGH_TIER and spent is not None:
            spent[0] += g
        res["gold"] -= g; res["wood"] -= w; UP.research(u, levels); n += 1


_PRODUCERS: dict = {}


def producers() -> dict:
    if not _PRODUCERS:
        for rc in recipes():
            for r, _ in rc[4]:
                _PRODUCERS.setdefault(r, []).append(rc)
    return _PRODUCERS


def _plan(unit: str, have: dict, depth: int, acc: list):
    """Build `unit` from inventory via cited recipes (DFS). Mutates have/acc on success; returns True/False."""
    if have.get(unit, 0) > 0:
        have[unit] -= 1; return True
    if depth == 0:
        return False
    for rc in producers().get(unit, ()):
        h2 = dict(have); a2 = list(acc)
        if all(_plan(k, h2, depth - 1, a2) for k, n in rc[1].items() for _ in range(n)):
            a2.append(rc)
            for r, n in rc[4]:
                if r != unit:
                    h2[r] = h2.get(r, 0) + n
            have.clear(); have.update(h2); acc[:] = a2
            return True
    return False


def high_plan(army: list, plan_lv: dict, depth: int = 3):
    """Best fully-unit-feasible chain ending in a 전설+ recipe (results use R000/R002/R003/R004 or cascades).
    Returns (steps, gold, wood) or None."""
    have: dict = {}
    for a in army:
        have[a.raw] = have.get(a.raw, 0) + 1
    best = None
    for rc in recipes():
        if not any(is_high(r) for r, _ in rc[4]):
            continue
        if not CHCT_TARGETS and charge_cost(rc[0]):
            continue
        h2 = dict(have); acc: list = []
        if not all(_plan(k, h2, depth, acc) for k, n in rc[1].items() for _ in range(n)):
            continue
        acc.append(rc)
        g = sum(s[2] for s in acc); w = sum(s[3] for s in acc)
        val = sum(unit_dps(r, plan_lv) * n for r, n in rc[4])
        if best is None or val > best[0]:
            best = (val, acc, g, w)
    return None if best is None else best[1:]


def _miss(unit: str, have: dict, depth: int) -> int:
    if have.get(unit, 0) > 0:
        have[unit] -= 1; return 0
    if depth == 0:
        return 1
    best = 1
    for rc in producers().get(unit, ()):
        h2 = dict(have); m = sum(_miss(k, h2, depth - 1) for k, n in rc[1].items() for _ in range(n))
        if m < best:
            best = m; have.clear(); have.update(h2)
    return best


def pick_target(army: list, plan_lv: dict):
    """전설+ picker: fewest missing, then highest DPS (PLAN_RANK='miss_first', default).
    After first high unit: drop recipes < SECOND_MIN_DPS; if a MEGA_DPS recipe has
    miss<=MEGA_MISS, pick the mega with best dps/(miss+1)^PLAN_ALPHA, else miss-first.
    PLAN_RANK='dps_per_miss' replaces only the final (miss, DPS) choice with max dps/(1+miss)
    over the whole candidate set; the filters above it stay identical.

    CHCT recipes are skipped unless CHCT_TARGETS is on: their lumber cost is invisible to `_miss`, so they
    win the ranking from round 1 while the lumber is never affordable (see the switch's comment block).
    """
    have: dict = {}
    for a in army:
        have[a.raw] = have.get(a.raw, 0) + 1
    owned_high = sum(1 for a in army if is_high(a.raw))
    cands = []
    for rc in recipes():
        if not any(is_high(r) for r, _ in rc[4]):
            continue
        if not CHCT_TARGETS and charge_cost(rc[0]):
            continue
        dps = sum(unit_dps(r, plan_lv) * n for r, n in rc[4])
        if owned_high and dps < SECOND_MIN_DPS:
            continue
        h2 = dict(have); m = sum(_miss(k, h2, PLAN_DEPTH) for k, n in rc[1].items() for _ in range(n))
        cands.append((m, dps, rc))
    if not cands:
        return None
    if PLAN_TARGET_RAW:
        focused = [c for c in cands if any(r == PLAN_TARGET_RAW for r, _ in c[2][4])]
        if focused:
            m0f = min(c[0] for c in focused)
            poolf = [c for c in focused if c[0] <= m0f + PLAN_SOFT]
            return max(poolf, key=lambda c: c[1])[2]
    if owned_high:
        megas = [c for c in cands if c[1] >= MEGA_DPS and c[0] <= MEGA_MISS]
        if megas:
            return max(megas, key=lambda c: c[1] / (c[0] + 1) ** PLAN_ALPHA)[2]
    if PLAN_RANK == 'dps_per_miss':
        ranked = cands
        if not owned_high and FIRST_MIN_DPS:
            strong = [c for c in ranked if c[1] >= FIRST_MIN_DPS]
            if strong: ranked = strong
        return max(ranked, key=lambda c: (c[1] / (1 + c[0]), c[1]))[2]
    m0 = min(c[0] for c in cands)
    pool = [c for c in cands if c[0] <= m0 + PLAN_SOFT]
    if not owned_high and FIRST_MIN_DPS:
        strong = [c for c in pool if c[1] >= FIRST_MIN_DPS]
        if strong: pool = strong
    return max(pool, key=lambda c: c[1])[2]


# ---------------------------------------------------------------------------------------------
# Deep-target chain reservation helpers (POLICY, not a map rule).
#
# A deep target such as h03M is buildable from PO/UV commons alone at zero gold and zero wood.
# Its recipe tree is walked from `recipes()` here rather than hardcoded, so the leaf multiset and
# the bottom-up build plan always describe the same tree the fuser sees. The switch that turns
# the reservation on lives in heuristic_teacher.DEEP_CHAIN_TARGET.
# ---------------------------------------------------------------------------------------------
_CHAIN_PRODUCER: dict = {}
_CHAIN_LEAVES: dict = {}
_CHAIN_STEPS: dict = {}
_CHAIN_UNITS: dict = {}
_CHAIN_COSTS: dict = {}
_CHAIN_BY_AB: dict = {}


def chain_recipe(unit: str):
    """Canonical producer recipe for `unit`: the first `recipes()` entry yielding it.

    Every node of the h03M tree has exactly one producer (21 recipes / 17 internal nodes), so
    this is the real tree. For a node with several producers the first one in `recipes()` order
    is kept so that leaf_multiset(), chain_steps() and chain_plan() can never disagree about
    which tree is being built.
    """
    if unit not in _CHAIN_PRODUCER:
        found = None
        for rc in recipes():
            if any(r == unit for r, _ in rc[4]):
                found = rc
                break
        _CHAIN_PRODUCER[unit] = found
    return _CHAIN_PRODUCER[unit]


def recipe_by_ability() -> dict:
    """ability id -> recipes() entry, so a chain walk does not rescan the recipe table per step."""
    if not _CHAIN_BY_AB:
        for rc in recipes():
            _CHAIN_BY_AB.setdefault(rc[0], rc)
    return _CHAIN_BY_AB


def recipe_costs() -> dict:
    """ability id -> (gold, wood) charged by that one recipe application."""
    if not _CHAIN_COSTS:
        for ab, _un, g, w, _out in recipes():
            _CHAIN_COSTS[ab] = (g, w)
    return _CHAIN_COSTS


def leaf_multiset(unit: str) -> dict:
    """{raw: n} leaves of `unit`: the units no recipe in `recipes()` produces."""
    return dict(_leaf_of(unit, ()))


def _leaf_of(unit: str, seen: tuple) -> dict:
    rc = chain_recipe(unit)
    if rc is None:
        return {unit: 1}
    if unit in seen:
        raise RuntimeError('recipe cycle at ' + unit)
    out: dict = {}
    for sub, n in rc[1].items():
        for raw, k in _leaf_of(sub, seen + (unit,)).items():
            out[raw] = out.get(raw, 0) + k * n
    return out


def chain_steps(unit: str) -> list:
    """Bottom-up recipe ability ids that turn leaf_multiset(unit) into one `unit`.

    Post-order DFS over the canonical tree, so the list can be applied in order: every step's
    ingredients exist once the steps before it have run. 29 steps for h03M (21 distinct
    recipes, A00W x4 and A01H x3).
    """
    if unit in _CHAIN_STEPS:
        return list(_CHAIN_STEPS[unit])
    acc: list = []

    def walk(raw, seen):
        rc = chain_recipe(raw)
        if rc is None:
            return
        if raw in seen:
            raise RuntimeError('recipe cycle at ' + raw)
        for sub, n in rc[1].items():
            for _ in range(n):
                walk(sub, seen + (raw,))
        acc.append(rc[0])

    walk(unit, ())
    _CHAIN_STEPS[unit] = tuple(acc)
    return list(acc)


def chain_partial(counts: dict, unit: str):
    """Walk `unit`'s tree against `counts`: (reserved, missing_leaves, leftover_stock, complete).

    `counts` is not mutated. The walk consumes an owned copy of a node before recursing, so:
      reserved       {raw: n} owned units the remaining build still eats. An off-chain fusion
                     that takes one of these destroys progress; an on-chain step may take them.
      missing_leaves {leaf: n} leaves still needed from wisp draws.
      complete       True when the whole tree is covered by stock.
    Missing internal nodes are reported through their leaves, never as themselves, so the caller
    sees exactly what must still be drawn.
    """
    have = dict(counts)
    reserved: dict = {}
    missing: dict = {}

    def alloc(raw, seen):
        if have.get(raw, 0) > 0:
            have[raw] -= 1
            reserved[raw] = reserved.get(raw, 0) + 1
            return True
        rc = chain_recipe(raw)
        if rc is None or raw in seen:
            missing[raw] = missing.get(raw, 0) + 1
            return False
        ok = True
        for sub, n in rc[1].items():
            for _ in range(n):
                if not alloc(sub, seen + (raw,)):
                    ok = False
        return ok

    complete = alloc(unit, ())
    # Only units actually in stock can be reserved, and only up to the stock count.
    reserved = {k: v for k, v in reserved.items() if v > 0}
    return reserved, missing, have, complete


def chain_targets(unit: str) -> dict:
    """{ability: n} copies of each recipe the full build applies."""
    out: dict = {}
    for ab in chain_steps(unit):
        out[ab] = out.get(ab, 0) + 1
    return out


def chain_ready(counts: dict, unit: str, done: dict | None = None) -> list:
    """Chain recipes that can be completed RIGHT NOW, as whole subtrees.

    ATOMIC PER SUBTREE. Each internal node of the target tree is built only when its entire
    subtree is payable from stock, and then it is built completely, in one pass. Single scattered
    steps were measured and rejected: applying every individually-legal recipe turns leaves into
    dead ends (measured on EASY seed 1001: h00L/h00K/h00E/h00O/h00I/h00M loose in the army with no
    branch able to finish), which is worse than either saving them or letting the greedy fuse
    them - that arm lost at round 17 against the unchanged teacher's round 37.

    Completed subtrees are large upgrades on their ingredients (h00D 150 for 2 leaves, h00B 401,
    h020 7,464 planned DPS against 26-40 for a raw common), so building one never starves the lane.

    `done` is the caller's log of what has already been applied, and caps a recipe at the number
    of times the full build uses it; it is copied, never mutated. `counts` is not mutated.
    Returns [] when no subtree can be completed.
    """
    byab = recipe_by_ability()
    budget = chain_targets(unit)
    have = dict(counts)
    seen = dict(done) if done is not None else {}
    out: list = []
    changed = True
    while changed:
        changed = False
        # Bottom-up over EVERY internal node INCLUDING the target: the target must be the last
        # step applied, and leaving it out meant a satisfied multiset never produced h03M
        # (measured: seeds 1004 and 1009 reported satisfiable=True with 0 builds).
        for raw, _body in chain_subtrees(unit):
            plan = _plan_budgeted(raw, have, seen, budget, byab)
            if not plan:
                continue
            for ab in plan:
                rc = byab[ab]
                for k, n in rc[1].items():
                    have[k] = have.get(k, 0) - n
                for out_raw, n in rc[4]:
                    have[out_raw] = have.get(out_raw, 0) + n
                seen[ab] = seen.get(ab, 0) + 1
                out.append(ab)
            changed = True
            break
    return out


def _plan_budgeted(raw: str, have: dict, seen: dict, budget: dict, byab: dict):
    """Steps that build one `raw` from `have` without exceeding the tree's recipe budget."""
    acc: list = []
    local = dict(have)

    def alloc(node, guard):
        if local.get(node, 0) > 0:
            local[node] -= 1
            return True
        rc = chain_recipe(node)
        if rc is None or node in guard:
            return False
        if seen.get(rc[0], 0) + acc.count(rc[0]) >= budget.get(rc[0], 0):
            return False
        for sub, n in rc[1].items():
            for _ in range(n):
                if not alloc(sub, guard + (node,)):
                    return False
        for out_raw, n in rc[4]:
            extra = n - 1 if out_raw == node else n
            local[out_raw] = local.get(out_raw, 0) + max(extra, 0)
        acc.append(rc[0])
        return True

    return acc if alloc(raw, ()) else []


def chain_subtrees(unit: str) -> list:
    """Internal nodes of `unit`'s tree in bottom-up order: (raw, leaf need of that subtree)."""
    order: list = []
    seen: set = set()

    def walk(raw):
        rc = chain_recipe(raw)
        if rc is None or raw in seen:
            return
        seen.add(raw)
        for sub in rc[1]:
            walk(sub)
        order.append((raw, dict(_leaf_of(raw, ()))))

    walk(unit)
    return order


def chain_plan(counts: dict, unit: str):
    """Bottom-up ability ids that produce one `unit` from `counts`, or None when impossible.

    `counts` is raw -> owned and is not mutated. A unit already in stock is consumed instead of
    being rebuilt, so a partly finished chain reports only the steps that are left.
    chain_plan(leaf_multiset(unit), unit) == chain_steps(unit).
    """
    have = dict(counts)
    acc: list = []

    def alloc(raw, seen):
        if have.get(raw, 0) > 0:
            have[raw] -= 1
            return True
        rc = chain_recipe(raw)
        if rc is None or raw in seen:
            return False
        for sub, n in rc[1].items():
            for _ in range(n):
                if not alloc(sub, seen + (raw,)):
                    return False
        # The copy just built is handed to the caller and consumed there, so it is NOT added back
        # to stock: adding it would let the next identical requirement reuse the same copy and
        # silently halve the plan (measured: 22 steps instead of 29 for h03M). Only extra copies
        # of the same raw and the other outputs are side products.
        for out_raw, n in rc[4]:
            extra = n - 1 if out_raw == raw else n
            if extra > 0:
                have[out_raw] = have.get(out_raw, 0) + extra
        acc.append(rc[0])
        return True

    return acc if alloc(unit, ()) else None


def pick_targets(army: list, plan_lv: dict, k: int = 3) -> list:
    """Top-k by (miss, -dps); if mega-eligible after first high, put megas first."""
    have: dict = {}
    for a in army:
        have[a.raw] = have.get(a.raw, 0) + 1
    owned_high = sum(1 for a in army if is_high(a.raw))
    cands = []
    for rc in recipes():
        if not any(is_high(r) for r, _ in rc[4]):
            continue
        if not CHCT_TARGETS and charge_cost(rc[0]):
            continue
        dps = sum(unit_dps(r, plan_lv) * n for r, n in rc[4])
        if owned_high and dps < SECOND_MIN_DPS:
            continue
        h2 = dict(have); m = sum(_miss(k, h2, PLAN_DEPTH) for k, n in rc[1].items() for _ in range(n))
        cands.append((m, dps, rc))
    if not cands:
        return []
    if owned_high:
        megas = [c for c in cands if c[1] >= MEGA_DPS and c[0] <= MEGA_MISS]
        if megas:
            megas.sort(key=lambda c: -c[1] / (c[0] + 1) ** PLAN_ALPHA)
            return [c[2] for c in megas[:k]]
    cands.sort(key=lambda c: (c[0], -c[1]))
    return [c[2] for c in cands[:k]]


def advance_target(army: list, res: dict, rc, reserved: dict, on_apply=None) -> int:
    """Build target ingredients via cited sub-recipes; fill `reserved` with held ingredients. Returns fusions."""
    done = 0; reserved.clear(); partial: dict = {}
    for k, n in rc[1].items():
        for _ in range(n):
            have: dict = {}
            for a in army:
                have[a.raw] = have.get(a.raw, 0) + 1
            for x, c in reserved.items():
                have[x] -= c
            acc: list = []
            if _plan(k, have, PLAN_DEPTH, acc):
                if acc and can_pay(res, acc):
                    done += apply_steps(army, res, acc, on_apply)
                if any(a.raw == k for a in army) and sum(1 for a in army if a.raw == k) > reserved.get(k, 0):
                    reserved[k] = reserved.get(k, 0) + 1
            else:  # protect the held leaves of the closest sub-tree so greedy 조합 does not eat them
                h0 = dict(have); h1 = dict(have); _miss(k, h1, PLAN_DEPTH)
                for x, c in h0.items():
                    if c - h1.get(x, 0) > 0:
                        partial[x] = partial.get(x, 0) + c - h1.get(x, 0)
    for x, c in partial.items():
        reserved[x] = reserved.get(x, 0) + c
    return done


def apply_steps(army: list, res: dict, steps: list, on_apply=None) -> int:
    """Apply each step that `res` can pay for; stop at the first one it cannot.

    CHCT (변화가능 횟수) is paid the way the map's consume handler pays it: Cxo (:8798-:8805) rejects the
    recipe when `Kp[nxo] < wj`, and oNo (:62874-:62879) then runs `set Kp[tNo]=Kp[tNo]-fxo` once per
    application. `res['chct']` is that per-player balance (initialised to START_CHCT, :57273).
    """
    done = 0
    for ab, un, g, w, out in steps:
        c = charge_cost(ab)
        w = wood_cost(ab, w, res)  # IFCT: cxo :38615 / WNo :32096 wj + Lv[p]
        if res["gold"] < g or res["wood"] < w or charges(res) < c:
            break
        res["gold"] -= g; res["wood"] -= w
        _spend_ifct(ab, res)  # WNo :32097 Lv += Pv
        if c:
            res["chct"] = charges(res) - c
        for k, n in un.items():
            for _ in range(n):
                army.pop(next(i for i, a in enumerate(army) if a.raw == k))
        for r, n in out:
            army.extend(make_attacker(r) for _ in range(n))
        if on_apply is not None:
            on_apply(ab, out)
        done += 1
    return done


def choose_next_fuse(army: list, res: dict, plan_lv: dict | None = None, reserved: dict | None = None):
    """Return the recipe ability id fuse() would apply next, or None."""
    have: dict = {}
    for a in army:
        have[a.raw] = have.get(a.raw, 0) + 1
    for x, c in (reserved or {}).items():
        have[x] = have.get(x, 0) - c
    best = None
    for ab, un, g, w, out in recipes():
        if (res["gold"] < g or res["wood"] < wood_cost(ab, w, res) or charges(res) < charge_cost(ab)
                or any(have.get(k, 0) < n for k, n in un.items())):
            continue
        if PROTECT_AURAS and any(k in aura_raws() for k in un) and not any(r in aura_raws() for r, _ in out):
            continue
        gain = sum(unit_dps(r, plan_lv) * n for r, n in out) - sum(unit_dps(k, plan_lv) * n for k, n in un.items())
        if HIGH_TRACK_BONUS:
            # An upgrade track only pays if some unit lists it in upgr. Prefer outputs that can later carry
            # the high-tier tracks (R000 family); without a carrier those researches are dead money.
            def _tracked(raw):
                return any(x in HIGH_TIER for x in UP.applies().get(raw, ()))
            gain += HIGH_TRACK_BONUS * (sum(n for r, n in out if _tracked(r))
                                        - sum(n for k, n in un.items() if _tracked(k)))
        if gain > 0 and (best is None or gain > best[0]):
            best = (gain, ab, un, g, w, out)
    if best is None:
        return None
    return best[1]


def fuse(army: list, res: dict, plan_lv: dict | None = None, reserved: dict | None = None, on_apply=None) -> int:
    """조합 (cited FUSION_*): greedy over cited recipes, scoring units by DPS at planning upgrade levels
    (prospective h06Q/h06R levels) so steps toward 전설+ (R000/R002/R003/R004 users) are preferred. Returns fusions."""
    done = 0
    while True:
        ab = choose_next_fuse(army, res, plan_lv, reserved)
        if ab is None:
            return done
        done += fuse_one(army, res, ab, reserved, on_apply)


_AURA_RAWS = None


def aura_raws() -> set:
    """Raws whose extracted auras reduce enemy armor (negative armor bonus)."""
    global _AURA_RAWS
    if _AURA_RAWS is None:
        _AURA_RAWS = {raw for raw, (atk, auras, _mu) in unit_data_skills().items()
                      if any(getattr(a, 'armor', 0) < 0 for a in auras)}
    return _AURA_RAWS


def fuse_one(army: list, res: dict, ability: str, reserved: dict | None = None, on_apply=None, pool=None) -> int:
    """Apply exactly one cited recipe identified by ability id. Returns 1 if applied, else 0.

    Unlike fuse(), this does not search for a highest-DPS recipe. Ability ids come from
    the cited fusion table (recipes()). `on_apply(ability, outputs)` runs after the units are
    swapped in, which is where the map's post-fusion lp writes sit (:14691, :22012, :27577).
    """
    have: dict = {}
    for attacker in army:
        have[attacker.raw] = have.get(attacker.raw, 0) + 1
    for key, count in (reserved or {}).items():
        have[key] = have.get(key, 0) - count
    for ab, un, gold_cost, wood_cost, out in (recipes() if pool is None else pool):
        if ab != ability:
            continue
        charge = charge_cost(ability)
        wood_need = globals()['wood_cost'](ability, wood_cost, res)  # IFCT inflation (cxo :38615 / WNo :32096)
        if (res["gold"] < gold_cost or res["wood"] < wood_need or charges(res) < charge
                or any(have.get(key, 0) < n for key, n in un.items())):
            return 0
        res["gold"] -= gold_cost
        res["wood"] -= wood_need
        _spend_ifct(ability, res)  # WNo :32097 Lv += Pv
        if charge:
            res["chct"] = charges(res) - charge
        for key, n in un.items():
            for _ in range(n):
                army.pop(next(i for i, attacker in enumerate(army) if attacker.raw == key))
        for raw, n in out:
            army.extend(make_attacker(raw) for _ in range(n))
        if on_apply is not None:
            on_apply(ability, out)
        return 1
    return 0


BOSSLOG: dict = {}


def _avg_dmg(a) -> float:
    return a.dmg + UP.bonus(a.raw, _LEVELS) + a.dice * (a.sides + 1) / 2


def item_pool(ctx) -> dict:
    """Per-player item pools (WN normal / pN unique); an entry disappears once claimed (Vvo swap-remove)."""
    if not hasattr(ctx, 'item_pool_sets'):
        ctx.item_pool_sets = {'normal': list(ITEM_POOL_NORMAL), 'unique': list(ITEM_POOL_UNIQUE)}
    return ctx.item_pool_sets


def myo(ctx, item: str) -> bool:
    """myo: search the normal pool first, then the unique pool; a claim removes the entry, so each item lands once.
    Map evo :15225-:15229 (called from myo :15261) also SaveBoolean(vN,...,true); the env tracks that as item_flags."""
    pools = item_pool(ctx)
    for name in ('normal', 'unique'):
        if item in pools[name]:
            pools[name].remove(item)
            from ordr.item_flags import grant
            grant(ctx, item)
            return True
    return False


def story6_item_roll(rng, ctx) -> bool:
    """h9Q story-6 reward: `if Mto(1,$64)<=5 then` myo(AI00); AI00 is a UNIQUE-pool item (A0KM = attack speed)."""
    if rng.randint(1, 100) > STORY6_ITEM_ROLL_PCT or not myo(ctx, 'AI00'):
        return False
    ctx.item_as = getattr(ctx, 'item_as', 0.0) + STORY6_ITEM_AS
    return True


def story4_item_grant(rng, ctx) -> bool:
    """Story-4 reward: `if Mto(1,$64)<=5 then` myo(AI02). A0NX is ACac level 1 with Cac1=0.14, i.e. +14% attack damage."""
    if rng.randint(1, 100) > STORY_ITEM_ROLL_PCT or not myo(ctx, 'AI02'):
        return False
    ctx.item_dmg = getattr(ctx, 'item_dmg', 0.0) + STORY4_ITEM_ADMG
    return True


def story5_item_grant(rng, ctx) -> bool:
    """Story-5 reward: `if Mto(1,$64)<=5 then` myo(AI03). A0O0 is an AHad aura, Had1=-6.0 at aare=1850 vs enemies."""
    if rng.randint(1, 100) > STORY_ITEM_ROLL_PCT or not myo(ctx, 'AI03'):
        return False
    from ordr.data_skills import _aura
    au = _aura(STORY5_ITEM_ABILITY)
    if au is None:
        return False
    ctx.item_auras = tuple(getattr(ctx, 'item_auras', ())) + (au,)
    return True


def line_gold_item_grant(rng, ctx) -> bool:
    """Any story roll that lands AI13 doubles line-kill gold and adds 2 lumber stock."""
    if rng.randint(1, 100) > STORY_ITEM_ROLL_PCT or not myo(ctx, LINE_GOLD_ITEM):
        return False
    ctx.line_gold_mult = getattr(ctx, 'line_gold_mult', 0.0) + LINE_GOLD_ITEM_BONUS
    ctx.wood_stock = getattr(ctx, 'wood_stock', 0) + LUMBER_STOCK_ITEM_BONUS
    return True


def add_a11s(ctx, delta: int) -> None:
    """One cited `lp` write (:14691, :15221, :22012, :27577, :51648, :51659). lp itself is uncapped."""
    ctx.a11s_level = getattr(ctx, 'a11s_level', STARTING_A11S_LEVEL) + delta


def add_a11s_recipe(ctx, ability: str, outputs) -> None:
    """The lp writes a completed fusion performs: its chat-handler delta plus fNo for created h041/h048."""
    delta = a11s_recipe_delta(ability, outputs)
    if delta:
        add_a11s(ctx, delta)


def add_a11s_unit(ctx, raw: str) -> None:
    """fNo's enter-region condition (:51647-:51659) pays for each created h041 (aokiji) or h048 (perona)."""
    delta = A11S_UNIT_GROWTH.get(raw)
    if delta:
        add_a11s(ctx, delta)


def dig_item(rng, ctx):
    """jyo: 90% of digs draw a random index from the normal pool, else the unique pool; forced normal when unique empty."""
    pools = item_pool(ctx)
    roll = rng.randint(1, 100)
    use_normal = (roll <= DIG_NORMAL_PCT and pools['normal']) or not pools['unique']
    name = 'normal' if use_normal else 'unique'
    if not pools[name]:
        return None
    item = pools[name].pop(rng.randint(0, len(pools[name]) - 1))
    from ordr.item_flags import grant
    grant(ctx, item)  # dig :56191-:56193 SaveBoolean(vN,...,true) before Gvo
    apply_item_effect(ctx, item)
    return item


def apply_item_effect(ctx, item: str) -> None:
    """Gvo branches for the items whose magnitudes are decoded; others stay unapplied rather than guessed."""
    if item == 'AI00':
        ctx.item_as = getattr(ctx, 'item_as', 0.0) + STORY6_ITEM_AS
    elif item == 'AI02':
        ctx.item_dmg = getattr(ctx, 'item_dmg', 0.0) + STORY4_ITEM_ADMG
    elif item == 'AI03':
        from ordr.data_skills import _aura
        au = _aura(STORY5_ITEM_ABILITY)
        if au is not None:
            ctx.item_auras = tuple(getattr(ctx, 'item_auras', ())) + (au,)
    elif item == 'AI10':
        ctx.search_cooldown = SEARCH_COOLDOWN_LV2
    elif item == 'AI20':  # Gvo :15220-:15222 `set lp[mvo]=lp[mvo]+5`
        add_a11s(ctx, A11S_ITEM_GROWTH[item])
    elif item == LINE_GOLD_ITEM:
        ctx.line_gold_mult = getattr(ctx, 'line_gold_mult', 0.0) + LINE_GOLD_ITEM_BONUS
        ctx.wood_stock = getattr(ctx, 'wood_stock', 0) + LUMBER_STOCK_ITEM_BONUS


def story7_item_grant(rng, ctx) -> bool:
    """Story-7 reward: `if Mto(1,$64)<=5 then` myo(AI10) - a NORMAL-pool item, levelling A05D to 2 (search 80s)."""
    if rng.randint(1, 100) > STORY_ITEM_ROLL_PCT or not myo(ctx, 'AI10'):
        return False
    ctx.search_cooldown = SEARCH_COOLDOWN_LV2
    return True


def story_walk_seconds(army) -> float | None:
    """Cited-route story duty cost; None when every unit is immobile."""
    from ordr.portals import story_engage_seconds
    speeds = [s for s in (_speed(a.raw) for a in army) if s > 0]
    if not speeds:
        return None
    return story_engage_seconds(0, min(speeds))


DECISION_INTERVAL = 5.0  # env step_mode='event' decision grid in combat seconds. Model choice, NOT a map rule.


class LineRow(list):
    """A line unit: [hp, armor, speed, position_x, boss_raw] plus the A11S level it was stamped with.

    The map stamps `lp[m0o]` onto every unit it creates in a lane (:52244/:52245 and :52301/:52324), and a unit
    that is already in the lane keeps its level when its owner's `lp` moves later. The level therefore lives on
    the row, not on the round. It is a plain attribute, not a column, so a row still reprs and compares as the
    five-element list every existing fixture and snapshot hashes.
    """

    __slots__ = ('a11s', 'a9a1')

    def __init__(self, values, a11s: int, a9a1: int = 1):
        super().__init__(values)
        self.a11s = a11s
        self.a9a1 = a9a1

    def __repr__(self):
        return list.__repr__(self)


class RoundCombat:
    """One combat round split into start (constructor) / advance_to(t) / finish().

    Bit-identical to the former monolithic simulate_round_combat: the same tick grid (t=0, dt, 2dt, ...), the same
    per-tick operation order and RNG draws. advance_to(t_stop) runs every remaining tick with tick time < t_stop
    (clamped to the round length); finish() writes back ctx scalars and boss bookkeeping exactly once.
    Round-scoped state lives on this object between calls; ctx scalars (graduated, story_k, deaths, ...) are only
    written by finish(). Mutable ctx containers (res, line, army, procs) are shared and update live.
    """

    def __init__(self, ctx):
        self.ctx = ctx
        self.finished = False
        self.aborted = False
        self.loop_done = False
        r = self.r = ctx.r
        difficulty = self.difficulty = ctx.difficulty
        self.t = 0.0  # next tick time (tick grid t=0, dt, 2dt, ...)
        self.requested = 0.0  # latest advance_to target; targets may not go backwards
        self.length = 0.0
        if r == 50 and difficulty in (Difficulty.HARD, Difficulty.HELL, Difficulty.GOD, Difficulty.NIGHTMARE):
            # M0o (Dk==50, gp only): set wp[u0o]=0 then AUt(Player,Gp) grants Gp e015 전설위습. wp is the live death
            # counter (init `set wp[Aoo]=20`, decremented in n0o), so this is a RESET TO 0 - the next overflow at round 50+
            # is an immediate loss - not a grant of fresh lives.
            ctx.deaths = 0
            for _ in range(WISP_GRANT[difficulty]):
                raw = ctx.rng.choice(legend_pool())
                ctx.army.append(make_attacker(raw))
                add_a11s_unit(ctx, raw)  # fNo :51648: cW holds h041, so a legend draw of it pays +10
        self.dt = ctx.dt
        self.rng = ctx.rng
        self.army = ctx.army
        self.res = ctx.res
        self.line = ctx.line
        self.levels = ctx.levels
        # A11S line-damage level: per-player `lp` starts at 21 (:57269) and every line unit is stamped with it when
        # created (:52244 `set X0o=lp[m0o]` / :52245 SetUnitAbilityLevel, :52301/:52324 in l0o). Units already in the
        # lane keep the level they were stamped with, so each line row carries its own ability level and `lp` moves
        # by the cited writes below. The scale the map reads is clamped to A11S's 46 levels (w3a `alev`).
        self.a11s_level = getattr(ctx, 'a11s_level', STARTING_A11S_LEVEL)
        self.have_r00h = ctx.have_r00h
        self.research_gold = ctx.research_gold
        self.researched = ctx.researched
        self.procs = ctx.procs
        self.config = ctx.config
        self.story_enabled = ctx.story_enabled
        # o0o (:62223) is a yk condition (:84034); H0o (:14324) evaluates yk on its `ak==1` branch - after the round's
        # combat - and does not reassign Dk there, so ffo==35 is the END of round 35, not its start. Record the
        # deadline as due here and evaluate it in finish() against the POST-combat story_k.
        self.deadline_due = (r == 35 and ctx.story_enabled and difficulty in STORY_DEADLINE
                             and ctx.story_k < STORY_DEADLINE[difficulty])
        self.story_k = ctx.story_k
        self.story_hp = ctx.story_hp
        self.story_arm = ctx.story_arm
        self.story_damage = ctx.story_damage
        self.story_rewards = ctx.story_rewards
        self.story_done = ctx.story_done
        self.select_wisps = ctx.select_wisps
        self.pending_wisps = ctx.pending_wisps
        self.specials_got = ctx.specials_got
        self.uncommons_got = ctx.uncommons_got
        self.graduated = ctx.graduated
        self.high = ctx.high
        self.high_t = ctx.high_t
        self.high_won = ctx.high_won
        self.cheap = ctx.cheap
        self.cheap_t = ctx.cheap_t
        self.gambles = ctx.gambles
        self.wood_stock = ctx.wood_stock
        self.rare_left = ctx.rare_left
        self.boss_left = ctx.boss_left
        self.max_count = ctx.max_count
        self.deaths = ctx.deaths
        self.lost = ctx.lost
        self.boss_timeout = ctx.boss_timeout
        self.here = ctx.here
        army = self.army; res = self.res; levels = self.levels
        self.spawns = list(round_units(r, difficulty)); n_spawn = len(self.spawns)
        self.spawn_i = 0  # spawns already appended to the line; the boss is always created first
        self.boss_raw = boss_raw = read_boss_unit_ids((UNPACK / "war3map-recovered.j").read_bytes()).get(r) if ((r <= 50 and r % 10 == 0) or (r > 50 and r % 5 == 0)) else None
        if boss_raw:
            if not hasattr(ctx, "boss_hp_initial") or ctx.boss_hp_initial is None:
                ctx.boss_hp_initial = {}
            # boss_left (:1652) sums the rows tagged with boss_raw, so the initial is the boss row alone: the
            # boss is created before the wave (:52238 then :52265) and is the only unit on a pre-50 %10 round.
            ctx.boss_hp_initial[r] = self.spawns[0][0]
        self.check_t = SPAWN_TICK * (n_spawn + 1) + CHECK_DELAY  # max_count diagnostic sample time
        auto_research = getattr(ctx, "auto_research", getattr(ctx, "control_mode", "legacy") != "policy")
        self.auto_shop = getattr(ctx, "auto_shop", getattr(ctx, "control_mode", "legacy") != "policy")
        if not hasattr(ctx, "combat_mandatory_gold_delta"):
            ctx.combat_mandatory_gold_delta = 0
        if not hasattr(ctx, "combat_mandatory_wood_delta"):
            ctx.combat_mandatory_wood_delta = 0
        if not hasattr(ctx, "combat_auto_gold_delta"):
            ctx.combat_auto_gold_delta = 0
        if not hasattr(ctx, "combat_auto_wood_delta"):
            ctx.combat_auto_wood_delta = 0
        if auto_research:
            _g0, _w0 = res["gold"], res["wood"]
            self.researched += buy_upgrades(army, res, levels, self.have_r00h, self.research_gold)
            ctx.combat_auto_gold_delta += res["gold"] - _g0
            ctx.combat_auto_wood_delta += res["wood"] - _w0
        _LEVELS.clear(); _LEVELS.update(levels)
        BOSSLOG.clear()
        self.ub = {}; self.aura_dirty = True; self.auras = {}; self.bpos = {}
        self._multi_cache = {_r: multi_targets(_r) for _r in {a.raw for a in army}}
        self.length = float(round_seconds(r)); self.t = 0.0; self.next_spawn = SPAWN_TICK
        self.cap_t = 0.0  # next n0o evaluation on the map's 0.5s grid (round start included)
        self.checked = False  # max_count diagnostic sample (one read per round, not a cap gate)
        self.story_need = story_walk_seconds(army) if self.config.story_track == 'cited-route' else None
        for a in army:
            a.ready = 0.0
        # Policy (not a map rule): in the real map the player physically sends part of the army into the
        # story zone, so those units fight the story instead of the lane. Only the difficulties that carry
        # a story deadline (hard+) need this, which keeps easy/normal bit-identical.
        self.story_force = set()
        if STORY_SPLIT > 0 and self.story_enabled and self.story_k < len(STORY) and difficulty in STORY_DEADLINE:
            def _rank(x):
                dps = unit_dps(x.raw, levels)
                sk = skills().get(x.raw)
                aoe = bool(sk is not None and getattr(sk, "radius", 0.0))
                # single-target damage is what the story wants; area damage is worth more on the 35-body lane
                return (dps if STORY_SPLIT_MODE == 'dps' else (dps * (0.5 if aoe else 1.5)))
            ranked = sorted(army, key=_rank, reverse=True)
            k = max(1, int(round(len(ranked) * STORY_SPLIT)))
            self.story_force = {id(x) for x in ranked[:k]}
        if not (self.t < self.length):
            self.loop_done = True

    def advance_to(self, t_stop):
        """Run every remaining tick whose tick time t satisfies t < min(t_stop, length)."""
        if self.finished:
            raise RuntimeError('round already finished')
        if t_stop < self.requested:
            raise ValueError(f'cannot advance backwards: {t_stop} < {self.requested}')
        self.requested = t_stop
        while not self.loop_done and self.t < t_stop:
            if self._tick():
                self.loop_done = True
                break
            if not (self.t < self.length):
                self.loop_done = True

    def _tick(self):
        """One former while-loop iteration. Returns True on the in-loop loss break."""
        ctx = self.ctx; r = self.r; difficulty = self.difficulty; dt = self.dt; rng = self.rng
        army = self.army; res = self.res; line = self.line; levels = self.levels; procs = self.procs
        config = self.config; here = self.here; boss_raw = self.boss_raw; ub = self.ub; bpos = self.bpos
        _multi_cache = self._multi_cache; story_force = self.story_force; t = self.t
        while self.spawns and self.next_spawn <= t:
            # Only the first spawn is the boss (`hp[Dk]` :52238 precedes the `mv[Dk]` wave at :52265), so boss
            # chase (:1415), the boss_left sum (:1652) and BOSS_REWARD (:1500) stay scoped to the boss instead
            # of tagging the whole post-50 wave as bosses.
            hp, arm, sp = self.spawns.pop(0)
            line.append(LineRow([hp, arm, sp, 0.0, boss_raw if self.spawn_i == 0 else None],
                                getattr(ctx, 'a11s_level', self.a11s_level)))
            self.spawn_i += 1; self.next_spawn += SPAWN_TICK
        _cast_tick = getattr(ctx, 'cast_tick', None)
        if _cast_tick is not None:
            _cast_tick(self, t)  # step38 game clock: pending casts reach SPELL_EFFECT (autonomous only; compat has no hook)
        _sp_tick = getattr(ctx, 'spatial_tick', None)
        if _sp_tick is not None:
            _sp_tick(self, t, dt)  # opt-in spatial mode: unit movement over [t, t+dt) before this tick's attacks (no RNG)
        _sp_skip = getattr(ctx, 'spatial_skip', None)
        _sp_known = getattr(ctx, 'spatial_known_xy', None)
        if not self.checked and t >= self.check_t:
            # max_count is a DIAGNOSTIC sample, not the peak: it is read once, one spawn tick after the wave is
            # out, exactly as before this change (the recorded round-split fixtures pin it). The cap itself no
            # longer lives here - see the 0.5s cadence below.
            self.checked = True
            self.max_count = max(self.max_count, len(line))
        # CAP CADENCE. n0o (:29287-:29346) is NOT a per-round sample; the map evaluates it many times per
        # round, and every evaluation while over the cap spends a death credit:
        #   * once at round start: H0o evaluates bk (:14331), `Condition(Fvt)` (:84036) is U0o, which calls
        #     n0o (:29348) and then `call DisableTrigger(Rk)` (:29349);
        #   * at the end of EVERY 0.5s spawn tick: l0o (:58329) and g0o (:52306) both end with
        #     `call TriggerEvaluate(WQ)`, and WQ runs n0o via `Condition(jH)` (:84039, `jH=function n0o`
        #     :79521) on the 0.5s spawn timer (`call TimerStart(Kk,.5,true,SH)` :28079); nothing ever calls
        #     DisableTrigger(WQ);
        #   * and every 0.5s for the REST of the round once spawning ends: the Tk==0 tick pauses Kk and
        #     evaluates nQ (:58279-:58282) -> s0o `call EnableTrigger(Rk)` (:69246), and Rk keeps firing
        #     (`call TriggerAddAction(Rk,jH)` :16551, `call TriggerRegisterTimerEvent(Rk,.5,true)` :16553)
        #     until U0o disables it at the next round start (:29349).
        # Every one of those sites sits on the same 0.5s grid, so the check is a continuous 0.5s cadence for
        # the whole round - not one sample near the end of spawning.
        # n0o has no per-round guard: `if iv[v0o]>=Xp then` (:29300) does `set wp[v0o]=wp[v0o]-1` (:29318) and
        # loses at zero (:29319-:29322), so an over-cap line burns all 20 credits in about 10 seconds.
        if t + 1e-9 >= self.cap_t:
            self.cap_t += SPAWN_TICK
            if len(line) >= unit_count_limit(difficulty, r):
                self.deaths -= 1
                if self.deaths <= 0:
                    self.lost = True; return True
        for u in line:
            u[3] += u[2] * dt
        story_gate = False
        if self.story_enabled and self.story_k < len(STORY):
            if config.story_track == 'cited-route':
                need = self.story_need
                if need is not None:
                    ctx.story_travel = getattr(ctx, 'story_travel', 0.0) + dt
                    story_gate = ctx.story_travel >= need
            else:
                story_gate = rng.random() < STORY_DUTY
        ds_common = None
        if line:
            _station = getattr(ctx, 'station_of', None)
            ds_common = [math.dist(pos_at(u[3]), here) for u in line]
            ds = ds_common
            if self.aura_dirty:
                self.auras = {}
                if DATA_SKILLS:
                    for a in army:
                        for au in unit_data_skills().get(a.raw, ((), (), ()))[1]:
                            self.auras[au.ability] = au
                for au in getattr(ctx, 'item_auras', ()):
                    self.auras[au.ability] = au
                self.aura_dirty = False
            auras = self.auras
            chase = CHASE_BOSS and boss_raw is not None
            if chase:
                lp_ = [pos_at(u[3]) for u in line]
                bi = next((k for k, u in enumerate(line) if len(u) > 4 and u[4] == boss_raw), None)
            for a in army:
                if not line:
                    break
                if unit_in_warehouse(a):
                    continue  # A0TJ 창고: WNF holdposition off-lane; no lane attack
                if id(a) in getattr(ctx, '_hidden_air_raid', ()):
                    continue  # cited-air 히든미션: air units are off-lane raiding
                if _sp_skip is not None and _sp_skip(a):
                    continue  # spatial: walking units / units in the story zone make no lane attack (model choice)
                if story_gate and id(a) in story_force:
                    continue  # detached units only leave the lane once the story is actually engaged
                _kxy = _sp_known(a) if _sp_known is not None else None
                if chase and _kxy is not None:
                    # spatial contract: a known-position unit does not auto-chase (no cited native/player chase);
                    # it attacks the boss (or nearest unit) only when in range from where it actually stands
                    i = bi if bi is not None else min(range(len(line)), key=lambda k: math.dist(lp_[k], _kxy))
                    if math.dist(_kxy, lp_[i]) > a.rng or a.ready > t:
                        continue
                elif chase:  # A21: boss-round micro, units walk (umvs) toward the boss and attack in range
                    i = bi if bi is not None else min(range(len(line)), key=lambda k: math.dist(lp_[k], bpos.get(id(a), here)))
                    me = bpos.get(id(a), here); d = math.dist(me, lp_[i])
                    if d > a.rng:
                        step = min(_speed(a.raw) * dt, d - a.rng)
                        bpos[id(a)] = (me[0] + (lp_[i][0] - me[0]) * step / d, me[1] + (lp_[i][1] - me[1]) * step / d)
                        if d - step > a.rng + 1e-6:  # E7: a unit that closes to range this tick may attack (no chase-lock)
                            continue
                    if a.ready > t:
                        continue
                else:
                    if a.ready > t:
                        continue
                    _st = _station(a) if _station is not None else here
                    ds = [math.dist(pos_at(u[3]), _st) for u in line] if _station is not None else ds_common
                    i = min(range(len(line)), key=ds.__getitem__)
                    if ds[i] > a.rng:
                        continue
                if a.raw not in ub:
                    ub[a.raw] = UP.bonus(a.raw, levels)
                base = a.dmg + ub[a.raw] + sum(rng.randint(1, a.sides) for _ in range(a.dice))
                if DATA_SKILLS:
                    for h in unit_data_skills().get(a.raw, ((), (), ()))[0]:
                        if rng.random() < h.chance:
                            base = base * h.mult + h.bonus
                hit = base * armor_mult(line[i][1] + sum(au.armor for au in auras.values() if ds[i] <= au.radius)) * (1.0 + getattr(ctx, 'item_dmg', 0.0)) * damage_scale(effective_a11s_level(getattr(line[i], 'a11s', self.a11s_level)))
                a.ready = t + a.cd / (1.0 + getattr(ctx, 'item_as', 0.0))
                hits = {i: hit}
                _mt, _mrad = _multi_cache.get(a.raw, (0, 0.0))
                if _mt and _mrad:
                    _src = pos_at(line[i][3])
                    _extra = 0
                    for j, v in enumerate(line):
                        if _extra >= _mt:
                            break
                        if j == i:
                            continue
                        if math.dist(pos_at(v[3]), _src) <= _mrad:
                            hits[j] = hits.get(j, 0) + hit
                            _extra += 1
                sk = attacker_skill(a, skills(), config.trait_effect_track)
                if sk and rng.random() < sk.chance:  # tLt -> OcF handler (A16)
                    procs[0] += 1
                    if sk.radius and getattr(sk, 'roll_once', False):
                        tp = pos_at(line[i][3])
                        _in = [j for j, v in enumerate(line) if math.dist(pos_at(v[3]), tp) <= sk.radius]
                        for j, amt in zip(_in, proc_area_damage(sk, [line[j][1] for j in _in], config, getattr(ctx, 'yto_state', None))):
                            hits[j] = hits.get(j, 0) + amt
                    elif sk.radius:
                        tp = pos_at(line[i][3])
                        sec = getattr(sk, "secondary", 0.0)
                        for j, v in enumerate(line):
                            if math.dist(pos_at(v[3]), tp) <= sk.radius:
                                if not sec:
                                    hits[j] = hits.get(j, 0) + proc_combat_damage(sk, v[1], config, getattr(ctx, 'yto_state', None))
                                elif j == i:
                                    hits[j] = hits.get(j, 0) + proc_combat_damage(sk, v[1], config, getattr(ctx, 'yto_state', None)) + proc_amount(sec, sk.spell, v[1], config, getattr(sk, 'secondary_type', None))
                                else:
                                    hits[j] = hits.get(j, 0) + proc_amount(sec, sk.spell, v[1], config, getattr(sk, 'secondary_type', None))
                    else:
                        hits[i] += proc_combat_damage(sk, line[i][1], config, getattr(ctx, 'yto_state', None))
                if DEBUG and chase and bi is not None and i == bi:
                    BOSSLOG.setdefault(a.raw, [0, 0, t, t])[0] += hits[i]; BOSSLOG[a.raw][1] += 1; BOSSLOG[a.raw][3] = t
                for j in sorted(hits, reverse=True):
                    line[j][0] -= hits[j]
                    if line[j][0] <= 0:
                        dead = line.pop(j); ds.pop(j)
                        _evo = getattr(ctx, 'evolution_kill', None)
                        if _evo is not None:
                            _evo(getattr(dead, 'a9a1', 1))
                        if chase:
                            lp_.pop(j)
                            bi = next((k for k, u in enumerate(line) if len(u) > 4 and u[4] == boss_raw), None)
                        if len(dead) > 4 and dead[4] in BOSS_REWARD:
                            bg, bw, bt = BOSS_REWARD[dead[4]]; res["gold"] += bg; res["wood"] += bw; ctx.combat_mandatory_gold_delta += bg; ctx.combat_mandatory_wood_delta += bw
                            self.have_r00h = self.have_r00h or bt == "R00H"
                            if dead[4] == "o01V":
                                ctx.search_unlocked = True
                                ctx.dig_stack = min(DIG_STACK_MAX, getattr(ctx, 'dig_stack', 0) + 1)
                        if rng.randint(1, 4) == 3:
                            _kg = int(int(1 + 2 * (r / 5) + 3 * (r / 6) - r / 10) * 2 * (1.0 + getattr(ctx, 'line_gold_mult', 0.0)))
                            res["gold"] += _kg; ctx.combat_mandatory_gold_delta += _kg
        # The map spawns story stage 1 from its init path (r7F -> TriggerEvaluate(RF,11,0)) and advances
        # each stage from its own unit's damage event, so story duty never waits for the lane to be empty.
        _sp_story = getattr(ctx, 'spatial_story_xy', None)
        _sp_kxy = getattr(ctx, 'spatial_known_xy', None)
        story_units = []
        _sp_mode = getattr(ctx, 'spatial_story_mode', None)
        if story_gate and _sp_mode != 'exclusive':  # exclusive: no legacy abstract hits on the single Oc entity
            story_units = [(a, 'hidden') for a in army
                           if not (story_force and id(a) not in story_force) and not (_sp_kxy and _sp_kxy(a) is not None)]
        if _sp_story and self.story_enabled and self.story_k < len(STORY):
            # Step 14: units physically in the story zone (portal snap / fixture) hit the single Oc entity from their
            # known xy when in range (center distance; collision unverified). Unknown-position units keep the hidden gate.
            for a in army:
                _xy = _sp_story(a)
                if _xy is not None and math.dist(_xy, STORY_OC_CENTER) <= a.rng:
                    story_units.append((a, 'spatial'))
        if story_units:
            if self.story_hp is None:
                self.story_hp, self.story_arm = story_stats(self.story_k, difficulty)
                ctx.story_stage_dmg0 = self.story_damage  # stage spawn: credit (b7F wY) starts from 0
            for a, _src in story_units:
                if a.ready > t:
                    continue
                if _sp_story:
                    ctx.story_attrib.append((getattr(a, 'uid', None), _src, round(t, 1), _sp_mode))
                    ctx.story_counters['spatial' if _src == 'spatial' else 'legacy_abstract'] += 1
                if a.raw not in ub:
                    ub[a.raw] = UP.bonus(a.raw, levels)
                base = a.dmg + ub[a.raw] + sum(rng.randint(1, a.sides) for _ in range(a.dice))
                if DATA_SKILLS:
                    for h in unit_data_skills().get(a.raw, ((), (), ()))[0]:
                        if rng.random() < h.chance:
                            base = base * h.mult + h.bonus
                damage = base * armor_mult(self.story_arm)
                self.story_hp -= damage; self.story_damage += damage; a.ready = t + a.cd / (1.0 + getattr(ctx, 'item_as', 0.0))
                sk = attacker_skill(a, skills(), config.trait_effect_track)
                if sk and rng.random() < sk.chance:
                    damage = proc_combat_damage(sk, self.story_arm, config)
                    self.story_hp -= damage; self.story_damage += damage
                if self.story_hp <= 0:
                    story_k = self.story_k
                    if story_payout_table(config.story_track, _sp_mode) == 'STAGES':
                        self._source_story_reward(story_k, ctx, rng, army, res, r, t, difficulty)
                        break
                    _, g, w, sw, mg, mr, ms, n16, n17 = STORY[story_k]
                    res["gold"] += g + mg; res["wood"] += w; self.select_wisps += sw + ms; self.pending_wisps += mr; ctx.combat_mandatory_gold_delta += g + mg; ctx.combat_mandatory_wood_delta += w
                    for _ in range(n16): army.append(make_attacker(rng.choice(pool("oS"))))
                    e17 = n17 + (STORY3_E017 if story_k == 2 else 0)
                    self.story_rewards['gold'] += g + mg; self.story_rewards['wood'] += w
                    self.story_rewards['select_wisps'] += sw + ms; self.story_rewards['random_wisps'] += mr
                    self.story_rewards['specials'] += n16; self.story_rewards['uncommons'] += e17
                    for _ in range(e17): army.append(make_attacker(rng.choice(pool("KE"))))
                    done_k = story_k
                    self.story_done.append((story_k, r, round(t, 1))); self.story_k = story_k + 1; self.story_hp = None; ctx.story_travel = 0.0
                    if done_k == 3 and self.story_enabled:
                        story4_item_grant(rng, ctx)
                    if done_k == 4 and self.story_enabled:
                        story5_item_grant(rng, ctx)
                    if done_k == 5 and self.story_enabled:
                        story6_item_roll(rng, ctx)
                    if done_k == 6 and self.story_enabled:
                        story7_item_grant(rng, ctx)
                    # H0AW tickets are granted only by the eight achievement handlers that call IUt
                    # (I4F, C5o, gtQ, Z4F, W2F, EoQ, fwt, r8F); story completions never call it.
                    self.specials_got += n16; self.uncommons_got += e17
                    break
        if not self.graduated:
            if self.high < HIGH_STOCK and t - self.high_t >= HIGH_RESTOCK:
                self.high += 1; self.high_t = t
            if self.auto_shop and self.high and res["gold"] >= HIGH_COST:
                if self.high == HIGH_STOCK:
                    self.high_t = t
                self.high -= 1; res["gold"] -= HIGH_COST
                won = high_gamble(rng); res["gold"] += won; self.high_won += won
                ctx.combat_auto_gold_delta += won - HIGH_COST
                if self.high_won >= HIGH_CAP:
                    self.graduated = True  # Loo: shop replaced by h08C (no h06F/H0AZ)
        if not self.graduated and self.cheap < 1 and t - self.cheap_t >= CHEAP_RESTOCK:
            self.cheap = 1
        if self.auto_shop and not self.graduated and self.cheap and res["gold"] >= CHEAP_COST:
            self.cheap = 0; self.cheap_t = t
            _cg = cheap_gamble(rng) - CHEAP_COST
            res["gold"] += _cg
            ctx.combat_auto_gold_delta += _cg
        self.t = t + dt
        return False

    def _source_story_reward(self, story_k, ctx, rng, army, res, r, t, difficulty):
        """Step 16 spatial-exclusive: one kill -> one source reward (ordr.story_rewards) -> next stage once."""
        from ordr import story_rewards as SR
        st = SR.STAGES[story_k]; rw = self.story_rewards
        max_life = story_stats(story_k, difficulty)[0]
        credit = min(max(0.0, self.story_damage - getattr(ctx, 'story_stage_dmg0', 0.0)), max_life)  # b7F clamp, P0 only
        pct = SR.contribution_pct(credit, max_life); sm = SR.threshold_sm(1)  # single active user modelled
        got = dict(gold=0, wood=0, e018=0, yEt=0, e016=0, e017=0, IUt=0, e019=0, e01A=0)
        for part in (st['all'],):
            for k_, v in part.items():
                got[k_] = got.get(k_, 0) + v
        if st.get('roll'):
            {'AI03': story5_item_grant, 'AI00': story6_item_roll, 'AI02': story4_item_grant}[st['roll']](rng, ctx)
        thr = None
        if st['thr']:
            ok = SR.threshold_met(pct, sm); thr = (st['thr'][0], ok, sm)
            if ok:
                got[st['thr'][0]] += 1
        mvp = SR.mvp_index([(0, credit)])
        if mvp == 0:
            for k_, v in st['mvp'].items():
                got[k_] += v
        res['gold'] += got['gold']; res['wood'] += got['wood']
        ctx.combat_mandatory_gold_delta += got['gold']; ctx.combat_mandatory_wood_delta += got['wood']
        if getattr(ctx, 'profile', None) == 'autonomous':
            # step37: DUt (:4734-:4743) creates e016/e017/e019 as units the player walks into their open rects
            # (dxF :49768 at Fc, BjF :7150 at gc, ikF :55269 at uc), so in the autonomous profile they are HELD and
            # opened by the policy (open_e016/open_e017/open_e019), never instantly.
            self.select_wisps += got['e018']; self.pending_wisps += got['yEt']
            ctx.held_e01A = getattr(ctx, 'held_e01A', 0) + got['e01A']  # step38: e01A is a unit walked into mc/Gc/rc
            ctx.held_e016 = getattr(ctx, 'held_e016', 0) + got['e016']
            ctx.held_e017 = getattr(ctx, 'held_e017', 0) + got['e017']
            ctx.held_e019 = getattr(ctx, 'held_e019', 0) + got['e019']
        else:
            self.select_wisps += got['e018'] + got['e019'] + got['e01A']; self.pending_wisps += got['yEt']
            for _ in range(got['e016']): army.append(make_attacker(rng.choice(pool("oS"))))
            for _ in range(got['e017']): army.append(make_attacker(rng.choice(pool("KE"))))
        if got['IUt']:
            ctx.h0aw_tickets = min(H0AW_CAP, getattr(ctx, 'h0aw_tickets', 0) + got['IUt'])
        se = SR.stage_side_effects(story_k)
        for tech in se['techs']:
            ctx.techs.add(tech)
        if se['hero_xp_per_story_group_unit']:
            ctx.story_hero_xp = getattr(ctx, 'story_hero_xp', 0) + int(se['hero_xp_per_story_group_unit'])
        if se['permanent_ability']:
            ctx.story_hero_ability = se['permanent_ability']
        rw['gold'] += got['gold']; rw['wood'] += got['wood']; rw['select_wisps'] += got['e018'] + got['e019'] + got['e01A']; rw['random_wisps'] += got['yEt']
        rw['specials'] += got['e016']; rw['uncommons'] += got['e017']
        rw['all_player_yEt'] = rw.get('all_player_yEt', 0) + st['all'].get('yEt', 0)
        rw['mvp'] = 'P0' if mvp == 0 else None; rw['threshold'] = thr; rw['contribution_pct'] = pct
        rw['unmodelled'] = list(rw.get('unmodelled', [])) + list(st.get('unmodelled', ()))
        rw['source'] = st['fn']
        self.specials_got += got['e016']; self.uncommons_got += got['e017']
        self.story_done.append((story_k, r, round(t, 1))); self.story_k = story_k + 1; self.story_hp = None; ctx.story_travel = 0.0

    def finish(self):
        if self.finished:
            raise RuntimeError('round already finished')
        if not self.loop_done:
            raise RuntimeError('finish() before the round loop completed; call advance_to(length) first')
        self.finished = True
        if self.aborted:
            return
        ctx = self.ctx; r = self.r; line = self.line; boss_raw = self.boss_raw; length = self.length
        high_t = self.high_t; cheap_t = self.cheap_t
        high_t -= length; cheap_t -= length  # E8: shop restock clocks are game time, not round-local
        if DEBUG and boss_raw:
            alive = [u for u in line if len(u) > 4 and u[4] == boss_raw]
            raw = sum(_avg_dmg(a) / a.cd for a in self.army)
            print("  bosslog", sorted(((round(v[0]), v[1], round(v[2], 1), round(v[3], 1), k, _speed(k), make_attacker(k).rng) for k, v in BOSSLOG.items()), reverse=True)[:12], "n_army_types", len({a.raw for a in self.army}))
            print(f"r{r} boss_hp_left={alive[0][0] if alive else 0:.0f} gold={self.res['gold']} wood={self.res['wood']} grad={self.graduated}")
        lost = self.lost; boss_timeout = self.boss_timeout
        if boss_raw:
            self.boss_left[r] = round(sum(u[0] for u in line if len(u) > 4 and u[4] == boss_raw))
        if not lost and boss_raw and any(len(u) > 4 and u[4] == boss_raw for u in line):
            boss_timeout = True
            if BOSS_TIMEOUT_DEFEAT:
                lost = True
        if self.deadline_due and self.story_k < STORY_DEADLINE[self.difficulty]:
            # Round 35 ended with rv still <= 9/11/12/13 (story_k < threshold): `set lk=lk+1` + Xlo for every player.
            # self.story_k is the post-combat count, so a stage cleared DURING round 35 survives.
            lost = True
            self.aborted = True
        ctx.have_r00h = self.have_r00h
        ctx.researched = self.researched
        ctx.story_k = self.story_k
        ctx.story_hp = self.story_hp
        ctx.story_arm = self.story_arm
        ctx.story_damage = self.story_damage
        ctx.select_wisps = self.select_wisps
        ctx.pending_wisps = self.pending_wisps
        ctx.specials_got = self.specials_got
        ctx.uncommons_got = self.uncommons_got
        ctx.graduated = self.graduated
        ctx.high = self.high
        ctx.high_t = high_t
        ctx.high_won = self.high_won
        ctx.cheap = self.cheap
        ctx.cheap_t = cheap_t
        ctx.max_count = self.max_count
        ctx.deaths = self.deaths
        ctx.lost = lost
        ctx.boss_timeout = boss_timeout


def simulate_round_combat(ctx):
    """Resolve one existing combat round, including in-combat shops (compat wrapper over RoundCombat).

    Does not increment ctx.r. Mutates ctx in place. Same grain as the inner body of run_easy_episode.
    """
    rc = RoundCombat(ctx)
    rc.advance_to(float('inf'))
    rc.finish()


def run_easy_episode(seed: int, difficulty: Difficulty = Difficulty.EASY, dt: float = 0.1, *, config: FidelityConfig | None = None) -> EpisodeResult:
    from ordr.env import EpisodeEnv
    from ordr.legacy_drivers import play_current_heuristic
    env = EpisodeEnv()
    env.reset(seed, difficulty=difficulty, dt=dt, config=config)
    return play_current_heuristic(env)
