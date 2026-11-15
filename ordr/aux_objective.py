"""Trainer-only auxiliary objective from actual conservative combat boss HP.

This does not change EpisodeEnv win/loss or the env terminal reward
(clear +1 / defeat -1). Observations are not given remaining/future HP.

Declared score
--------------
auxiliary = CLEAR_BONUS * I_clear + N_bosses_killed + failed_boss_damage_fraction

- CLEAR_BONUS = 10.0, dominant over any incomplete run (max N + fraction < 5 on easy).
- N_bosses_killed: count of reached boss rounds (r % 10 == 0, r <= 50) whose
  measured remaining HP is <= 0.
- failed_boss_damage_fraction: if the terminal death round is a boss round with
  remaining HP > 0, 1 - clamp(remaining/initial, 0, 1); otherwise 0.

Later-round survival dominates any earlier partial boss damage because killing
boss k contributes +1, while leftover fraction on boss k is in (0, 1).
Example: fail at 40 with 60% damage (score 3.60) > fail at 30 with 99% (score 2.99).

HP source: initial HP is the spawn HP used in simulate_round_combat
(round_units, same list that is appended to the lane). Remaining HP is
boss_left recorded from the live lane after that conservative armor-on combat,
not planner expected DPS and not a fabricated trace.

Truncated episodes return None and must be excluded from the training gradient.
"""
from __future__ import annotations

CLEAR_BONUS = 10.0
BOSS_PERIOD = 10
BOSS_ROUND_MAX = 50
OBJECTIVE_NAME = 'clear_bonus_plus_ordinal_bosses_plus_failed_fraction'
OBJECTIVE_FORMULA = (
    '10.0 * I_clear + count(reached boss rounds with remaining_hp <= 0) '
    '+ (1 - clamp(remaining/initial, 0, 1)) if death_round is a boss round '
    'with remaining_hp > 0 else 0'
)


def is_boss_round(round_id):
    return isinstance(round_id, int) and 0 < round_id <= BOSS_ROUND_MAX and round_id % BOSS_PERIOD == 0


def remaining_ratio(remaining, initial):
    initial = float(initial)
    if initial <= 0:
        return 0.0
    ratio = float(remaining) / initial
    if ratio < 0.0:
        return 0.0
    if ratio > 1.0:
        return 1.0
    return ratio


def collect_boss_diagnostics(env):
    remaining_map = dict(getattr(env, 'boss_left', {}) or {})
    initial_map = dict(getattr(env, 'boss_hp_initial', {}) or {})
    bosses = {}
    for round_id, remaining in remaining_map.items():
        initial = initial_map.get(round_id)
        if initial is None:
            from ordr.episode import round_units
            spawned = round_units(round_id, env.difficulty)
            initial = sum(hp for hp, _arm, _sp in spawned)
        ratio = remaining_ratio(remaining, initial)
        bosses[int(round_id)] = {
            'initial': float(initial),
            'remaining': float(remaining),
            'remaining_ratio': ratio,
            'damage_fraction': 1.0 - ratio,
            'killed': float(remaining) <= 0.0,
        }
    return {
        'death_round': int(env.r),
        'boss_timeout': bool(getattr(env, 'boss_timeout', False)),
        'lost': bool(env.lost),
        'win': (not env.lost) and env.r >= env.end_round,
        'truncated': False,
        'bosses': bosses,
        'armor_track': getattr(getattr(env, 'config', None), 'armor_track', None),
        'control_mode': getattr(env, 'control_mode', None),
    }


def auxiliary_score(diagnostics):
    if diagnostics.get('truncated'):
        return None
    bosses = diagnostics.get('bosses') or {}

    def _remaining(row):
        if 'remaining' in row:
            return float(row['remaining'])
        return 0.0 if row.get('killed') else 1.0

    def _killed(row):
        return _remaining(row) <= 0.0

    def _damage_fraction(row):
        if 'damage_fraction' in row:
            return float(row['damage_fraction'])
        if 'initial' in row:
            return 1.0 - remaining_ratio(_remaining(row), row['initial'])
        return 0.0

    killed = sum(1 for round_id, row in bosses.items() if is_boss_round(int(round_id)) and _killed(row))
    death_round = int(diagnostics.get('death_round') or 0)
    failed_fraction = 0.0
    failed_round = None
    if is_boss_round(death_round) and death_round in bosses:
        row = bosses[death_round]
        if not _killed(row) and _remaining(row) > 0:
            failed_fraction = _damage_fraction(row)
            failed_round = death_round
    score = (CLEAR_BONUS if diagnostics.get('win') else 0.0) + float(killed) + failed_fraction
    diagnostics['bosses_killed'] = int(killed)
    diagnostics['failed_boss_round'] = failed_round
    diagnostics['failed_damage_fraction'] = failed_fraction
    diagnostics['auxiliary_score'] = score
    return score


def summarize_scores(scores):
    values = [value for value in scores if value is not None]
    if not values:
        return {
            'n': 0,
            'n_scored': 0,
            'all_identical': True,
            'min': None,
            'max': None,
            'mean': None,
            'unique': [],
        }
    unique = sorted(set(round(value, 12) for value in values))
    return {
        'n': len(scores),
        'n_scored': len(values),
        'all_identical': len(unique) == 1,
        'min': min(values),
        'max': max(values),
        'mean': sum(values) / len(values),
        'unique': unique,
    }
