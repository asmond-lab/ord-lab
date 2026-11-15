"""Frozen-first auxiliary HP training on EpisodeEnv policy mode.

Env terminal reward stays clear=+1 / defeat=-1. The auxiliary score is a
trainer-only return defined in ordr.aux_objective.
"""
from __future__ import annotations

import json
import random
import sys
import time
from pathlib import Path

from ordr.aux_objective import (
    CLEAR_BONUS,
    OBJECTIVE_FORMULA,
    OBJECTIVE_NAME,
    summarize_scores,
)
from ordr.learn_smoke import (
    EVAL_POLICY_SEED,
    LEARNING_RATE,
    MAX_EPISODES,
    MAX_STEPS,
    N_PASSES,
    SOURCE_FILES,
    TRAIN_POLICY_SEED,
    TRAIN_SEEDS,
    evaluate_policy,
    file_sha256,
    json_sha256,
    ledger_row,
    rollout,
)
from ordr.linear_policy import FEATURE_SCHEMA, LinearSoftmaxPolicy

DIAG_SEEDS = TRAIN_SEEDS
OPTIONAL_DIAG_SEEDS = tuple(range(1020, 1040))
PROMISING_RULE = (
    'optional TRAIN 1020-1039 eval only if trained.mean_aux > frozen.mean_aux '
    'and parameter_delta_l2 > 0 and trained.clears >= frozen.clears; '
    'not validation and not final 10000-10299'
)


def _compact_diag(rec):
    diagnostics = rec.get('boss_diagnostics') or {}
    bosses = {}
    for round_id, row in (diagnostics.get('bosses') or {}).items():
        bosses[str(round_id)] = {
            'initial': row.get('initial'),
            'remaining': row.get('remaining'),
            'remaining_ratio': row.get('remaining_ratio'),
            'damage_fraction': row.get('damage_fraction'),
            'killed': row.get('killed'),
        }
    counts = {}
    for step in rec.get('steps') or []:
        name = step['action']
        counts[name] = counts.get(name, 0) + 1
    return {
        'seed': rec['seed'],
        'win': rec['win'],
        'lost': rec['lost'],
        'truncated': rec['truncated'],
        'env_reward': rec.get('env_reward', rec.get('reward')),
        'aux_score': rec.get('aux_score'),
        'rounds': rec['rounds'],
        'death_round': diagnostics.get('death_round'),
        'boss_timeout': diagnostics.get('boss_timeout'),
        'bosses_killed': diagnostics.get('bosses_killed'),
        'failed_boss_round': diagnostics.get('failed_boss_round'),
        'failed_damage_fraction': diagnostics.get('failed_damage_fraction'),
        'bosses': bosses,
        'n_steps': rec['n_steps'],
        'valid_action_rate': rec['valid_action_rate'],
        'action_counts': counts,
    }


def evaluate_with_aux(policy, seeds, eval_seed, max_steps=MAX_STEPS):
    rng = random.Random(eval_seed)
    rows = []
    for seed in seeds:
        rec = rollout(policy, seed, rng, max_steps=max_steps, store_phis=False)
        rows.append(_compact_diag(rec))
    return rows


def _stats(rows):
    scored = [row['aux_score'] for row in rows if not row['truncated']]
    summary = summarize_scores([row['aux_score'] for row in rows])
    failed_remaining = []
    failed_ratio = []
    for row in rows:
        bosses = row.get('bosses') or {}
        failed = row.get('failed_boss_round')
        if failed is None:
            continue
        info = bosses.get(str(failed)) or bosses.get(failed) or {}
        if info.get('remaining') is not None:
            failed_remaining.append(info['remaining'])
            failed_ratio.append(info.get('remaining_ratio'))
    return {
        'n': len(rows),
        'clears': sum(1 for row in rows if row['win']),
        'losses': sum(1 for row in rows if row['lost'] and not row['truncated']),
        'truncations': sum(1 for row in rows if row['truncated']),
        'mean_rounds': sum(row['rounds'] for row in rows) / max(len(rows), 1),
        'mean_env_reward': sum(row['env_reward'] for row in rows) / max(len(rows), 1),
        'aux': summary,
        'mean_aux_scored': (sum(scored) / len(scored)) if scored else None,
        'death_rounds': sorted({row['death_round'] for row in rows}),
        'failed_boss_rounds': sorted({row['failed_boss_round'] for row in rows if row.get('failed_boss_round') is not None}),
        'failed_remaining_hp': {
            'n': len(failed_remaining),
            'min': min(failed_remaining) if failed_remaining else None,
            'max': max(failed_remaining) if failed_remaining else None,
            'mean': (sum(failed_remaining) / len(failed_remaining)) if failed_remaining else None,
        },
        'failed_remaining_ratio': {
            'n': len(failed_ratio),
            'min': min(failed_ratio) if failed_ratio else None,
            'max': max(failed_ratio) if failed_ratio else None,
            'mean': (sum(x for x in failed_ratio if x is not None) / len(failed_ratio)) if failed_ratio else None,
        },
        'valid_action_rate': sum(row['valid_action_rate'] for row in rows) / max(len(rows), 1),
    }


