"""Linear softmax policy over fail-closed legal actions.

Features are built only from the current observation and action identity /
cited available costs. No future rolls, plan targets, or DPS scores.
"""
from __future__ import annotations

import json
import math
from pathlib import Path

import numpy as np

from ordr import episode as ep
from ordr import upgrades as UP
from ordr.env_smoke import legal_actions as base_legal_actions
from ordr.rules import Difficulty

STATIC_ACTIONS = (
    'noop',
    'advance',
    'buy_supply',
    'isekai_gamble',
    'select_wisp',
    'gamble_h06B',
    'gamble_h06C',
    'gamble_h06D',
    'gamble_h069',
    'sell_ship',
    'buy_wood',
    'buy_rare',
    'buy_h0az',
    'buy_h06f',
    'search',
    'dig',
)
ACTION_KINDS = STATIC_ACTIONS + ('fuse', 'research')
# Catalog v2: map-cited actions added AFTER v1 so every v1 feature keeps its index and meaning.
EXTRA_ACTIONS = ('buy_h0ax', 'buy_h0al')  # append-only
EXTRA_INDEX = {name: i for i, name in enumerate(EXTRA_ACTIONS)}
SCHEMA_VERSION = 28
# v19 (step35): the five slots that carried hand-computed DPS (ep.unit_dps: expected dice, cooldown division,
# expected skill/proc multipliers, round-HP need) are engineered prior knowledge, so their value is fixed at 0;
# names and indices are kept so the schema stays strictly append-only (old weights load unchanged and multiply 0). In their place v19 appends the raw
# damage the player sees: the w3u attack fields ua1b (base), ua1d (dice), ua1s (sides) of each unit type, shown as
# the range base+dice .. base+dice*sides, plus the researched bonus shown next to it (UP.bonus). Cooldown (ua1c) and
# range (ua1r) are NOT used: whether the 2.331 client shows them as numbers is engine UI knowledge outside the
# allowed sources. HP/armor are omitted: player units carry uhpm=10 + Avul and no udef override in the map data.
DEPRECATED_V19_SLOTS = ('action:out_strength_log', 'state:best_ready_power_log', 'state:best_ready_gap',
                        'state:power_need_ratio', 'state:round_deadline_pressure')
VISIBLE_STAT_FEATURES = ('action:out_dmg_min_log', 'action:out_dmg_max_log', 'state:army_dmg_min_log', 'state:army_dmg_max_log')  # v19
# v20 (step36): designer-tuned thresholds are removed from the state block. Their names/indices stay (append-only) and their
# value is fixed at 0: line_pressure (line / (20+2r)), line_near_cap (line >= cap-10), round_phase_late (41..50),
# round_phase_end (>50), army_deficit ((10+1.5r-army)/(10+1.5r)) and action:fuse_quota_hit (FUSE_QUOTA=4). The raw
# quantities they were built from are already observed as plain scaled values (state:round, state:line_count,
# state:army_size, state:deaths, state:line_over_cap = line/cap with cap from rules.unit_count_limit); v20 appends
# the remaining raw ones: the unit cap itself and the player's own fusions this round. Scale divisors are
# normalisation only (not thresholds). state:deaths_ratio stays: it is the observed lives value, linearly rescaled.
DEPRECATED_V20_SLOTS = ('state:line_pressure', 'state:line_near_cap', 'state:round_phase_late', 'state:round_phase_end',
                        'state:army_deficit', 'action:fuse_quota_hit')
RAW_V20_FEATURES = ('state:unit_cap', 'state:fuses_this_round')
# v21 (step37): e017 (안흔함위습) and e019 (희귀위습) are held units the player walks into their open rects (gc :81305 /
# uc :81307, spawned at Zc :81306 / Yc :81308), so opening is a policy action like open_wisp.
# e016 (story reward, opened by dxF :49768 on entering Fc :81282) joins them; story_stage / story_hp_frac are the Oc
# story unit the player sees on the map (stage spawned at Oc, its HP bar). v21 was introduced in this same step and no
# weights exist for it, so the list is still being defined (not a post-release mutation).
HELD_ITEM_ACTIONS = ('open_e017', 'open_e019', 'open_e016')
HELD_ITEM_INDEX = {n: i for i, n in enumerate(HELD_ITEM_ACTIONS)}
HELD_ITEM_FEATURES = (tuple(f'action:kind:{n}' for n in HELD_ITEM_ACTIONS)
                      + ('obs:held_e017', 'obs:held_e019', 'obs:held_e016', 'obs:story_stage', 'obs:story_hp_frac'))
# v22 (step38): the game clock. 'wait' advances combat to the next clock event (a pending cast reaching SPELL_EFFECT or a
# cooldown ending); obs pending_casts / on_cooldown are the casting bar and the greyed command buttons the player sees.
CLOCK_ACTIONS = ('wait',)
CLOCK_INDEX = {n: i for i, n in enumerate(CLOCK_ACTIONS)}
CLOCK_FEATURES = ('action:kind:wait', 'obs:pending_casts', 'obs:on_cooldown', 'action:target_casting')
# v22 (step38, same step, no weights exist yet): e01A 초월위습 is a held unit the player walks into mc / Gc / rc.
E01A_ACTIONS = ('open_e01A:mc', 'open_e01A:Gc', 'open_e01A:rc')
E01A_INDEX = {n: i for i, n in enumerate(E01A_ACTIONS)}
E01A_FEATURES = tuple(f'action:kind:{n}' for n in E01A_ACTIONS) + ('obs:held_e01A',)
# v23 (step38 item 3): 조합 아이템 (AI00/AI01/AI02) vN flags + ET02 Nv gate obs; Nv-setting traits A186/A0DE as action kinds.
ITEM_FLAG_IDS = ('AI00', 'AI01', 'AI02')  # the three ITEM recipe keys (ET07/ET02/A011)
NV_TRAIT_ACTIONS = ('A186', 'A0DE')
ITEM_FLAG_FEATURES = tuple(f'obs:item_flag:{i}' for i in ITEM_FLAG_IDS) + ('obs:nv',) + tuple(
    f'action:kind:trait:{t}' for t in NV_TRAIT_ACTIONS)
