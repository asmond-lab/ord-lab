"""Autonomous learner plumbing shared by every training / evaluation entry (step35).

Contract (user goal: the environment is the map, the learner learns strategy by itself):
  * env: EpisodeEnv(profile='autonomous', control_mode='policy', FidelityConfig(wisp_track='held')) - the same
    production reset eval_preflight probes. No compat profile, no legacy driver, no teacher.
  * action: ONLY the learned policy's choice, sampled from its softmax over `policy_legal_actions(obs)`, which is
    derived from env.legal_action_mask (env_smoke.legal_actions -> mask entries 'allowed'). Nothing substitutes,
    defers or repairs a choice; an action the env rejects is recorded, never replaced.
  * reward: the env's own terminal reward only (REWARD_CLEAR=+1 on the map clear, REWARD_DEFEAT=-1 on the map
    loss). Truncation by the runner's step budget is 0 and excluded from the gradient. No shaping term exists.
  * seeds: train seeds come from the train split (1000-9999), evaluation seeds from the validation split (500-999).
    The two sets must be disjoint and must avoid the contaminated / held-out ranges 0-299 and 10000-10299.
  * gate: every entry calls eval_preflight.require_eval_ready(entry, purpose, difficulty=<declared>) as its first
    statement, before any directory, env, episode, fit or write.
"""
from __future__ import annotations

import dataclasses
import random

from ordr.env import REWARD_CLEAR, REWARD_DEFEAT, EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.linear_policy import LinearSoftmaxPolicy
from ordr.rules import Difficulty

TRAIN_SPLIT = (1000, 10000)        # eval_seeds.SPLIT_META['train']
EVAL_SPLIT = (500, 1000)           # eval_seeds.SPLIT_META['validation']
FORBIDDEN_RANGES = ((0, 300), (10000, 10300))  # contaminated legacy seeds and the held-out final seeds
TRAIN_SEEDS = tuple(range(2000, 2020))
EVAL_SEEDS = tuple(range(500, 520))
MAX_STEPS = 2500
TRAIN_POLICY_SEED = 7
EVAL_POLICY_SEED = 99
LEARNING_RATE = 4.0


def _in(seed, rng):
    return rng[0] <= seed < rng[1]


def validate_seeds(train_seeds=(), eval_seeds=()):
    train_seeds, eval_seeds = tuple(train_seeds), tuple(eval_seeds)
    for s in train_seeds + eval_seeds:
        if any(_in(s, r) for r in FORBIDDEN_RANGES):
            raise ValueError(f'seed {s} is in a contaminated/held-out range {FORBIDDEN_RANGES}')
    for s in train_seeds:
        if not _in(s, TRAIN_SPLIT):
            raise ValueError(f'train seed {s} outside train split {TRAIN_SPLIT}')
    for s in eval_seeds:
        if not _in(s, EVAL_SPLIT):
            raise ValueError(f'eval seed {s} outside validation split {EVAL_SPLIT}')
    overlap = set(train_seeds) & set(eval_seeds)
    if overlap:
        raise ValueError(f'train and eval seeds overlap: {sorted(overlap)}')
    return train_seeds, eval_seeds


def as_difficulty(difficulty):
    if difficulty is None:
        raise ValueError('difficulty must be declared explicitly')
    if isinstance(difficulty, str):
        return Difficulty[difficulty.upper()]
    return Difficulty(int(difficulty))


# step37 (user decision 05:23 KST, item 3): the story is map behaviour, not an option. r7F (:68388, oQ condition
# :83503, evaluated at game start :5197) spawns stage 0 at Oc on EVERY difficulty; each stage kill pays its reward and
# spawns the next (e.g. u7F :71420-:71425); o0o :62253-:62300 ends the game at the end of round 35 on Lp 3/4/5/6 when
# rv<=9/11/12/13. Units reach the story only by walking into their entry rect (RiF :26933) and leave through hc (HiF
# :14958), so the autonomous env always runs the spatial track with the source story payout (story_rewards.STAGES).
AUTONOMOUS_STORY_TRACK = 'cited-route'
AUTONOMOUS_STEP_MODE = 'event'  # step38: decisions on the game clock (DECISION_INTERVAL grid + 'wait' to clock events)


def autonomous_config(config=None):
    """The autonomous profile requires the held-wisp track and the simulated story; other tracks are forwarded unchanged."""
    base = FidelityConfig() if config is None else config
    return dataclasses.replace(base, wisp_track='held', story_track=AUTONOMOUS_STORY_TRACK,
                               hidden_track='cited-air')  # step39: 히든미션 air raid (not uncited army-absence)


def autonomous_spatial():
    from ordr import world as WORLD
    return WORLD.GROUND_GRID_MODE


def make_env(seed, difficulty, config=None):
    env = EpisodeEnv()
    # step38: event step mode, so the game clock runs between decisions (casts land, cooldowns expire, 'wait').
    env.reset(seed, as_difficulty(difficulty), config=autonomous_config(config),
              control_mode='policy', profile='autonomous', spatial=autonomous_spatial(), step_mode=AUTONOMOUS_STEP_MODE)
    return env


