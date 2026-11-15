"""Hand-decoded trait skill models (rank 1 -> rank 2), one carrier at a time.

Only entries whose tooltip states the numbers are listed. Radius and duration deltas are NOT damage deltas: A0RO's
415 -> 475 is the splash radius, and its damage is 75% of the base attack plus 100,000 physical on every attack.
"""

from __future__ import annotations

TRAIT_SKILLS = {
    ("h07I", "A0RO"): {
        "trigger": "공격시마다 (체력 35 이상, 체력 17 소모)",
        "damage_pct_of_base": 0.75,
        "flat_damage": 100000,
        "radius": {1: 415.0, 2: 475.0},
        "max_attack_speed_seconds": {1: 1.25, 2: 1.5},
    },
    ("h07I", "A0RM"): {
        "trigger": "보스/광폭화/스토리 공격시마다",
        "crit": {1: 6.25, 2: 8.0},
        "stun_seconds": 0.1,
        "pagi_chance": {1: 0.20, 2: 1.00},
        "pagi_radius": 850.0,
    },
    ("h04F", "A0IN"): {
        "trigger": "패시브",
        "self_damage_pct": {1: 0.25, 2: 0.50},
        "armor_pen": {"normal": 60, "boss": {1: 70, 2: 180}},
    },
    ("H097", "A0FR"): {
        "trigger": "패시브 오라",
        "slow_radius": 800.0,
        "slow_pct": {1: 0.70, 2: 0.80},
        "line_explosive_amp": 0.10,
    },
    ("H09H", "A04S"): {
        "trigger": "공격시",
        "stun_chance": {1: 0.20, 2: 0.225},
        "stun_seconds": 0.25,
        "bonus_magic_damage": {"flat": 450000, "scale": (1.0, 1.5)},
        "execute_pct": 0.037,
        "execute_target": "라인 몬스터",
    },
    ("h057", "A0LE"): {
        "trigger": "공격시 / 스킬 발동",
        "crit_chance": 0.10,
        "crit_mult": 5.0,
        "levels": 10,
        "skill_flat_pct_per_level": 0.015,
        "volley_pct_per_level": 0.005,
    },
    ("h05C", "A0NR"): {
        "trigger": "패시브 오라 + 공격시 석화",
        "armor_reduction": {1: 35, 2: 40},
        "aura_radius": 850.0,
        "petrify_chance": {1: 0.075, 2: 0.10},
        "petrify_radius": 650.0,
        "magic_damage": 250000,
        "physical_damage": {"flat": 850000, "scale": (1.0, 1.5)},
        "stun_seconds": 2.75,
    },
    ("H090", "A0HS"): {
        "trigger": "공격시",
        "chance": {1: 0.175, 2: 0.225},
        "magic_damage": 2000000,
        "magic_amp": 0.10,
        "all_damage_amp": {1: 0.10, 2: 0.25},
        "berserk_bonus": 4000000,
        "story_damage": 3000000,
        "stun_seconds": 3.0,
    },
    ("h04D", "A0KF"): {
        "trigger": "기본 공격시",
        "radius": {1: 475.0, 2: 500.0},
        "damage": {1: 1000000, 2: 1250000},
        "dot_per_015s": {1: 200000, 2: 250000},
        "single_target_damage": {1: 1000000, 2: 1250000},
        "duration": 2.0,
        "cooldown": 9.0,
        "boss_max_hp_pct": 0.02,
    },
    ("H0B4", "A10E"): {
        "trigger": "공격시",
        "chance": 0.10,
        "line_radius": {1: 350.0, 2: 450.0},
        "blast_radius": 450.0,
        "line_damage": {1: 300000, 2: 600000},
        "blast_damage": {1: 300000, 2: 450000},
        "stun_seconds": 3.0,
        "single_bonus_pct": 2.0,
    },
    ("h04Q", "A0RY"): {
        "trigger": "패시브 오라 + 스킬 시전",
        "slow_radius": 888.0,
        "slow_pct": {1: 0.70, 2: 0.40},
        "attack_speed_bonus": 1.75,
        "attack_speed_seconds": 2.0,
    },
    ("h04G", "A0QS"): {
        "trigger": "공격시",
        "chance": 0.10,
        "buff_seconds": {1: 0.7, 2: 0.9},
        "radius": 500.0,
        "magic_damage": {1: 400000, 2: 90000},
        "per_hit_bonus": {1: 0, 2: 90000},
        "single_bonus": 1250000,
        "charge_bomber_radius": 550.0,
        "charge_bomber_pct_per_hit": 0.0009,
    },
    ("H05N", "A0C8"): {
        "trigger": "공격시",
        "chance": 0.17,
        "radius": 450.0,
        "flat_damage": {1: 350000, 2: 400000},
        "str_scale": {1: 2500, 2: 3500},
        "base_attack_pct": {1: 6.00, 2: 3.75},
        "hits": {1: 1, 2: 2},
    },
    ("H08V", "A0I4"): {
        "trigger": "공격시",
        "chance": 0.10,
        "radius": {1: 400.0, 2: 300.0},
        "magic_damage": {"flat": {1: 430000, 2: 400000}, "scale": (1.0, 1.5)},
        "single_extra": {2: 400000},
        "raikou_chance": 0.32,
        "raikou_radius": 450.0,
        "raikou_damage": 800000,
    },
    ("h04C", "A0SN"): {
        "trigger": "마나 160",
        "radius": 650.0,
        "physical_damage": {1: 6000000, 2: 12000000},
        "max_hp_pct": {1: 0.05, 2: 0.12},
        "stun_seconds": 2.5,
        "cast_seconds": {2: 0.65},
    },
    ("H096", "A0IZ"): {
        "trigger": "마나 135",
        "radius": 825.0,
        "self_attack_bonus": {1: 30000},
        "ally_attack_pct": {1: 0.20},
        "ally_buff_seconds": 9.0,
        "room_seconds": 5.0,
        "aftershock_slow_pct": 0.45,
        "aftershock_seconds": 5.0,
        "cleave_damage": 2500000,
        "cleave_radius": 600.0,
        "skill_chance_double": {2: True},
        "all_skill_radius": {2: 825.0},
    },
    ("H09H", "A04U"): {
        "trigger": "공격시",
        "chance": {1: 0.05, 2: 0.055},
        "radius": 500.0,
        "magic_damage": 800000,
        "slow_pct": 0.50,
        "slow_seconds": 3.5,
    },
    ("h04A", "A0SD"): {
        "trigger": "공격시",
        "chance": 0.05,
        "cast_seconds": {1: 0.55, 2: 0.35},
        "radius": 625.0,
        "physical_damage": {1: 1850000, 2: 2220000},
        "max_hp_pct": {1: 0.03, 2: 0.035},
        "single_extra_pct_of_skill": 0.75,
        "stun_seconds": 3.0,
        "stun_resist_ignore_pct": 0.50,
    },
    ("H09H", "A04T"): {
        "trigger": "공격시",
        "chance": {1: 0.15, 2: 0.16},
        "radius": 475.0,
        "magic_damage": 550000,
        "flat_extra": 2500,
    },
    ("h057", "A0L9"): {
        "trigger": "연사 / 웨스턴액션",
        "per_hit_fixed_per_level": 100000,
        "hits": {1: 3, 2: 4},
        "cooldown": 7.0,
        "line_max_hp_pct": 0.10,
        "western_chance": 0.15,
        "western_damage": 750000,
        "western_stun": 1.5,
        "western_radius": 900.0,
    },
    ("H0BX", "A0V8"): {
        "trigger": "마나 150 변신",
        "nami_punch_radius": 600.0,
        "nami_punch_damage": 3000000,
        "stack40_bonus_pct": 2.00,
        "mana_drain": {"임사체험": {1: 4, 2: 6}, "오일쇼크": {1: 2, 2: 3}},
    },
    ("h059", "A0HT"): {
        "trigger": "패시브 오라 + 스킬 발동",
        "slow_radius": 900.0,
        "slow_pct": 0.45,
        "stun_seconds": 3.5,
        "dot": {
            "불주먹": {"seconds": 2.0, "tick": 0.2, "damage": {1: 120000, 2: 1200000}, "radius": {1: 900.0, 2: 750.0}},
            "불기둥": {"seconds": 1.6, "tick": 0.2, "damage": {1: 200000, 2: 1600000}, "radius": {1: 900.0, 2: 500.0}},
            "대염계염제": {"seconds": 3.0, "tick": 0.2, "damage": {1: 250000, 2: 3750000}, "radius": {1: 900.0, 2: 850.0}, "max_hp_pct": {2: 0.015}},
        },
    },
    ("h05C", "A0NS"): {
        "trigger": "공격시",
        "chance": 0.075,
        "buff_seconds": 0.7,
        "line_magic_damage": 400000,
        "single_magic_damage": {"flat": 300000, "scale": (1.0, 1.5)},
        "attack_speed_reduction": 0.15,
        "line_max_hp_pct": {2: 0.001},
        "line_radius": {2: 450.0},
    },
    ("h08O", "A174"): {
        "trigger": "패시브 회복",
        "hp_regen_per_second": 3,
        "regen_every_seconds": {2: 20.0},
        "regen_amount": {2: 60},
        "regen_targets": {2: 2},
        "regen_radius": {2: 450.0},
    },
    ("h0CJ", "A1BH"): {
        "trigger": "공격시",
        "chance": 0.12,
        "radius": 400.0,
        "magic_damage": 250000,
        "stack_scale": 250,
        "monster_missing_hp_pct": {1: 0.09, 2: 0.12},
        "boss_missing_hp_pct": {2: 0.03},
    },
    ("h05E", "A19Q"): {
        "trigger": "4초마다 / 다른 스킬 발동시",
        "base_radius": 600.0,
        "base_damage": 200000,
        "bolt_2000": {"after_casts": 5, "radius": {2: 700.0}, "damage": {2: 1000000}, "max_hp_pct": {2: 0.01}},
        "bolt_100m": {"after_casts": 10, "radius": {2: 800.0}, "damage": {2: 2000000}, "max_hp_pct": {2: 0.02}},
    },
    ("H090", "A0D0"): {
        "trigger": "공격시 / 강진",
        "quake_chance": 0.10,
        "quake_radius": 650.0,
        "quake_damage": 400000,
        "slow_pct": 0.75,
        "slow_seconds": 3.0,
        "aftershock_slow_pct": 0.10,
        "aftershock_seconds": 2.0,
        "strong_chance": {1: 0.17, 2: 0.33},
        "strong_radius": 700.0,
        "strong_damage": 650000,
        "strong_str_scale": 5000,
    },
    ("H095", "A0HG"): {
        "trigger": "마나 135",
        "radius": 465.0,
        "magic_damage": 999999,
        "meteors": {1: 7, 2: 8},
        "str_scale": {2: 50000},
        "single_bonus": {2: 2000000},
    },
    ("h057", "A0LC"): {
        "trigger": "공격시",
        "chance": 0.10,
        "radius": 450.0,
        "magic_damage": {"flat": 350000, "scale": (1.0, 2.0)},
        "single_max_hp_pct": {2: 0.25},
        "boss_damage": {2: 1000000},
    },
    ("h084", "A0UA"): {
        "trigger": "공격시",
        "clone_chance": 0.09,
        "clone_radius": 300.0,
        "clone_damage": 50000,
        "clone_stun": 2.5,
        "shadow_scale": 0.50,
        "multi_clone_chance": {2: 0.05},
        "multi_clone_damage": {2: 70000},
    },
    ("H0B4", "A10F"): {
        "trigger": "체력 40",
        "cast_seconds": 0.5,
        "radius": {1: 500.0, 2: 650.0},
        "magic_damage": {1: 4440000, 2: 2000000},
        "hits": {1: 1, 2: 3},
        "center_radius": {1: 250.0, 2: 325.0},
        "center_bonus_pct": 0.50,
        "str_scale": {1: 50000, 2: 60000},
        "stun_seconds": {1: 2.2, 2: 2.85},
        "stun_repeats": {2: 2},
    },
    ("h04F", "A0IP"): {
        "trigger": "기본 공격시",
        "physical_damage": {1: {"flat": 8750000, "scale": (1.0, 1.5)}},
        "line_max_hp_pct": 0.20,
        "splash_radius": 750.0,
        "splash_pct_of_skill": {1: 1.00, 2: 0.80},
        "extra_target_per_damage": {2: 300000},
        "cooldown": 3.0,
    },
    ("H05N", "A0JG"): {
        "trigger": "마나 135",
        "radius": 800.0,
        "hit_damage": 360000,
        "str_scale": 4000,
        "hits": {1: 14, 2: 16},
        "line_max_hp_pct": 0.10,
        "boss_max_hp_pct": {2: 0.03},
    },
    ("H096", "A0KD"): {
        "trigger": "공격시",
        "chance": 0.125,
        "radius": 485.0,
        "magic_damage": 175000,
        "current_hp_pct": 0.004,
        "slow_pct": 0.99,
        "slow_seconds": 3.0,
        "berserk_current_hp_pct": 0.33,
    },
    ("h04E", "A0LZ"): {
        "trigger": "패시브 오라",
        "ally_damage_pct": 0.11,
        "scope": "맵 전체",
    },
    ("h04Q", "A0RX"): {
        "trigger": "매 공격시 / 마마의 불꽃 칼",
        "every_attack_radius": 450.0,
        "every_attack_pct_of_base": 0.66,
        "every_attack_flat": 333333,
        "flame_chance": 0.18,
        "flame_radius": 600.0,
        "flame_pct_of_effect": {1: 3.00},
        "flame_flat": {2: 999999},
        "flame_pct_of_base": {2: 1.99},
        "single_bonus_pct": 0.50,
        "stun_seconds": 1.0,
    },
    ("h04Q", "A0RZ"): {
        "trigger": "공격시",
        "chance": 0.125,
        "radius": 900.0,
        "magic_damage": 1750000,
        "single_fixed_damage": 4500000,
        "line_execute": True,
        "soul_stack_chance": {1: 0.185},
    },
    ("H0B2", "A0X4"): {
        "trigger": "기본 공격시",
        "radius": 525.0,
        "explosive_pct_of_attack": 0.50,
        "crit_chance": 0.20,
        "crit_mult": 3.0,
        "stun_seconds": {1: 0.5, 2: 1.0},
        "hydra_chance": {2: 0.08},
        "hydra_hits": {2: 9},
        "hydra_damage": {2: {"flat": 85000, "scale": (1.0, 1.5)}},
        "hydra_boss_max_hp_pct": {2: 0.0085},
    },
    ("H097", "A0ZG"): {
        "trigger": "공격시 / 마나 50",
        "chance": 0.125,
        "mana_cost": 40,
        "cast_seconds": 0.5,
        "radius": 700.0,
        "magic_damage": 2250000,
        "stun_seconds": 3.0,
        "explosive_amp": {2: 0.05},
        "ice_glove": {"seconds": {2: 2.0}, "radius": {2: 475.0}, "damage": {2: 47500}},
    },
    ("H0CO", "A1CV"): {
        "trigger": "체력 150",
        "radius": 700.0,
        "magic_damage": 3550000,
        "max_hp_pct_per_buff": {2: 0.004},
    },
}

