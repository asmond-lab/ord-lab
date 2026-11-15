"""Policy-only rollout driver. No teacher, no fallback action, no deferral.

`train_policy` is gated by `eval_preflight.require_eval_ready` with the declared difficulty as its first statement and
then trains through ordr.autonomous_rl (profile='autonomous', learned policy only, env terminal reward only).
`play_autonomous` executes exactly the action the policy chose; an illegal choice raises instead of being silently
replaced by a hand-written better action.
"""
from __future__ import annotations

from ordr.linear_policy import LinearSoftmaxPolicy, policy_legal_actions
from ordr.rules import Difficulty

MAX_STEPS = 2500


def train_policy(difficulty: Difficulty = Difficulty.EASY, seeds=None, out_dir=None, max_steps=MAX_STEPS, n_passes=1):
    from ordr import eval_preflight as _EP
    from ordr import autonomous_rl as ARL
    _EP.require_eval_ready('policy_driver.train_policy', 'train', difficulty=ARL.as_difficulty(difficulty))
    import random
    train_seeds, _ = ARL.validate_seeds(tuple(seeds) if seeds is not None else ARL.TRAIN_SEEDS, ())
    policy = LinearSoftmaxPolicy()
    reports = ARL.train_passes(policy, difficulty, train_seeds, n_passes, ARL.LEARNING_RATE,
                               random.Random(ARL.TRAIN_POLICY_SEED), max_steps)
    if out_dir is not None:
        from pathlib import Path
        Path(out_dir).mkdir(parents=True, exist_ok=True)
        policy.save(Path(out_dir) / 'weights.json')
    return policy, reports


def play_autonomous(env, policy, max_steps=None):
    """Execute the policy's choices. Raises on an illegal choice; never substitutes one."""
    if getattr(env, 'profile', 'compat') != 'autonomous':
        raise ValueError("play_autonomous requires profile='autonomous'")
    if policy is None:
        raise ValueError('play_autonomous needs an explicit policy')
    limit = MAX_STEPS if max_steps is None else max_steps
    steps = []
    r0 = env.r
    while not env.terminated and len(steps) < limit:
        obs = env.observe()
        action, _idx = policy.act_argmax(obs)
        if action is None:
            raise RuntimeError('policy produced no action; no fallback in autonomous play')
        _o, reward, _done, info = env.step(action)
        steps.append({'selected': action, 'executed': info['effective_action'],
                      'accepted': info['accepted'], 'reward': reward})
        if not info['accepted']:
            raise RuntimeError(f'policy selected an illegal action {action!r}')
    truncated = not env.terminated
    outcome = None
    if env.terminated:
        outcome = 'win' if getattr(env, 'won', None) or getattr(env, 'win', None) else 'loss_or_end'
    return {'profile': env.profile, 'roll_source': getattr(env, 'roll_source', 'unknown'),
            'source_verified': False,
            'steps': steps, 'teacher_calls': 0, 'deferrals': 0, 'fallbacks': 0,
            'terminated': bool(env.terminated), 'truncated': truncated,
            'truncation_reason': 'max_steps' if truncated else None,
            'outcome': outcome, 'budget': limit, 'round_start': r0, 'round_end': env.r,
            'advances': sum(1 for s in steps if s['executed'] == 'advance')}
