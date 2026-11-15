"""Legacy hand-written driver for the compat regression path only (step34 relocation).

`play_current_heuristic` is a human-authored action order (buy supply, buy H0AZ, the unexposed
original spending, select wisp, gamble until GAMBLE_UNTIL, dig, greedy fuse, advance). It is a
strategy, so it lives outside `ordr/env.py` and must never be imported by an autonomous/learning
or evaluation-ready path; tests/test_step34_no_strategy_in_autonomous.py enforces that.
It exists only so the 20 compat fixtures and `episode.run_easy_episode` keep reproducing
byte-identical results. The body is moved verbatim from ordr/env.py.
"""
from __future__ import annotations

from ordr import episode as ep
from ordr.env import EpisodeEnv


def play_current_heuristic(env: EpisodeEnv):
    """Reproduce the existing policy using the same transition functions as step()."""
    if getattr(env, 'control_mode', 'legacy') != 'legacy':
        raise ValueError('play_current_heuristic requires control_mode=legacy')
    while not env.terminated:
        while env.mask()['buy_supply'] == 'allowed':
            env.step('buy_supply')
        if ep.BUY_HIGH:
            while env.mask()['buy_h0az'] == 'allowed':
                env.step('buy_h0az')
        env.apply_unexposed_before_select()
        while env.mask()['select_wisp'] == 'allowed':
            env.step('select_wisp')
        env.apply_unexposed_after_select()
        while env.r < ep.GAMBLE_UNTIL and env.mask()['gamble'] == 'allowed':
            env.step('gamble')
        while env.mask()['dig'] == 'allowed':
            env.step('dig')
        if ep.GREEDY_FUSE_UNTIL_LEGACY is None or env.r < ep.GREEDY_FUSE_UNTIL_LEGACY:
            env.step('fuse')
        env.step('advance')
    return env.result()