# v24 (step38 item 4): ALo random navi
# v25 (step38 item 5): exchange A0BV (유니크 아이템 발굴) / A0MA (랜덤유닛)
# v26 (step39 warehouse): 창고로 이동 / 창고 나가기 / 자동꺼내기
RANDOM_NAVI_FEATURES = ('action:kind:navi:random',)
RECYCLE_FEATURES = ('action:kind:recycle', 'obs:recycle_count_mod3', 'recycle:target_same_raw_count')  # v16 observed only
QUEST_SWAP_FEATURES = ('action:kind:quest_swap', 'obs:quest_swap_used', 'obs:quest_done_count', 'quest_swap:rounds_left_frac')  # v17 observed UI state only
QUEST_SLOT_FEATURES = ('quest_swap:slot_index', 'quest_swap:slot_code_index')  # v18: v17 features were identical across slots; observed slot + its shown code only
CPO_FEATURES = ('action:kind:navi:CPo:1', 'action:kind:navi:CPo:2', 'action:kind:navi:CPo:3', 'obs:unique_dig_stack', 'obs:navi_best_help')  # v15 observed only
GPO_FEATURES = ('action:kind:navi:gPo:1', 'action:kind:navi:gPo:2', 'action:kind:navi:gPo:3', 'obs:top_tier_count', 'obs:vv_paewang')  # v14 observed only
EXCHANGE_SPELLS = ('A0CI', 'A0EZ', 'A0DB', 'A0IY', 'A0JR')  # v13 PPO3 (frozen)
EXCHANGE_SPELLS_V25 = EXCHANGE_SPELLS + ('A0BV', 'A0MA')  # 유니크 아이템 발굴 / 랜덤유닛
ITEM5_EXCHANGE_FEATURES = tuple(f'action:kind:exchange:{a}' for a in ('A0BV', 'A0MA'))
WAREHOUSE_FEATURES = ('action:kind:warehouse:store', 'action:kind:warehouse:take', 'action:kind:warehouse:ao_toggle', 'obs:ao')  # 창고로 이동 / 창고 나가기 / 자동꺼내기
BERRY_SHOP_FEATURES = ('action:kind:berry_shop:skin', 'obs:berries')  # 베리 skin TDo
HIDDEN_FEATURES = ('action:kind:hidden',)  # 히든미션
PPO3_FEATURES = ('action:kind:navi:PPo:3',) + tuple(f'action:kind:exchange:{a}' for a in EXCHANGE_SPELLS) + ('obs:kompu', 'obs:navi_exchange')  # v13 observed only
UPO1_FEATURES = ('action:kind:navi:UPo:1', 'obs:fusion_counter_total', 'obs:navi_iseogi')  # v12 observed counts/flag only
SPATIAL_FEATURES = ('action:kind:move:entry', 'action:kind:move:exit', 'action:kind:move:oc', 'action:kind:move:start', 'action:kind:stop', 'spatial:unit_speed', 'spatial:unit_in_story', 'spatial:unit_order_move')  # v11 observed per-unit state only
REROLL_FEATURES = ('action:kind:reroll', 'reroll:caster_in_oO', 'reroll:charges', 'reroll:free_lumber', 'reroll:caster_same_raw_count')  # v10
GAMBLER_FEATURES = ('action:kind:navi:PPo:1', 'action:kind:navi:PPo:2', 'navi_ppo:rare_reroll_charges', 'gamble_h06D:pv_casino', 'gamble_h06D:pv_risk_hedge')  # v9 observed state, action-conditioned
WILDCARD_FEATURES = ('action:kind:navi:UPo:2', 'action:kind:wildcard', 'obs:wildcard_charges', 'wildcard:target_same_raw_count')  # v8
SELECT_RAWS = ('h003', 'h002', 'h001', 'h007', 'h004', 'h008', 'h005', 'h009', 'h006')  # uv[1..9], append-only
SELECT_FEATURES = ('action:kind:select_wisp_pick',) + tuple(f'select_wisp:raw:{r}' for r in SELECT_RAWS)
NAVI_ACTIONS = ('navi:UPo:3', 'trait_engineering', 'open_wisp', 'open_evolution')  # v6 + e0HP open, append-only
NAVI_INDEX = {n: i for i, n in enumerate(NAVI_ACTIONS)}
NAVI_FEATURES = tuple(f'action:kind:{n}' for n in NAVI_ACTIONS) + ('obs:held_wisps', 'obs:navi_trait_engineering')
TRAIT_FEATURES_V4 = ('action:kind:trait', 'trait:proc_ev_gain', 'trait:radius_gain', 'obs:trait_points')  # historical v4
# v5 design correction: the v4 gain slots injected modelled (tooltip) payoff; they are renamed deprecated and fixed 0.
TRAIT_FEATURES = ('action:kind:trait', 'deprecated:trait:proc_ev_gain', 'deprecated:trait:radius_gain', 'obs:trait_points')
DEPRECATED_V4_SLOTS = ('trait:proc_ev_gain', 'trait:radius_gain')
TRAIT_SPELLS = ('A0RN', 'A0SF', 'A12I')  # append-only
TRAIT_OBS_FEATURES = tuple(f'trait:spell:{s}' for s in TRAIT_SPELLS) + ('trait:target_same_raw_count', 'trait:target_proc_ability_level')
PHASE_FEATURES = ('obs:in_combat', 'obs:combat_time_frac')  # v3, append-only; 0 outside event-mode combat
FUSE_CATALOG = tuple(sorted({row[0] for row in ep.recipes()})) + tuple(sorted(ep.gated_recipes()))  # step35: SKPT/RMAX recipes appended
RESEARCH_CATALOG = tuple(ep.RESEARCHABLE)
UPGRADE_KEYS = tuple(sorted(UP.start_levels()))
FUSE_INDEX = {name: i for i, name in enumerate(FUSE_CATALOG)}
RESEARCH_INDEX = {name: i for i, name in enumerate(RESEARCH_CATALOG)}
STATIC_INDEX = {name: i for i, name in enumerate(STATIC_ACTIONS)}
HIDDEN_CATALOG = tuple(sorted(ep.HIDDEN_TARGETS))
HIDDEN_INDEX = {name: i for i, name in enumerate(HIDDEN_CATALOG)}

STATE_RAW = ('state:line_pressure', 'state:line_over_cap', 'state:line_near_cap',
              'state:round_phase_late', 'state:round_phase_end',
              'state:deaths_ratio', 'state:army_deficit')


