"""Ground-truth round transitions from the CURRENT (pre-refactor) code. Diagnostic only; TRAIN seeds."""
import hashlib, json, sys, pathlib
sys.path.insert(0, '.')
from ordr.env import EpisodeEnv
from ordr.legacy_drivers import play_current_heuristic
from ordr.fidelity import FidelityConfig, source_identity
from ordr.rules import Difficulty

def h(x): return hashlib.sha256(repr(x).encode()).hexdigest()[:16]

def snap(env):
    return {'r': env.r, 'gold': env.res['gold'], 'wood': env.res['wood'], 'army': h(sorted(a.raw for a in env.army)),
            'n_army': len(env.army), 'line': h([[round(x, 9) if isinstance(x, float) else x for x in u] for u in env.line]),
            'n_line': len(env.line), 'boss_left': h(sorted(env.boss_left.items())), 'deaths': env.deaths, 'lost': env.lost,
            'rng': h(env.rng.getstate()), 'procs': list(env.procs), 'graduated': env.graduated, 'high': env.high,
            'high_won': env.high_won, 'cheap': env.cheap, 'researched': env.researched, 'max_count': env.max_count,
            'boss_timeout': env.boss_timeout, 'select_wisps': env.select_wisps, 'mand': (env.combat_mandatory_gold_delta, env.combat_mandatory_wood_delta),
            'auto': (env.combat_auto_gold_delta, env.combat_auto_wood_delta)}

def run(seed, diff, mode, empty_army=False, rounds=12):
    env = EpisodeEnv(); env.reset(seed, diff, config=FidelityConfig(), control_mode=mode)
    if empty_army: env.army.clear()
    out = []
    for _ in range(rounds):
        if env.terminated: break
        env._advance(); out.append(snap(env))
        if env.lost: break
    return out

cases = {}
for s in range(1000, 1005):
    cases[f'legacy_easy_{s}'] = run(s, Difficulty.EASY, 'legacy')
    cases[f'policy_easy_{s}'] = run(s, Difficulty.EASY, 'policy')
cases['legacy_normal_1000'] = run(1000, Difficulty.NORMAL, 'legacy')
cases['policy_empty_1001'] = run(1001, Difficulty.EASY, 'policy', empty_army=True, rounds=6)
cases['legacy_hard_1002'] = run(1002, Difficulty.HARD, 'legacy')
src = source_identity()
out = {'source_episode_sha256': src['ordr/episode.py'], 'source_env_sha256': src['ordr/env.py'], 'cases': cases}
pathlib.Path(sys.argv[1]).write_text(json.dumps(out, indent=0), encoding='utf8')
print('cases', len(cases), 'rounds', sum(len(v) for v in cases.values()), src['ordr/episode.py'][:12])