UNRESOLVED = {
    ("h04F", "A0IH"): "w3a tooltip is empty at both ranks; the effect is scripted only",
}

_PRIORITY = ("damage", "magic_damage", "physical_damage", "hit_damage", "quake_damage",
             "line_damage", "blast_damage", "per_hit_fixed_per_level", "separate")
_RADIUS = ("radius", "quake_radius", "strong_radius", "base_radius", "line_radius",
           "magic_radius", "slow_radius", "aura_radius", "petrify_radius", "flame_radius")


def _at(value, rank: int):
    if isinstance(value, dict):
        if rank in value:
            return value[rank]
        base = value.get(1)
        return base
    if isinstance(value, (int, float)):
        return value
    return None


def _mean(value):
    if isinstance(value, dict) and "flat" in value:
        scale = value.get("scale") or (1.0, 1.0)
        return float(value["flat"]) * (float(scale[0]) + float(scale[1])) / 2.0
    if isinstance(value, (int, float)):
        return float(value)
    return None


def _effective_rank(unit: str, ability: str, rank: int) -> int:
    if rank > 1 and (unit, ability) in RANK2_UNRESOLVED:
        return 1
    return rank


def trait_procs(rank: int = 1) -> dict:
    from ordr.skills import ProcSkill
    out = {}
    for (unit, ability), spec in TRAIT_SKILLS.items():
        rank_eff = _effective_rank(unit, ability, rank)
        chance = None
        for key in ("chance", "stun_chance", "petrify_chance", "flame_chance", "hydra_chance", "quake_chance"):
            chance = _at(spec.get(key), rank_eff)
            if chance is not None:
                break
        if chance is None:
            continue
        chance = float(chance)
        if chance > 1.0:
            chance = chance / 100.0
        if not 0 < chance <= 1:
            continue
        damage = None
        for key in _PRIORITY:
            damage = _mean(_at(spec.get(key), rank_eff))
            if damage:
                break
        radius = 0.0
        for key in _RADIUS:
            val = _at(spec.get(key), rank_eff)
            if isinstance(val, (int, float)) and val:
                radius = float(val)
                break
        if not damage:
            continue
        hits = _at(spec.get("hits"), rank_eff)
        if isinstance(hits, (int, float)) and hits:
            damage = damage * float(hits)
        out[unit] = ProcSkill(unit=unit, chance=chance, damage=float(damage), radius=radius, spell=True)
    return out

RANK2_UNRESOLVED = {
    ("h04G", "A0QS"): (
        "rank 2 is a 0.9s buff: every attack during it deals 90k magic plus 90k per accumulated hit, "
        "which a single per-attack proc cannot express"
    ),
}

RANK2_IDENTICAL = {
    ("H096", "A0KD"): "rank 2 restates the same numbers, so rank 1 values stand",
}