def shown_damage(raw, levels):
    """(min, max) attack damage the unit card shows: ua1b+ua1d .. ua1b+ua1d*ua1s, plus the researched bonus."""
    a = ep.make_attacker(raw)
    bonus = UP.bonus(raw, levels or {})
    return float(a.dmg + a.dice + bonus), float(a.dmg + a.dice * a.sides + bonus)


def _damage_sum(pairs, levels):
    lo = hi = 0.0
    for raw, n in pairs:
        mn, mx = shown_damage(raw, levels)
        lo += mn * n
        hi += mx * n
    return math.log10(1.0 + max(0.0, lo)) / 7.0, math.log10(1.0 + max(0.0, hi)) / 7.0


def cap_for(obs):
    from ordr.rules import Difficulty, unit_count_limit
    name = obs.get('difficulty')
    try:
        diff = Difficulty[name] if isinstance(name, str) else Difficulty.EASY
    except KeyError:
        diff = Difficulty.EASY
    return float(unit_count_limit(diff, int(obs.get('round', 1))))


STATE_SCALARS = (
    ('round', 50.0),
    ('gold', 1000.0),
    ('wood', 20.0),
    ('deaths', 20.0),
    ('army_size', 50.0),
    ('stock_supply', 2.0),
    ('select_wisps', 10.0),
    ('wood_stock', 5.0),
    ('rare_left', 1.0),
    ('line_count', 20.0),
)

_RECIPE_COST = None


def recipe_costs():
    global _RECIPE_COST
    if _RECIPE_COST is None:
        _RECIPE_COST = {ab: (gold, wood) for ab, _un, gold, wood, _out in ep.recipes()}
        _RECIPE_COST.update({ab: (row[2], row[3]) for ab, row in ep.gated_recipes().items()})
    return _RECIPE_COST


_RECIPES_BY_ABILITY = None
UNIT_CATALOG = tuple(sorted({
    unit
    for _ability, needs, _gold, _wood, outputs in ep.recipes()
    for unit in list(needs) + [raw for raw, _n in outputs]
}))


def recipes_by_ability():
    global _RECIPES_BY_ABILITY
    if _RECIPES_BY_ABILITY is None:
        _RECIPES_BY_ABILITY = {
            ability: (needs, gold, wood, outputs)
            for ability, needs, gold, wood, outputs in ep.recipes()
        }
        _RECIPES_BY_ABILITY.update({ab: (row[1], row[2], row[3], row[4]) for ab, row in ep.gated_recipes().items()})
    return _RECIPES_BY_ABILITY


def army_counts(obs):
    counts = {}
    for raw in obs.get('army') or []:
        counts[raw] = counts.get(raw, 0) + 1
    return counts


def action_supported(action):
    if action.startswith('select_wisp:'):
        return action.split(':', 1)[1] in SELECT_RAWS
    if action in ('navi:UPo:1', 'navi:UPo:2', 'navi:PPo:1', 'navi:PPo:2', 'navi:PPo:3', 'navi:gPo:1', 'navi:gPo:2', 'navi:gPo:3', 'navi:CPo:1', 'navi:CPo:2', 'navi:CPo:3', 'navi:random'):
        return True
    if action.startswith('exchange:'):
        return action.split(':', 1)[1] in EXCHANGE_SPELLS_V25
    if action == 'warehouse:ao_toggle':
        return True
    if action.startswith('warehouse:store:') or action.startswith('warehouse:take:'):
        return True
    if action.startswith('berry_shop:skin:'):
        return True
    if action.startswith('wildcard_board:'):
        from ordr import wildcard_board
        return wildcard_board.is_board_target(action.split(':', 1)[1])
    if action.startswith('hidden:'):
        return action.split(':',1)[1] in __import__('ordr.episode',fromlist=['HIDDEN_TARGETS']).HIDDEN_TARGETS
    if action.startswith('recycle:'):
        return action.split(':', 1)[1].isdigit()
    if action.startswith('sell:'):
        parts = action.split(':')
        return len(parts) == 3 and parts[1] in ep.SELL_RARITIES and parts[2].isdigit()
    if action.startswith('quest_swap:'):
        return action.split(':', 1)[1] in ('0', '1', '2')
    if action.startswith('move:'):
        parts = action.split(':')
        return len(parts) == 3 and parts[1].isdigit() and parts[2] in ('entry', 'exit', 'oc', 'start')
    if action.startswith('stop:'):
        return action.split(':', 1)[1].isdigit()
    if action.startswith('wildcard:') or action.startswith('reroll:'):
        return action.split(':', 1)[1].isdigit()
    if action.startswith('trait:') and '@' in action:
        from ordr import unit_state as US
        spell = action.split(':', 1)[1].split('@', 1)[0]
        return spell in US.SUPPORTED_TRAITS or spell in NV_TRAIT_ACTIONS
    if action in STATIC_INDEX or action in EXTRA_INDEX or action in NAVI_INDEX or action in HELD_ITEM_INDEX or action in CLOCK_INDEX or action in E01A_INDEX:
        return True
    if action.startswith('hidden:'):
        return action.split(':', 1)[1] in HIDDEN_INDEX
    if action.startswith('fuse:'):
        return action.split(':', 1)[1] in FUSE_INDEX
    if action.startswith('research:'):
        return action.split(':', 1)[1] in RESEARCH_INDEX
    return False


