"""6-stage promotion driver for the ORDR objective ladder (environment scaffolding only).

Ladder (ordr.rules.Difficulty, the map's 6-way picker - Lp 1..6, see rules.KOREAN_NAME):

    EASY -> NORMAL -> HARD -> HELL -> GOD(이세계) -> NIGHTMARE(이세계)

A stage may promote to the next only when its unit-count-0 clear rate on HOLDOUT seeds is
>= 0.90, and a stage may only be evaluated/trained after every action family reachable there is
'full' (ordr.action_audit.families via eval_preflight.family_gaps_for). This module makes no
strategy choice: it runs the caller's policy, returns the env's own win/loss, and stops.

UNIT-COUNT-0 DEFINITION (read from the 2.331 map text first, then resolved against it)

The map names the phrase at the ending handler uBt (:71648 in war3map-recovered.j):

    if CO[ZBt] and qp[ZBt]==0 and GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING
        |cffff0000유닛 카운트 0|r 을 달성하셨습니다!

and `qp` is not a counter the map maintains on the fly - it is a one-time copy of the line count
`iv`, written by o0o only when round 65 is entered:

    :62327  if ffo==65 then
    :62332      set qp[t0o]=iv[t0o]

So the map's "유닛 카운트 0" IS the line unit count (env.line == iv), measured at round 65. Below
round 65 `qp` keeps its reset default 0, so `qp==0` is vacuously true for every winner - and easy
ends entering round 41 (:5004 "41라운드 진입시 클리어합니다.") while normal clears on round 50
(:5017 "50라운드 센고쿠 처치시 클리어합니다."). Using `qp==0` there would turn the promotion metric
into the plain win rate. This module therefore uses the count `qp` snapshots: a WIN with
len(env.line) == 0 at the end of the run (env.result().ucz_strict; ordr/rules.unit_count_zero_map
stays available as the literal qp reading, ucz_map, for callers that need it).

REWARD: win/loss only. Nothing here reads the env reward, shapes it, or scores rounds, gold or
unit count; evaluate_stage returns counts, never a return.

HOLDOUT: HOLDOUT_SEEDS = range(500, 540) - the project's validation split (ordr.eval_seeds
SPLIT_META['validation'] lo=500 hi=1000), never the contaminated 0-299 band and never the
held-out final band 10000-10299. Seeds are validated through autonomous_rl.validate_seeds.
"""
from __future__ import annotations

import random

from ordr import autonomous_rl, eval_preflight
from ordr.rules import Difficulty

STAGES = (Difficulty.EASY, Difficulty.NORMAL, Difficulty.HARD, Difficulty.HELL, Difficulty.GOD,
          Difficulty.NIGHTMARE)

# The objective's promotion bar; the same number tests/test_easy_baseline_100.REQUIRED_CLEAR_RATE pins.
THRESHOLD = 0.90

# ordr.eval_seeds.SPLIT_META['validation'] = {lo: 500, hi_exclusive: 1000}; 40 seeds is the
# documented holdout prefix used by this driver.
HOLDOUT_SEEDS = tuple(range(500, 540))

ENTRY = 'curriculum.require_stage_ready'
MODE = 'off'  # isekai scoping: only the dx(이세계) mode reaches the Player(7) board (eval_preflight)


class CurriculumRefused(RuntimeError):
    """A stage was not ready: open family gaps, or a stage above the fully-covered frontier."""


def _difficulty(difficulty) -> Difficulty:
    if isinstance(difficulty, Difficulty):
        return difficulty
    if isinstance(difficulty, str):
        return Difficulty[difficulty.upper()]
    return Difficulty(int(difficulty))


def _seeds(seeds) -> tuple:
    seeds = tuple(int(s) for s in seeds)
    autonomous_rl.validate_seeds((), seeds)  # forbidden ranges + validation split, one implementation
    return seeds