def _diagnose_identical(rows):
    death = {}
    remaining = {}
    killed = {}
    for row in rows:
        death[row['death_round']] = death.get(row['death_round'], 0) + 1
        remaining[row.get('failed_boss_round')] = remaining.get(row.get('failed_boss_round'), 0) + 1
        killed[row.get('bosses_killed')] = killed.get(row.get('bosses_killed'), 0) + 1
    return {
        'reason': 'all scored auxiliary returns identical; training skipped to avoid a zero-advantage update',
        'death_round_counts': death,
        'failed_boss_round_counts': {str(key): value for key, value in remaining.items()},
        'bosses_killed_counts': killed,
        'sample_action_counts': rows[0]['action_counts'] if rows else {},
    }


def run_aux_experiment(
    out_dir,
    seeds=DIAG_SEEDS,
    n_passes=N_PASSES,
    max_steps=MAX_STEPS,
    train_policy_seed=TRAIN_POLICY_SEED,
    eval_policy_seed=EVAL_POLICY_SEED,
    lr=LEARNING_RATE,
):
    from ordr import eval_preflight as _EP
    _EP.require_eval_ready('aux_train.run_aux_experiment', 'train')  # step 30: first statement, before dirs/envs/fit/write
    seeds = tuple(seeds)
    if len(seeds) * n_passes > MAX_EPISODES:
        raise ValueError('predefined cap is max 60 training episodes')
    if any(seed < 1000 or seed > 9999 for seed in seeds):
        raise ValueError('only TRAIN seeds 1000-9999 are allowed')
    if any(10000 <= seed <= 10299 for seed in seeds):
        raise ValueError('final seeds are held out')
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    objective = {
        'name': OBJECTIVE_NAME,
        'formula': OBJECTIVE_FORMULA,
        'clear_bonus': CLEAR_BONUS,
        'env_terminal_reward': {'clear': 1, 'defeat': -1, 'unchanged': True},
        'hp_source': (
            'initial = spawn HP from round_units used in simulate_round_combat; '
            'remaining = lane HP summed into boss_left after conservative armor-on combat'
        ),
        'not_used': ['planner expected DPS', 'optimistic engine', 'AoE fabricated rewards', 'W3G BC labels'],
        'baseline': (
            'leave-one-out batch baseline: A_i = r_i - mean_{j!=i} r_j '
            '= r_i - (sum(r) - r_i)/(n-1) for n>=2; identical returns keep A_i=0'
        ),
        'truncation': 'excluded from gradient and reported separately; not a win',
        'promising_rule': PROMISING_RULE,
    }
    (out / 'objective.json').write_text(json.dumps(objective, indent=2), encoding='utf8')
    policy = LinearSoftmaxPolicy()
    before_path = out / 'weights_before.json'
    policy.save(before_path)
    frozen_rows = evaluate_with_aux(policy, seeds, eval_policy_seed, max_steps=max_steps)
    frozen_stats = _stats(frozen_rows)
    (out / 'frozen_diagnostics.json').write_text(json.dumps({
        'stats': frozen_stats,
        'rows': frozen_rows,
    }, indent=2), encoding='utf8')
    result = {
        'trained': False,
        'skipped_training': False,
        'frozen': frozen_stats,
    }
    if frozen_stats['aux']['all_identical']:
        diagnosis = _diagnose_identical(frozen_rows)
        result['skipped_training'] = True
        result['diagnosis'] = diagnosis
        (out / 'training_skipped.json').write_text(json.dumps(diagnosis, indent=2), encoding='utf8')
        _write_provenance(out, seeds, n_passes, max_steps, train_policy_seed, eval_policy_seed, lr, objective, trained=False)
        (out / 'metrics.json').write_text(json.dumps(result, indent=2), encoding='utf8')
        return result

    train_rng = random.Random(train_policy_seed)
    train_ledger = []
    pass_reports = []
    started = time.time()
    for pass_index in range(n_passes):
        batch = []
        for seed in seeds:
            rec = rollout(policy, seed, train_rng, max_steps=max_steps, store_phis=True)
            row = _compact_diag(rec)
            row['pass'] = pass_index
            train_ledger.append(row)
            batch.append({
                'steps': rec['steps'],
                'reward': rec['aux_score'] if rec['aux_score'] is not None else 0.0,
                'truncated': rec['truncated'],
            })
        report = policy.update(batch, lr=lr, baseline='loo')
        report['pass'] = pass_index
        pass_reports.append(report)
        del batch
    elapsed = time.time() - started
    after_path = out / 'weights_after.json'
    policy.save(after_path)
    trained_rows = evaluate_with_aux(policy, seeds, eval_policy_seed, max_steps=max_steps)
    trained_stats = _stats(trained_rows)
    before_payload = json.loads(before_path.read_text(encoding='utf8'))
    after_payload = json.loads(after_path.read_text(encoding='utf8'))
    delta = float(sum((a - b) ** 2 for a, b in zip(after_payload['weights'], before_payload['weights'])) ** 0.5)
    frozen_mean = frozen_stats['mean_aux_scored'] or 0.0
    trained_mean = trained_stats['mean_aux_scored'] or 0.0
    promising = (
        trained_mean > frozen_mean
        and delta > 0.0
        and trained_stats['clears'] >= frozen_stats['clears']
    )
    optional = None
    if promising:
        optional_rows = evaluate_with_aux(policy, OPTIONAL_DIAG_SEEDS, eval_policy_seed, max_steps=max_steps)
        frozen_optional = evaluate_with_aux(
            LinearSoftmaxPolicy.load(before_path), OPTIONAL_DIAG_SEEDS, eval_policy_seed, max_steps=max_steps
        )
        optional = {
            'seeds': list(OPTIONAL_DIAG_SEEDS),
            'use': 'untouched neighboring TRAIN diagnostic; not validation and not final',
            'frozen': _stats(frozen_optional),
            'trained': _stats(optional_rows),
            'rows_trained': optional_rows,
            'rows_frozen': frozen_optional,
        }
    result = {
        'trained': True,
        'skipped_training': False,
        'elapsed_seconds': elapsed,
        'frozen': frozen_stats,
        'trained_eval': trained_stats,
        'parameter_delta_l2': delta,
        'pass_reports': pass_reports,
        'promising': promising,
        'optional_train_1020_1039': optional,
        'improvement_note': (
            'Same TRAIN seeds and eval policy RNG 99. Auxiliary score is not a clear. '
            'No generalization claim.'
        ),
    }
    (out / 'weights_before.sha256').write_text(json_sha256(before_payload) + '\n', encoding='utf8')
    (out / 'weights_after.sha256').write_text(json_sha256(after_payload) + '\n', encoding='utf8')
    (out / 'feature_schema.json').write_text(json.dumps(list(FEATURE_SCHEMA), indent=2), encoding='utf8')
    (out / 'train_ledger.json').write_text(json.dumps(train_ledger, indent=2), encoding='utf8')
    (out / 'trained_diagnostics.json').write_text(json.dumps({
        'stats': trained_stats,
        'rows': trained_rows,
    }, indent=2), encoding='utf8')
    _write_provenance(
        out, seeds, n_passes, max_steps, train_policy_seed, eval_policy_seed, lr, objective,
        trained=True,
        extra={
            'weights_before_sha256': json_sha256(before_payload),
            'weights_after_sha256': json_sha256(after_payload),
        },
    )
    (out / 'metrics.json').write_text(json.dumps({
        key: value for key, value in result.items() if key != 'optional_train_1020_1039'
    } | {'optional_train_1020_1039': (
        {k: optional[k] for k in optional if not str(k).startswith('rows')} if optional else None
    )}, indent=2), encoding='utf8')
    if optional:
        (out / 'optional_1020_1039.json').write_text(json.dumps(optional, indent=2), encoding='utf8')
    return result