def policy_legal_actions(obs):
    chosen = []
    for action in base_legal_actions(obs):
        if action == 'gamble':
            continue
        if action_supported(action):
            chosen.append(action)
    def sort_key(action):
        if action in STATIC_INDEX:
            return (0, STATIC_INDEX[action])
        if action in EXTRA_INDEX:
            return (0, len(STATIC_INDEX) + EXTRA_INDEX[action])
        if action in NAVI_INDEX:
            return (0, len(STATIC_INDEX) + len(EXTRA_INDEX) + NAVI_INDEX[action])
        if action.startswith('hidden:'):
            return (1, HIDDEN_INDEX.get(action.split(':', 1)[1], 10 ** 9))
        if action.startswith('fuse:'):
            return (2, FUSE_INDEX.get(action.split(':', 1)[1], 10 ** 9))
        if action.startswith('research:'):
            return (3, RESEARCH_INDEX.get(action.split(':', 1)[1], 10 ** 9))
        if action.startswith('trait:'):
            return (5, action)
        if action == 'navi:UPo:2':
            return (0, 10 ** 6)
        if action == 'navi:UPo:1':
            return (0, 10 ** 6 + 10)
        if action in ('navi:PPo:1', 'navi:PPo:2', 'navi:PPo:3'):
            return (0, 10 ** 6 + int(action[-1]))
        if action in HELD_ITEM_INDEX:
            return (0, 10 ** 6 + 20 + HELD_ITEM_INDEX[action])
        if action in CLOCK_INDEX:
            return (0, 10 ** 6 + 40 + CLOCK_INDEX[action])
        if action in E01A_INDEX:
            return (0, 10 ** 6 + 50 + E01A_INDEX[action])
        if action.startswith('exchange:'):
            return (10, action)
        if action.startswith('recycle:'):
            return (11, int(action.split(':', 1)[1]))
        if action.startswith('sell:'):
            # same tick as recycle (both are build-phase unit sales), ordered by rarity then uid
            return (11, int(action.split(':', 2)[2]))
        if action.startswith('quest_swap:'):
            return (12, int(action.split(':', 1)[1]))
        if action.startswith('navi:CPo:'):
            return (0, 10 ** 6 + 30 + int(action[-1]))
        if action.startswith('navi:gPo:'):
            return (0, 10 ** 6 + 20 + int(action[-1]))
        if action.startswith('wildcard_board:'):
            from ordr import wildcard_board as _WB
            return (7, 1000 + _WB.BOARD_INDEX.get(action.split(':', 1)[1], 10 ** 9))
        if action.startswith('wildcard:'):
            return (7, int(action.split(':', 1)[1]))
        if action.startswith('reroll:'):
            return (8, int(action.split(':', 1)[1]))
        if action.startswith('move:') or action.startswith('stop:'):
            return (9, action)
        if action.startswith('select_wisp:'):
            return (6, SELECT_RAWS.index(action.split(':', 1)[1]) if action.split(':', 1)[1] in SELECT_RAWS else 99)
        return (4, action)
    return sorted(set(chosen), key=sort_key)


def action_cost(action, obs):
    if action == 'buy_supply':
        return ep.SUPPLY_COST, 0
    if action in ('gamble_h06B', 'gamble'):
        return ep.GAMBLE_GOLD, ep.GAMBLE_WOOD
    if action == 'gamble_h06C':
        return ep.MID_GOLD, ep.MID_WOOD
    if action == 'gamble_h06D':
        return ep.HIGHU_GOLD, ep.HIGHU_WOOD
    if action == 'gamble_h069':
        return ep.ABSALOM_GOLD, ep.ABSALOM_WOOD
    if action == 'buy_wood':
        return ep.WOOD_BUY_COST, 0
    if action == 'buy_rare':
        return ep.RARE_COST, 0
    if action == 'buy_h0az':
        return ep.HIGH_COST, 0
    if action == 'buy_h06f':
        return ep.CHEAP_COST, 0
    if action == 'buy_h0ax':
        from ordr import shop_h062
        return shop_h062.H0AX_COST, 0
    if action == 'buy_h0al':
        from ordr import shop_h062
        return shop_h062.H0AL_COST, 0
    if action == 'trait_engineering':
        return 0, 1  # Pqt: lumber 1 (+2 e0IX)
    if action.startswith('trait:'):
        return 0, 0  # costs trait points, not gold/wood (see obs:trait_points)
    if action.startswith('fuse:'):
        ability = action.split(':', 1)[1]
        gold, wood = recipe_costs().get(ability, (0, 0))
        # IFCT recipes cost wj + Lv[p] lumber (cxo :38615 / WNo :32096); Lv is the observed 'ifct_lv' (UI :63557).
        return gold, ep.wood_cost(ability, wood, {'ifct_lv': int(obs.get('ifct_lv', 0) or 0)})
    if action.startswith('research:'):
        uid = action.split(':', 1)[1]
        level = (obs.get('upgrades') or {}).get(uid, 0)
        return UP.next_cost(uid, level)
    return 0, 0


def feature_schema():
    names = [f'state:{name}' for name, _scale in STATE_SCALARS]
    names.extend(STATE_RAW)
    names.append('state:graduated')
    names.append('state:have_r00h')
    names.append('state:fusions_total')
    names.append('state:high_made')
    names.extend(f'state:upgrade:{uid}' for uid in UPGRADE_KEYS)
    names.extend(f'state:unit:{raw}' for raw in UNIT_CATALOG)
    names.extend(f'action:kind:{kind}' for kind in ACTION_KINDS)
    names.extend(f'action:hidden:{name}' for name in HIDDEN_CATALOG)
    names.extend(f'action:research:{uid}' for uid in RESEARCH_CATALOG)
    names.extend(['action:cost_gold', 'action:cost_wood', 'action:net_units', 'action:grows_army'])
    names.extend([
        'action:ing_need_sum',
        'action:ing_have_sum',
        'action:ing_deficit_sum',
        'action:ing_min_ratio',
        'action:ing_ready',
        'action:out_sum',
        'action:out_strength_log',
        'action:fuse_quota_hit',
    ])
    names.extend(f'action:need:{raw}' for raw in UNIT_CATALOG)
    names.extend(f'action:have:{raw}' for raw in UNIT_CATALOG)
    names.extend([
        'state:best_ready_power_log',
        'state:best_ready_gap',
        'state:power_need_ratio',
        'state:round_deadline_pressure',
    ])
    return names