def rollout(policy, seed, difficulty, policy_rng, max_steps=MAX_STEPS, store_phis=True, config=None):
    """One episode, actions sampled by `policy` only. Return = env terminal reward (0 if truncated)."""
    env = make_env(seed, difficulty, config)
    steps, accepted, env_reward = [], 0, 0
    while not env.terminated and len(steps) < max_steps:
        obs = env.observe()
        action, _logp, info = policy.act(obs, policy_rng)
        _obs, reward, _done, step_info = env.step(action)
        env_reward += reward
        ok = bool(step_info.get('accepted'))
        accepted += ok
        rec = {'action': action, 'index': info['index'], 'probs': info['probs'], 'accepted': ok}
        if store_phis:
            rec['phis'] = info['phis']
        steps.append(rec)
    truncated = not env.terminated
    lost = bool(env.lost)
    win = bool(env.terminated and not lost)
    ret = 0 if truncated else (REWARD_DEFEAT if lost else REWARD_CLEAR)
    assert truncated or ret == env_reward, (ret, env_reward)  # the return IS the env's terminal reward
    return {'seed': seed, 'difficulty': as_difficulty(difficulty).name, 'profile': env.profile,
            'roll_source': getattr(env, 'roll_source', None), 'n_steps': len(steps), 'truncated': truncated,
            'win': win, 'lost': lost, 'terminated': bool(env.terminated), 'reward': ret, 'rounds': env.r,
            'valid_action_rate': (accepted / len(steps)) if steps else 1.0, 'steps': steps,
            'control_mode': 'policy', 'result': env.result()}


def train_passes(policy, difficulty, seeds, n_passes, lr, rng, max_steps=MAX_STEPS, on_rollout=None):
    """REINFORCE passes on the env terminal reward. Internal: callers must have passed the preflight gate."""
    reports = []
    for p in range(n_passes):
        batch = []
        for s in seeds:
            rec = rollout(policy, s, difficulty, rng, max_steps=max_steps, store_phis=True)
            if on_rollout is not None:
                on_rollout(rec, p)
            batch.append(rec)
        rep = policy.update(batch, lr=lr)
        rep['pass'] = p
        reports.append(rep)
        del batch
    return reports


def evaluate_rows(policy, difficulty, seeds, rng, max_steps=MAX_STEPS, config=None):
    """Internal: callers must have passed the preflight gate and validated the seeds."""
    if policy is None:
        raise ValueError('evaluation needs a learned policy; there is no hand-written fallback')
    rows = []
    for s in seeds:
        rec = rollout(policy, s, difficulty, rng, max_steps=max_steps, store_phis=False, config=config)
        rec.pop('steps')
        rows.append(rec)
    return rows


def train(difficulty, seeds=TRAIN_SEEDS, n_passes=3, lr=LEARNING_RATE, policy_seed=TRAIN_POLICY_SEED,
          max_steps=MAX_STEPS, policy=None, entry='autonomous_rl.train'):
    from ordr import eval_preflight as _EP
    _EP.require_eval_ready(entry, 'train', difficulty=as_difficulty(difficulty))
    seeds, _ = validate_seeds(seeds, ())
    policy = policy if policy is not None else LinearSoftmaxPolicy()
    return policy, train_passes(policy, difficulty, seeds, n_passes, lr, random.Random(policy_seed), max_steps)


def evaluate(policy, difficulty, seeds=EVAL_SEEDS, eval_policy_seed=EVAL_POLICY_SEED, max_steps=MAX_STEPS,
             train_seeds=TRAIN_SEEDS, entry='autonomous_rl.evaluate'):
    from ordr import eval_preflight as _EP
    _EP.require_eval_ready(entry, 'eval', difficulty=as_difficulty(difficulty))
    if policy is None:
        raise ValueError('evaluation needs a learned policy; there is no hand-written fallback')
    _, seeds = validate_seeds(train_seeds, seeds)
    return evaluate_rows(policy, difficulty, seeds, random.Random(eval_policy_seed), max_steps)


def dry_run(difficulty, seed=None, max_steps=MAX_STEPS, entry='autonomous_rl.dry_run'):
    """Plumbing check: preflight, then ONE episode with a random-init (all-zero weights = uniform over legal actions)
    policy. Reports that it ran and how it ended structurally; deliberately returns no reward/score."""
    from ordr import eval_preflight as _EP
    _EP.require_eval_ready(entry, 'train', difficulty=as_difficulty(difficulty))
    seed = TRAIN_SEEDS[0] if seed is None else seed
    validate_seeds((seed,), ())
    rec = rollout(LinearSoftmaxPolicy(), seed, difficulty, random.Random(TRAIN_POLICY_SEED), max_steps=max_steps,
                  store_phis=False)
    return {'ran': True, 'seed': seed, 'difficulty': rec['difficulty'], 'profile': rec['profile'],
            'roll_source': rec['roll_source'], 'terminated': rec['terminated'], 'truncated': rec['truncated'],
            'n_steps': rec['n_steps'], 'valid_action_rate': rec['valid_action_rate']}


def run_policy_episode(seed, *, difficulty, policy, rng, config=None, max_steps=MAX_STEPS):
    """One evaluation episode driven by `policy`; returns env.result() (EpisodeResult). Gate/seed checks are the
    caller's first statements."""
    rec = rollout(policy, seed, difficulty, rng, max_steps=max_steps, store_phis=False, config=config)
    res = rec['result']
    try:
        res.truncated = rec['truncated']  # runner budget, not a map outcome
    except (AttributeError, TypeError):
        pass
    return res