def _write_provenance(out, seeds, n_passes, max_steps, train_policy_seed, eval_policy_seed, lr, objective, trained, extra=None):
    files = SOURCE_FILES + ('ordr/aux_objective.py', 'ordr/aux_train.py')
    payload = {
        'control_mode': 'policy',
        'fidelity': {'story_track': 'off', 'armor_track': 'on'},
        'train_seeds': list(seeds),
        'validation_seeds_used': [],
        'final_seeds_used': [],
        'n_passes': n_passes,
        'max_steps': max_steps,
        'train_policy_seed': train_policy_seed,
        'eval_policy_seed': eval_policy_seed,
        'learning_rate': lr,
        'trained': trained,
        'objective': objective,
        'source_hashes': {path: file_sha256(path) for path in files},
        'python': sys.version,
        'claim': (
            'Trainer-only auxiliary HP score on EpisodeEnv simulator transitions. '
            'Not a claimed clear, not W3G behavior cloning, not a map or performance bound.'
        ),
    }
    if extra:
        payload.update(extra)
    (out / 'provenance.json').write_text(json.dumps(payload, indent=2), encoding='utf8')


if __name__ == '__main__':
    stamp = time.strftime('%Y%m%d-%H%M')
    dest = Path('scratch/replay_audit/train_runs') / (stamp + '-auxhp')
    result = run_aux_experiment(dest)
    printable = {key: result[key] for key in result if key not in ('optional_train_1020_1039',)}
    if result.get('optional_train_1020_1039'):
        printable['optional_summary'] = {
            key: result['optional_train_1020_1039'][key]
            for key in result['optional_train_1020_1039']
            if not str(key).startswith('rows')
        }
    print(json.dumps(printable, indent=2))
    print('wrote', dest)