FEATURE_SCHEMA_V1 = feature_schema()
FEATURE_SCHEMA_V2 = FEATURE_SCHEMA_V1 + [f'action:kind:{name}' for name in EXTRA_ACTIONS]
FEATURE_SCHEMA_V3 = FEATURE_SCHEMA_V2 + list(PHASE_FEATURES)
FEATURE_SCHEMA_V4 = FEATURE_SCHEMA_V3 + list(TRAIT_FEATURES_V4)
FEATURE_SCHEMA_V5 = FEATURE_SCHEMA_V3 + list(TRAIT_FEATURES) + list(TRAIT_OBS_FEATURES)
FEATURE_SCHEMA_V6 = FEATURE_SCHEMA_V5 + list(NAVI_FEATURES)
FEATURE_SCHEMA_V7 = FEATURE_SCHEMA_V6 + list(SELECT_FEATURES)
FEATURE_SCHEMA_V8 = FEATURE_SCHEMA_V7 + list(WILDCARD_FEATURES)
FEATURE_SCHEMA_V9 = FEATURE_SCHEMA_V8 + list(GAMBLER_FEATURES)
FEATURE_SCHEMA_V10 = FEATURE_SCHEMA_V9 + list(REROLL_FEATURES)
FEATURE_SCHEMA_V11 = FEATURE_SCHEMA_V10 + list(SPATIAL_FEATURES)
FEATURE_SCHEMA_V12 = FEATURE_SCHEMA_V11 + list(UPO1_FEATURES)
FEATURE_SCHEMA_V13 = FEATURE_SCHEMA_V12 + list(PPO3_FEATURES)
FEATURE_SCHEMA_V14 = FEATURE_SCHEMA_V13 + list(GPO_FEATURES)
FEATURE_SCHEMA_V15 = FEATURE_SCHEMA_V14 + list(CPO_FEATURES)
FEATURE_SCHEMA_V16 = FEATURE_SCHEMA_V15 + list(RECYCLE_FEATURES)
FEATURE_SCHEMA_V17 = FEATURE_SCHEMA_V16 + list(QUEST_SWAP_FEATURES)
FEATURE_SCHEMA_V18 = FEATURE_SCHEMA_V17 + list(QUEST_SLOT_FEATURES)
FEATURE_SCHEMA_V19 = FEATURE_SCHEMA_V18 + list(VISIBLE_STAT_FEATURES)  # DEPRECATED_V19_SLOTS keep their names, value fixed 0
FEATURE_SCHEMA_V20 = FEATURE_SCHEMA_V19 + list(RAW_V20_FEATURES)  # DEPRECATED_V20_SLOTS keep their names, value 0
FEATURE_SCHEMA_V21 = FEATURE_SCHEMA_V20 + list(HELD_ITEM_FEATURES)  # append-only (v21)
FEATURE_SCHEMA_V22 = FEATURE_SCHEMA_V21 + list(CLOCK_FEATURES) + list(E01A_FEATURES)  # append-only (v22)
FEATURE_SCHEMA_V23 = FEATURE_SCHEMA_V22 + list(ITEM_FLAG_FEATURES)  # append-only (v23)
FEATURE_SCHEMA_V24 = FEATURE_SCHEMA_V23 + list(RANDOM_NAVI_FEATURES)  # append-only (v24)
FEATURE_SCHEMA_V25 = FEATURE_SCHEMA_V24 + list(ITEM5_EXCHANGE_FEATURES)  # append-only (v25)
FEATURE_SCHEMA_V26 = FEATURE_SCHEMA_V25 + list(WAREHOUSE_FEATURES)  # append-only (v26)
FEATURE_SCHEMA_V27 = FEATURE_SCHEMA_V26 + list(BERRY_SHOP_FEATURES)  # append-only (v27)
FEATURE_SCHEMA = FEATURE_SCHEMA_V27 + list(HIDDEN_FEATURES)  # append-only (v28)


def schema_sha256(schema):
    import hashlib
    return hashlib.sha256(json.dumps(list(schema)).encode('utf8')).hexdigest()