def unit_count_zero(env_or_result) -> bool:
    """True iff the run is a WIN with line unit count 0.

    `qp` in the map is a round-65 snapshot of the line count `iv` (`set qp[t0o]=iv[t0o]`), and the
    ending checks `qp==0`; before round 65 that check is vacuous, so the measured quantity is the
    line count itself, as env.result().ucz_strict reports it. Accepts an EpisodeResult (ucz_strict
    / win / final_count) or a live EpisodeEnv (line / lost / r / end_round).
    """
    if hasattr(env_or_result, 'ucz_strict'):
        return bool(getattr(env_or_result, 'win', False) and env_or_result.ucz_strict)
    final_count = getattr(env_or_result, 'final_count', None)
    if final_count is not None and not hasattr(env_or_result, 'line'):
        return bool(getattr(env_or_result, 'win', False) and int(final_count) == 0)
    line = getattr(env_or_result, 'line', None)
    if line is None:
        raise TypeError('unit_count_zero needs an EpisodeResult or an EpisodeEnv-like object '
                        '(line/lost/r/end_round)')
    win = (not getattr(env_or_result, 'lost', True)) and env_or_result.r >= env_or_result.end_round
    return bool(win and len(line) == 0)


def stage_gaps(difficulty, *, families=None) -> list:
    """[(stable_id, fidelity, remaining_in_scope)] for every family not full at this difficulty.

    Delegates to eval_preflight.family_gaps_for(difficulty, MODE, families): the same scoping the
    gate uses, so 'reachable here' cannot drift between the two. Empty means the stage is fully
    modelled and learning there may start.
    """
    return list(eval_preflight.family_gaps_for(_difficulty(difficulty), MODE, families))


def frontier(gaps_for=None):
    """Highest stage reachable by covering STAGES in order (prefix), None if EASY is not covered.

    A later stage is not evaluable just because its own gaps happen to be empty: the ladder is a
    ladder, so coverage must be contiguous from EASY upward.
    """
    gaps_for = stage_gaps if gaps_for is None else gaps_for
    best = None
    for stage in STAGES:
        if gaps_for(stage):
            break
        best = stage
    return best


def _require_at_or_below_frontier(difficulty, *, gaps_for=None) -> None:
    top = frontier(gaps_for)
    if top is None or int(difficulty) > int(top):
        where = 'none' if top is None else top.name
        raise CurriculumRefused(
            f'{difficulty.name}: refused - above the covered frontier ({where}); '
            f'stages must be covered in ladder order')


def require_stage_ready(difficulty) -> None:
    """Raise unless this stage has zero open gaps. eval_preflight runs FIRST, unchanged."""
    d = _difficulty(difficulty)
    eval_preflight.require_eval_ready(ENTRY, 'train', difficulty=d)
    gaps = stage_gaps(d)
    if gaps:
        names = ', '.join(f'{sid}={fid}' for sid, fid, _remaining in gaps)
        raise CurriculumRefused(f'{d.name}: {len(gaps)} action families not full: {names}')
    _require_at_or_below_frontier(d)
    return None


def can_promote(difficulty, ucz_rate, threshold=THRESHOLD, *, gaps=None) -> bool:
    """True iff `ucz_rate` clears `threshold`, no family gap is open, and a next stage exists.

    `gaps` is the stage's gap list (defaults to stage_gaps). Open gaps block promotion: the
    curriculum may not learn at a stage that is still only partially modelled, and it may not
    step over one either.
    """
    d = _difficulty(difficulty)
    if d is STAGES[-1]:
        return False
    if gaps is None:
        gaps = stage_gaps(d)
    if gaps:
        return False
    return float(ucz_rate) >= float(threshold)


def _run(seed, *, difficulty, policy, rng):
    """Default episode runner: the policy drives the production autonomous env (no fallback)."""
    return autonomous_rl.run_policy_episode(seed, difficulty=difficulty, policy=policy, rng=rng)


