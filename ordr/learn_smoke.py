"""REINFORCE learner entry on the AUTONOMOUS EpisodeEnv (step35 rebuild).

Learns simulator transitions only, through ordr.autonomous_rl: profile='autonomous', actions sampled ONLY from the
learned LinearSoftmaxPolicy over the env's legal-action mask, return = the env's terminal map reward (+1 clear /
-1 defeat; runner truncation 0 and excluded from the gradient). No shaping, no legacy driver, no teacher.
Train seeds (train split) and evaluation seeds (validation split) are disjoint and avoid 0-299 / 10000-10299.
The preflight gate is the first statement and receives the declared difficulty.
Not replay behavior cloning, not a map-fidelity or generalization claim.
"""
from __future__ import annotations

import hashlib
import json
import random
import sys
import time
from pathlib import Path

from ordr import autonomous_rl as ARL
from ordr.env import REWARD_CLEAR, REWARD_DEFEAT
from ordr.linear_policy import FEATURE_SCHEMA, SCHEMA_VERSION, LinearSoftmaxPolicy
from ordr.rules import Difficulty

TRAIN_SEEDS = ARL.TRAIN_SEEDS
EVAL_SEEDS = ARL.EVAL_SEEDS
N_PASSES = 3
MAX_EPISODES = 400
MAX_STEPS = ARL.MAX_STEPS
TRAIN_POLICY_SEED = ARL.TRAIN_POLICY_SEED
EVAL_POLICY_SEED = ARL.EVAL_POLICY_SEED
LEARNING_RATE = ARL.LEARNING_RATE
SOURCE_FILES = (
    'ordr/env.py',
    'ordr/episode.py',
    'ordr/linear_policy.py',
    'ordr/autonomous_rl.py',
    'ordr/learn_smoke.py',
)