def feature_vector(obs, action):
    values = []
    for name, scale in STATE_SCALARS:
        values.append(float(obs.get(name, 0)) / scale)
    rnd = float(obs.get('round', 0))
    line = float(obs.get('line_count', 0))
    deaths = float(obs.get('deaths', 0))
    army = float(obs.get('army_size', 0))
    values.append(0.0)  # deprecated v20: line_pressure
    cap = cap_for(obs)
    values.append(min(1.0, line / cap) if cap > 0 else 0.0)
    values.extend([0.0, 0.0, 0.0])  # deprecated v20: line_near_cap, round_phase_late, round_phase_end
    values.append(max(0.0, (20.0 - deaths) / 20.0))
    values.append(0.0)  # deprecated v20: army_deficit
    values.append(1.0 if obs.get('graduated') else 0.0)
    values.append(1.0 if obs.get('have_r00h') else 0.0)
    values.append(min(1.0, float(obs.get('fusions_total', 0)) / 100.0))
    values.append(min(1.0, float(obs.get('high_made', 0)) / 5.0))
    upgrades = obs.get('upgrades') or {}
    for uid in UPGRADE_KEYS:
        values.append(float(upgrades.get(uid, 0)) / 20.0)
    kind = action
    if action.startswith('fuse:'):
        kind = 'fuse'
    elif action.startswith('research:'):
        kind = 'research'
    values.extend(1.0 if item == kind else 0.0 for item in ACTION_KINDS)
    hidden_oh = [0.0] * len(HIDDEN_CATALOG)
    if action.startswith('hidden:'):
        hidx = HIDDEN_INDEX.get(action.split(':', 1)[1])
        if hidx is not None:
            hidden_oh[hidx] = 1.0
    values.extend(hidden_oh)
    research_oh = [0.0] * len(RESEARCH_CATALOG)
    if action.startswith('research:'):
        uid = action.split(':', 1)[1]
        index = RESEARCH_INDEX.get(uid)
        if index is not None:
            research_oh[index] = 1.0
    values.extend(research_oh)
    gold_cost, wood_cost = action_cost(action, obs)
    values.append(float(gold_cost) / 1000.0)
    values.append(float(wood_cost) / 20.0)
    counts = army_counts(obs)
    for raw in UNIT_CATALOG:
        values.append(float(counts.get(raw, 0)) / 10.0)
    needs = {}
    outputs = ()
    if action.startswith('fuse:'):
        recipe = recipes_by_ability().get(action.split(':', 1)[1])
        if recipe:
            needs, _gold, _wood, outputs = recipe
    need_sum = float(sum(needs.values())) if needs else 0.0
    have_sum = float(sum(counts.get(raw, 0) for raw in needs)) if needs else 0.0
    deficit = float(sum(max(0, n - counts.get(raw, 0)) for raw, n in needs.items())) if needs else 0.0
    if needs:
        ratios = [counts.get(raw, 0) / n for raw, n in needs.items() if n]
        min_ratio = float(min(ratios)) if ratios else 0.0
        ready = 1.0 if deficit <= 0 else 0.0
    else:
        min_ratio = 0.0
        ready = 0.0
    out_sum = float(sum(n for _raw, n in outputs)) if outputs else 0.0
    net_units = out_sum - need_sum
    fuses_this_round = float(obs.get('fuses_this_round', 0) or 0)
    values.extend([need_sum / 10.0, have_sum / 10.0, deficit / 10.0, min_ratio, ready, out_sum / 10.0,
                   net_units / 5.0, 1.0 if net_units > 0 else 0.0,
                   0.0, 0.0])  # deprecated: action:out_strength_log (v19), action:fuse_quota_hit (v20)
    for raw in UNIT_CATALOG:
        values.append(float(needs.get(raw, 0)) / 10.0)
    for raw in UNIT_CATALOG:
        values.append(float(counts.get(raw, 0)) / 10.0 if raw in needs else 0.0)
    values.extend([0.0, 0.0, 0.0, 0.0])  # deprecated v19: best_ready_power_log, best_ready_gap, power_need_ratio, round_deadline_pressure
    values.extend(1.0 if action == name else 0.0 for name in EXTRA_ACTIONS)
    in_combat = obs.get('phase') == 'combat'
    length = float(obs.get('combat_length', 0) or 0)
    values.append(1.0 if in_combat else 0.0)
    values.append(float(obs.get('combat_time', 0)) / length if in_combat and length > 0 else 0.0)
    values.extend(_trait_features(obs, action))
    values.extend(1.0 if action == n else 0.0 for n in NAVI_ACTIONS)
    values.append(min(2.0, float(obs.get('held_wisps', 0) or 0) / 20.0))
    values.append(1.0 if obs.get('navigation') == '특성공학' else 0.0)
    pick = action.split(':', 1)[1] if action.startswith('select_wisp:') else None
    values.append(1.0 if pick else 0.0)
    values.extend(1.0 if pick == r else 0.0 for r in SELECT_RAWS)
    values.append(1.0 if action == 'navi:UPo:2' else 0.0)
    wild = action.startswith('wildcard:') or action.startswith('wildcard_board:')
    values.append(1.0 if wild else 0.0)
    values.append(min(2.0, float(obs.get('wildcard_charges', 0) or 0) / 3.0))
    same = 0.0
    if action.startswith('wildcard:'):
        units = obs.get('units') or ()
        tgt = next((u for u in units if str(u['id']) == action.split(':', 1)[1]), None)
        if tgt is not None:
            same = min(2.0, sum(1 for u in units if u['raw'] == tgt['raw']) / 10.0)
    values.append(same)
    values.append(1.0 if action == 'navi:PPo:1' else 0.0)
    values.append(1.0 if action == 'navi:PPo:2' else 0.0)
    ppo = action in ('navi:PPo:1', 'navi:PPo:2')
    values.append(min(2.0, float(obs.get('rare_reroll_charges', 0) or 0) / 5.0) if ppo else 0.0)
    values.append(1.0 if action == 'gamble_h06D' and obs.get('pv') == 1 else 0.0)
    values.append(1.0 if action == 'gamble_h06D' and obs.get('pv') == 2 else 0.0)
    rr = action.startswith('reroll:')
    rr_in = rr_same = 0.0
    if rr:
        from ordr.episode import OO
        units = obs.get('units') or ()
        tgt = next((u for u in units if str(u['id']) == action.split(':', 1)[1]), None)
        if tgt is not None:
            rr_in = 1.0 if tgt['raw'] in OO else 0.0
            rr_same = min(2.0, sum(1 for u in units if u['raw'] == tgt['raw']) / 10.0)
    values.append(1.0 if rr else 0.0)
    values.append(rr_in)
    values.append(min(2.0, float(obs.get('rare_reroll_charges', 0) or 0) / 5.0) if rr else 0.0)
    values.append(1.0 if rr and obs.get('pv') == 2 else 0.0)
    values.append(rr_same)
    mv = action.split(':') if action.startswith(('move:', 'stop:')) else None
    for t in ('entry', 'exit', 'oc', 'start'):
        values.append(1.0 if mv and mv[0] == 'move' and len(mv) == 3 and mv[2] == t else 0.0)
    values.append(1.0 if mv and mv[0] == 'stop' else 0.0)
    spd = story = ordm = 0.0
    if mv:
        u = next((u for u in (obs.get('units') or ()) if str(u['id']) == mv[1]), None)
        if u is not None:
            spd = min(2.0, float(u.get('speed') or 0.0) / 522.0)
            story = 1.0 if (u.get('position') or {}).get('in_story') else 0.0
            ordm = 1.0 if (u.get('position') or {}).get('order') == 'move' else 0.0
    values.extend([spd, story, ordm])
    values.append(1.0 if action == 'navi:UPo:1' else 0.0)
    values.append(min(2.0, float(sum((obs.get('fusion_counters') or {}).values())) / 10.0))  # current observed count only
    values.append(1.0 if obs.get('navigation') == '일석이조' else 0.0)
    values.append(1.0 if action == 'navi:PPo:3' else 0.0)
    values.extend(1.0 if action == f'exchange:{a}' else 0.0 for a in EXCHANGE_SPELLS)
    values.append(min(2.0, float(obs.get('kompu') or 0) / 20.0))  # current observed charges only
    values.append(1.0 if obs.get('navigation') == '환전소' else 0.0)
    values.extend(1.0 if action == f'navi:gPo:{i}' else 0.0 for i in (1, 2, 3))
    values.append(min(2.0, float(obs.get('top_tier') or 0) / 2.0))  # observed Ev count only
    values.append(float(obs.get('vv') or 0) / 3.0)
    values.extend(1.0 if action == f'navi:CPo:{i}' else 0.0 for i in (1, 2, 3))
    values.append(min(2.0, float(obs.get('unique_dig_stack') or 0) / 10.0))
    values.append(1.0 if obs.get('navigation') in ('최대출력', '연금술', '역발상') else 0.0)
    rc = action.startswith('recycle:')
    values.append(1.0 if rc else 0.0)
    values.append(float(int(obs.get('recycle_count') or 0) % 3) / 2.0 if rc else 0.0)  # observed 흔함판매 count (:72533)
    same = 0.0
    if rc:
        units = obs.get('units') or ()
        tgt = next((u for u in units if str(u['id']) == action.split(':', 1)[1]), None)
        if tgt is not None:
            same = min(2.0, sum(1 for u in units if u['raw'] == tgt['raw']) / 10.0)
    values.append(same)
    qs = action.startswith('quest_swap:')  # v17: observed quest UI only (no quest payoff / next-draw hint)
    values.append(1.0 if qs else 0.0)
    values.append(1.0 if obs.get('quest_swap_used') else 0.0)
    values.append(sum(1 for q in (obs.get('quest_slots') or ()) if q.get('done')) / 3.0)
    values.append(max(0.0, (10 - float(obs.get('round') or obs.get('r') or 0)) / 10.0) if qs else 0.0)
    slot = int(action.split(':', 1)[1]) if qs else None
    shown = next((q for q in (obs.get('quest_slots') or ()) if q.get('slot') == slot), None) if qs else None
    values.append(slot / 2.0 if qs else 0.0)
    values.append(int(shown['code'][1:]) / 17.0 if shown else 0.0)  # observed quest code shown in the UI slot
    levels = obs.get('upgrades') or {}
    values.extend(_damage_sum(outputs, levels) if outputs else (0.0, 0.0))  # v19 shown damage of the recipe outputs
    values.extend(_damage_sum(counts.items(), levels))                      # v19 shown damage of the current army
    values.append(cap / 200.0)                                              # v20 raw unit cap (rules.unit_count_limit)
    values.append(fuses_this_round / 10.0)                                  # v20 raw own fusions this round
    values.extend(1.0 if action == n else 0.0 for n in HELD_ITEM_ACTIONS)   # v21 held e017/e019 opens
    values.append(min(2.0, float(obs.get('held_e017', 0) or 0) / 10.0))
    values.append(min(2.0, float(obs.get('held_e019', 0) or 0) / 10.0))
    values.append(min(2.0, float(obs.get('held_e016', 0) or 0) / 10.0))
    values.append(float(obs.get('story_stage', 0) or 0) / 14.0)
    values.append(float(obs.get('story_hp_frac', 0.0) or 0.0))
    values.append(1.0 if action == 'wait' else 0.0)                         # v22 game clock
    values.append(min(2.0, float(obs.get('pending_casts', 0) or 0) / 5.0))
    values.append(min(2.0, float(obs.get('on_cooldown', 0) or 0) / 10.0))
    tgt = None
    for part in (action.split('@', 1)[1] if '@' in action else action.split(':')[-1],):
        tgt = int(part) if part.isdigit() else None
    values.append(1.0 if tgt is not None and tgt in set(obs.get('casting_uids') or ()) else 0.0)
    values.extend(1.0 if action == n else 0.0 for n in E01A_ACTIONS)        # v22 e01A rect choice
    values.append(min(2.0, float(obs.get('held_e01A', 0) or 0) / 10.0))
    flags = set(obs.get('item_flags') or ())
    values.extend(1.0 if i in flags else 0.0 for i in ITEM_FLAG_IDS)  # v23 ITEM flags
    values.append(min(2.0, float(obs.get('nv', 0) or 0) / 2.0))
    trait_spell = action.split(':', 1)[1].split('@', 1)[0] if action.startswith('trait:') and '@' in action else None
    values.extend(1.0 if trait_spell == t else 0.0 for t in NV_TRAIT_ACTIONS)
    values.append(1.0 if action == 'navi:random' else 0.0)  # v24 ALo
    values.extend(1.0 if action == f'exchange:{a}' else 0.0 for a in ('A0BV', 'A0MA'))  # v25
    values.append(1.0 if action.startswith('warehouse:store:') else 0.0)  # v26 창고로 이동
    values.append(1.0 if action.startswith('warehouse:take:') else 0.0)  # v26 창고 나가기
    values.append(1.0 if action == 'warehouse:ao_toggle' else 0.0)  # v26 자동꺼내기
    values.append(1.0 if obs.get('ao') else 0.0)  # v26 Ao flag
    values.append(1.0 if action.startswith('berry_shop:skin:') else 0.0)  # v27 베리
    values.append(min(1.0, float(obs.get('berries') or 0) / 150.0))  # v27 gE
    values.append(1.0 if action.startswith('hidden:') else 0.0)  # v28 히든미션
    return values


