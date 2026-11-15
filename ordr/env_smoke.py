"""Bounded random-legal smoke against the heuristic baseline.

Not an evaluation, not training, and not a parity or clearance claim.
The policy RNG is independent of the environment RNG. Truncation is a
runner action budget, not a gameplay timeout and not a loss.
"""
from __future__ import annotations

import json
import random
from pathlib import Path

from ordr.env import EpisodeEnv
from ordr.legacy_drivers import play_current_heuristic
from ordr.fidelity import FidelityConfig


SKIP_MASK_KEYS = {
    'portal_story_entry',
    'portal_story_return',
    'story_attack',
    'attack_in_range_lane',
    'available_fuses',
    'available_research',
}


def legal_actions(obs):
    mask = obs['mask']
    actions = []
    for key, status in mask.items():
        if key in SKIP_MASK_KEYS:
            continue
        if status == 'allowed':
            actions.append(key)
    for ability in mask.get('available_fuses') or []:
        actions.append('fuse:' + ability)
    for uid in mask.get('available_research') or []:
        actions.append('research:' + uid)
    return actions


def run_random_legal_smoke(seeds, policy_seed=7, max_steps=200, path=None):
    report = {
        'policy_seed': policy_seed,
        'max_steps': max_steps,
        'control_mode': 'policy',
        'claim': 'smoke only; differences versus heuristic are expected; not a baseline match certificate and not clearance',
        'parity_claimed': False,
        'notes': (
            'Random-legal policy RNG is independent of env RNG. '
            'Truncation is the runner action budget, not a fake gameplay timeout. '
            'Policy mode disables hidden buy_upgrades and in-combat H0AZ/h06F spending. '
            'Replay W3Gs are command-only and are not used as state-action labels.'
        ),
        'reward': {'clear': 1, 'defeat': -1, 'truncated': 0},
        'fidelity': {'story_track': 'off', 'armor_track': 'on'},
        'seeds': [],
    }
    for seed in seeds:
        heuristic_env = EpisodeEnv()
        heuristic_env.reset(seed, config=FidelityConfig(), control_mode='legacy')
        heuristic = play_current_heuristic(heuristic_env)
        env = EpisodeEnv()
        obs = env.reset(seed, config=FidelityConfig(), control_mode='policy')
        policy_rng = random.Random(policy_seed)
        action_counts = {}
        rewards = []
        n_steps = 0
        while not env.terminated and n_steps < max_steps:
            actions = legal_actions(obs)
            if not actions:
                break
            action = policy_rng.choice(actions)
            obs, reward, _done, info = env.step(action)
            n_steps += 1
            name = info.get('effective_action', action)
            action_counts[name] = action_counts.get(name, 0) + 1
            rewards.append(reward)
        truncated = not env.terminated
        result = env.result()
        report['seeds'].append({
            'seed': seed,
            'heuristic': {
                'win': heuristic.win,
                'rounds': heuristic.rounds,
                'gold': heuristic.gold,
                'wood': heuristic.wood,
                'n_units': len(heuristic.units),
                'deaths_left': heuristic.deaths_left,
                'fusions': heuristic.fusions,
                'researched': heuristic.researched,
                'boss_timeout': heuristic.boss_timeout,
            },
            'random_legal': {
                'policy_rng_seed': policy_seed,
                'win': bool(result.win) and not truncated,
                'rounds': env.r,
                'gold': env.res['gold'],
                'wood': env.res['wood'],
                'n_units': len(env.army),
                'deaths': env.deaths,
                'lost': bool(env.lost),
                'terminated': bool(env.terminated),
                'truncated': truncated,
                'truncated_marked_as_loss': False,
                'n_steps': n_steps,
                'action_counts': action_counts,
                'reward_sum': sum(rewards),
            },
        })
    if path is not None:
        out = Path(path)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(report, indent=2), encoding='utf8')
    return report


if __name__ == '__main__':
    run_random_legal_smoke(
        seeds=(1000, 1001, 1002, 1003, 1004),
        policy_seed=7,
        max_steps=200,
        path='scratch/replay_audit/policy_smoke_train1000_1004.json',
    )