def file_sha256(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as handle:
        for chunk in iter(lambda: handle.read(65536), b''):
            digest.update(chunk)
    return digest.hexdigest()


def json_sha256(payload):
    blob = json.dumps(payload, sort_keys=True, separators=(',', ':')).encode('utf8')
    return hashlib.sha256(blob).hexdigest()


def rollout(policy, seed, policy_rng, max_steps=MAX_STEPS, store_phis=True, difficulty=Difficulty.EASY):
    """Autonomous rollout (ARL.rollout); kept as a name for callers of the old API."""
    rec = ARL.rollout(policy, seed, difficulty, policy_rng, max_steps=max_steps, store_phis=store_phis)
    rec.pop('result', None)
    return rec


def summarize_rollouts(rows, label, extra=None):
    def _mean(key):
        values = [row[key] for row in rows if row.get(key) is not None]
        return (sum(values) / len(values)) if values else None

    summary = {
        'label': label,
        'n': len(rows),
        'clears': sum(1 for row in rows if row['win']),
        'losses': sum(1 for row in rows if row['lost'] and not row['truncated']),
        'truncations': sum(1 for row in rows if row['truncated']),
        'mean_rounds': _mean('rounds'),
        'mean_reward': _mean('reward'),
        'mean_steps': _mean('n_steps'),
        'valid_action_rate': _mean('valid_action_rate'),
    }
    if extra:
        summary.update(extra)
    return summary


def evaluate_policy(policy, seeds, eval_seed, max_steps=MAX_STEPS, difficulty=Difficulty.EASY):
    rows = ARL.evaluate_rows(policy, difficulty, seeds, random.Random(eval_seed), max_steps=max_steps)
    for row in rows:
        row.pop('result', None)
        row['eval_policy_seed'] = eval_seed
    return rows


def ledger_row(rec, pass_index=None):
    row = {key: rec.get(key) for key in ('seed', 'n_steps', 'truncated', 'win', 'lost', 'reward', 'rounds',
                                         'valid_action_rate', 'control_mode', 'difficulty')}
    row['pass'] = pass_index
    row['action_counts'] = {}
    for step in rec.get('steps') or []:
        row['action_counts'][step['action']] = row['action_counts'].get(step['action'], 0) + 1
    return row


def run_learn_smoke(
    out_dir,
    difficulty=Difficulty.EASY,
    seeds=TRAIN_SEEDS,
    eval_seeds=EVAL_SEEDS,
    n_passes=N_PASSES,
    max_steps=MAX_STEPS,
    train_policy_seed=TRAIN_POLICY_SEED,
    eval_policy_seed=EVAL_POLICY_SEED,
    lr=LEARNING_RATE,
):
    from ordr import eval_preflight as _EP
    _EP.require_eval_ready('learn_smoke.run_learn_smoke', 'train', difficulty=ARL.as_difficulty(difficulty))  # first statement
    seeds, eval_seeds = ARL.validate_seeds(seeds, eval_seeds)
    if len(seeds) * n_passes > MAX_EPISODES:
        raise ValueError(f'predefined cap is max {MAX_EPISODES} training episodes')
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    policy = LinearSoftmaxPolicy()
    before_path, after_path = out / 'weights_before.json', out / 'weights_after.json'
    policy.save(before_path)
    before_payload = json.loads(before_path.read_text(encoding='utf8'))
    frozen_rows = evaluate_policy(LinearSoftmaxPolicy.load(before_path), eval_seeds, eval_policy_seed, max_steps, difficulty)
    train_ledger = []
    started = time.time()
    pass_reports = ARL.train_passes(policy, difficulty, seeds, n_passes, lr, random.Random(train_policy_seed), max_steps,
                                    on_rollout=lambda rec, p: train_ledger.append(ledger_row(rec, p)))
    policy.save(after_path)
    after_payload = json.loads(after_path.read_text(encoding='utf8'))
    trained_rows = evaluate_policy(LinearSoftmaxPolicy.load(after_path), eval_seeds, eval_policy_seed, max_steps, difficulty)
    elapsed = time.time() - started
    delta = float(sum((a - b) ** 2 for a, b in zip(after_payload['weights'], before_payload['weights'])) ** 0.5)
    provenance = {
        'stamp_note': 'autonomous learner run; not a map or performance bound',
        'profile': 'autonomous', 'control_mode': 'policy', 'difficulty': ARL.as_difficulty(difficulty).name,
        'reward': {'clear': REWARD_CLEAR, 'defeat': REWARD_DEFEAT, 'truncated': 0, 'truncated_excluded_from_update': True,
                   'shaping': None},
        'train_seeds': list(seeds), 'eval_seeds': list(eval_seeds), 'final_seeds_used': [],
        'n_passes': n_passes, 'max_steps': max_steps, 'train_policy_seed': train_policy_seed,
        'eval_policy_seed': eval_policy_seed, 'learning_rate': lr,
        'feature_schema_version': SCHEMA_VERSION,
        'baseline': 'batch mean return over non-truncated episodes',
        'source_hashes': {path: file_sha256(path) for path in SOURCE_FILES},
        'python': sys.version,
        'weights_before_sha256': json_sha256(before_payload), 'weights_after_sha256': json_sha256(after_payload),
    }
    metrics = {
        'elapsed_seconds': elapsed,
        'frozen_initial': summarize_rollouts(frozen_rows, 'frozen_initial'),
        'trained': summarize_rollouts(trained_rows, 'trained'),
        'parameter_delta_l2': delta,
        'pass_reports': pass_reports,
    }
    (out / 'feature_schema.json').write_text(json.dumps(list(FEATURE_SCHEMA), indent=2), encoding='utf8')
    (out / 'provenance.json').write_text(json.dumps(provenance, indent=2), encoding='utf8')
    (out / 'metrics.json').write_text(json.dumps(metrics, indent=2), encoding='utf8')
    (out / 'train_ledger.json').write_text(json.dumps(train_ledger, indent=2), encoding='utf8')
    return {'out_dir': str(out), 'provenance': provenance, 'metrics': metrics}


if __name__ == '__main__':
    stamp = time.strftime('%Y%m%d-%H%M')
    dest = Path('scratch/replay_audit/train_runs') / stamp
    result = run_learn_smoke(dest)
    print(json.dumps(result['metrics'], indent=2, default=str))
    print('wrote', dest)