def evaluate_stage(difficulty, seeds, *, policy, episodes=None, runner=None,
                   policy_seed=None, max_steps=None) -> dict:
    """Run HOLDOUT episodes at one difficulty with `policy`; counts wins with line count 0.

    seeds are validated first (cheap, no env). Then require_stage_ready gates the stage. Returns
    {'difficulty', 'seeds', 'n', 'clears', 'ucz_rate', 'mean_rounds', 'per_seed'}; no reward term.
    `episodes` caps the run to the first N seeds; `runner` is injectable for tests only.
    """
    d = _difficulty(difficulty)
    seeds = _seeds(seeds)
    if episodes is not None:
        if int(episodes) < 1:
            raise ValueError(f'episodes must be >= 1, got {episodes}')
        seeds = seeds[:int(episodes)]
    if not seeds:
        raise ValueError('evaluate_stage needs at least one holdout seed')
    if policy is None:
        raise ValueError('evaluation needs a policy; there is no hand-written fallback')
    require_stage_ready(d)  # the gate, before any episode runs
    if runner is None:
        runner = _run
    rng = random.Random(autonomous_rl.EVAL_POLICY_SEED if policy_seed is None else policy_seed)
    kwargs = {} if max_steps is None else {'max_steps': int(max_steps)}
    rows = []
    for seed in seeds:
        result = runner(seed, difficulty=d, policy=policy, rng=rng, **kwargs)
        rows.append({'seed': seed,
                     'win': bool(getattr(result, 'win', False)),
                     'unit_count_zero': bool(unit_count_zero(result)),
                     'rounds': int(getattr(result, 'rounds', 0))})
    n = len(rows)
    clears = sum(row['unit_count_zero'] for row in rows)
    return {'difficulty': d.name,
            'seeds': list(seeds),
            'n': n,
            'clears': clears,
            'ucz_rate': clears / n,
            'mean_rounds': sum(row['rounds'] for row in rows) / n,
            'per_seed': rows}


def run_curriculum(policy, *, holdout_seeds, max_stages=None, runner=None) -> dict:
    """Walk the ladder from EASY. Gate, evaluate, promote only if can_promote; stop otherwise.

    Never trains across a gap: an ungated or above-frontier stage is recorded with its refusal
    reason and the walk ends (no episode runs there). Returns
    {'stages': [record...], 'promoted': [names], 'stopped_at': name|None, 'holdout_seeds': [...]}
    where each record is {'difficulty', 'ready', 'evaluation', 'promoted', 'refusal'}.
    """
    seeds = _seeds(holdout_seeds)
    if not seeds:
        raise ValueError('run_curriculum needs at least one holdout seed')
    if max_stages is not None:
        if int(max_stages) < 1:
            raise ValueError(f'max_stages must be >= 1, got {max_stages}')
        stages = STAGES[:int(max_stages)]
    else:
        stages = STAGES
    records, promoted, stopped = [], [], None
    for index, d in enumerate(stages):
        record = {'difficulty': d.name, 'ready': False, 'evaluation': None, 'promoted': False,
                  'refusal': None}
        try:
            require_stage_ready(d)
            record['ready'] = True
            record['evaluation'] = evaluate_stage(d, seeds, policy=policy, runner=runner)
        except (CurriculumRefused, eval_preflight.PreflightRefused) as exc:
            record['refusal'] = f'{type(exc).__name__}: {exc}'
            records.append(record)
            stopped = d.name
            break
        advance = can_promote(d, record['evaluation']['ucz_rate'], gaps=stage_gaps(d)) and \
            index + 1 < len(stages)
        record['promoted'] = advance
        records.append(record)
        if not advance:
            stopped = d.name
            break
        promoted.append(d.name)
    else:
        stopped = records[-1]['difficulty'] if records else None
    return {'stages': records, 'promoted': promoted, 'stopped_at': stopped,
            'holdout_seeds': list(seeds)}