def _trait_features(obs, action):
    """Observable trait features only: action type, points, which trait, the target's observed state. No modelled payoff."""
    pts = min(2.0, float(obs.get('trait_points', 0) or 0) / 4.0)
    zeros = [0.0] * len(TRAIT_OBS_FEATURES)
    if not action.startswith('trait:') or '@' not in action:
        return [0.0, 0.0, 0.0, pts] + zeros
    from ordr import unit_state as US
    spell, uid = action.split(':', 1)[1].split('@', 1)
    units = obs.get('units') or ()
    target = next((u for u in units if str(u['id']) == uid), None)
    out = [1.0 if spell == s else 0.0 for s in TRAIT_SPELLS]
    if target is None or spell not in US.SUPPORTED_TRAITS:
        return [1.0, 0.0, 0.0, pts] + out + [0.0, 0.0]
    same = sum(1 for u in units if u['raw'] == target['raw'])
    lvl = (target.get('ability_levels') or {}).get(US.SUPPORTED_TRAITS[spell][2], 1)
    return [1.0, 0.0, 0.0, pts] + out + [min(2.0, same / 10.0), lvl / 2.0]


class LinearSoftmaxPolicy:
    @staticmethod
    def feature_schema():
        return list(FEATURE_SCHEMA)

    def __init__(self, weights=None):
        dim = len(FEATURE_SCHEMA)
        if weights is None:
            self.weights = np.zeros(dim, dtype=np.float64)
        else:
            self.weights = np.asarray(weights, dtype=np.float64)
            if self.weights.shape != (dim,):
                raise ValueError('weight dimension does not match feature schema')

    def feature_vector(self, obs, action):
        return feature_vector(obs, action)

    def act(self, obs, rng):
        legal = policy_legal_actions(obs)
        if not legal:
            raise RuntimeError('no supported legal actions')
        phis = np.asarray([feature_vector(obs, action) for action in legal], dtype=np.float64)
        scores = phis @ self.weights
        shifted = scores - float(np.max(scores))
        exps = np.exp(shifted)
        total = float(np.sum(exps))
        if not math.isfinite(total) or total <= 0:
            probs = np.ones(len(legal), dtype=np.float64) / len(legal)
        else:
            probs = exps / total
        index = int(rng.choices(range(len(legal)), weights=[float(p) for p in probs], k=1)[0])
        log_prob = float(math.log(max(float(probs[index]), 1e-12)))
        info = {
            'action': legal[index],
            'legal': list(legal),
            'index': index,
            'probs': [float(p) for p in probs],
            'phis': phis,
            'log_prob': log_prob,
        }
        return legal[index], log_prob, info

    def act_argmax(self, obs):
        """Deterministic legal-argmax. Tie-break: first max in sorted legal order."""
        legal = policy_legal_actions(obs)
        if not legal:
            raise RuntimeError('no supported legal actions')
        phis = np.asarray([feature_vector(obs, action) for action in legal], dtype=np.float64)
        scores = phis @ self.weights
        index = int(np.argmax(scores))
        info = {
            'action': legal[index],
            'legal': list(legal),
            'index': index,
            'scores': [float(value) for value in scores],
            'decide_rule': 'legal_argmax',
            'phis': phis,
        }
        return legal[index], info

    def update(self, episodes, lr=0.05, baseline='mean'):
        used = [episode for episode in episodes if not episode.get('truncated')]
        n_truncated = len(episodes) - len(used)
        returns = [float(episode['reward']) for episode in used]
        empty = {
            'applied': False,
            'n_used': len(used),
            'n_truncated_excluded': n_truncated,
            'no_return_variation': True,
            'baseline': None,
            'baseline_mode': baseline,
            'advantages': [],
            'param_delta_l2': 0.0,
            'all_finite': bool(np.all(np.isfinite(self.weights))),
        }
        if not used:
            return empty
        mean_return = float(sum(returns) / len(returns))
        if baseline == 'loo':
            if len(returns) < 2:
                advantages = [0.0]
            else:
                # A_i = r_i - mean_{j!=i} r_j = (n/(n-1)) (r_i - mean), written as
                # r_i - (sum(r) - r_i) / (n - 1) so the baseline does not include r_i.
                advantages = [value - (sum(returns) - value) / (len(returns) - 1) for value in returns]
            report_baseline = mean_return
        elif baseline == 'mean':
            advantages = [value - mean_return for value in returns]
            report_baseline = mean_return
        else:
            raise ValueError('baseline must be mean or loo')
        no_variation = all(abs(value) < 1e-15 for value in advantages)
        empty['baseline'] = report_baseline
        empty['advantages'] = advantages
        empty['no_return_variation'] = no_variation
        if no_variation:
            return empty
        grad = np.zeros_like(self.weights)
        for episode, advantage in zip(used, advantages):
            episode_grad = np.zeros_like(self.weights)
            for step in episode['steps']:
                phis = np.asarray(step['phis'], dtype=np.float64)
                index = int(step['index'])
                if 'probs' in step:
                    probs = np.asarray(step['probs'], dtype=np.float64)
                else:
                    scores = phis @ self.weights
                    shifted = scores - float(np.max(scores))
                    exps = np.exp(shifted)
                    probs = exps / float(np.sum(exps))
                episode_grad += advantage * (phis[index] - probs @ phis)
            # REINFORCE gradients grow with episode length; easy episodes run 200+ steps, so an
            # unnormalised sum makes every update ~200x too large and the policy oscillates.
            grad += episode_grad / max(len(episode['steps']), 1)
        grad /= max(len(used), 1)
        before = self.weights.copy()
        self.weights = self.weights + float(lr) * grad
        finite = bool(np.all(np.isfinite(self.weights)))
        if not finite:
            self.weights = before
            return {
                'applied': False,
                'n_used': len(used),
                'n_truncated_excluded': n_truncated,
                'no_return_variation': False,
                'baseline': report_baseline,
                'baseline_mode': baseline,
                'advantages': advantages,
                'param_delta_l2': 0.0,
                'all_finite': False,
            }
        delta = float(np.linalg.norm(self.weights - before))
        return {
            'applied': True,
            'n_used': len(used),
            'n_truncated_excluded': n_truncated,
            'no_return_variation': False,
            'baseline': report_baseline,
            'baseline_mode': baseline,
            'advantages': advantages,
            'param_delta_l2': delta,
            'all_finite': True,
        }

    def save(self, path):
        path = Path(path)
        payload = {
            'weights': [float(x) for x in self.weights],
            'feature_schema': list(FEATURE_SCHEMA),
            'dim': int(self.weights.size),
            'schema_version': SCHEMA_VERSION,
            'schema_sha256': schema_sha256(FEATURE_SCHEMA),
        }
        path.write_text(json.dumps(payload), encoding='utf8')

    @classmethod
    def load(cls, path, migrate=False):
        payload = json.loads(Path(path).read_text(encoding='utf8'))
        schema = payload.get('feature_schema')
        if schema == list(FEATURE_SCHEMA):
            return cls(weights=payload['weights'])
        if migrate and schema == list(FEATURE_SCHEMA_V4) and len(payload['weights']) == len(FEATURE_SCHEMA_V4):
            # v4->v5: the two modelled-gain slots change meaning (now deprecated, always 0): their weights are dropped to 0
            w = list(payload['weights'])
            for name in DEPRECATED_V4_SLOTS:
                w[FEATURE_SCHEMA_V4.index(name)] = 0.0
            return cls(weights=w + [0.0] * (len(FEATURE_SCHEMA) - len(w)))
        for old in (FEATURE_SCHEMA_V1, FEATURE_SCHEMA_V2, FEATURE_SCHEMA_V3, FEATURE_SCHEMA_V5, FEATURE_SCHEMA_V6, FEATURE_SCHEMA_V7, FEATURE_SCHEMA_V8, FEATURE_SCHEMA_V9, FEATURE_SCHEMA_V10, FEATURE_SCHEMA_V11, FEATURE_SCHEMA_V12, FEATURE_SCHEMA_V13, FEATURE_SCHEMA_V14, FEATURE_SCHEMA_V15, FEATURE_SCHEMA_V16, FEATURE_SCHEMA_V17, FEATURE_SCHEMA_V18, FEATURE_SCHEMA_V19, FEATURE_SCHEMA_V20, FEATURE_SCHEMA_V21, FEATURE_SCHEMA_V22, FEATURE_SCHEMA_V23, FEATURE_SCHEMA_V24, FEATURE_SCHEMA_V25, FEATURE_SCHEMA_V26, FEATURE_SCHEMA_V27):
            if migrate and schema == list(old) and len(payload['weights']) == len(old):
                # appended features get weight 0; old weights are kept verbatim. The v19 deprecated DPS slots now
                # always carry feature value 0, so their old weights no longer contribute to any score.
                return cls(weights=list(payload['weights']) + [0.0] * (len(FEATURE_SCHEMA) - len(old)))
        raise ValueError('feature schema mismatch (v1 weights need explicit migrate=True)')
