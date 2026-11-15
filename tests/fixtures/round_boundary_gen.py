"""Boundary regression ground truth. Run with --orig to load the PRE-refactor episode.py (scratch copy 16644053aae4)."""
import hashlib, importlib.util, json, sys, pathlib
sys.path.insert(0, '.')
import ordr
if '--orig' in sys.argv:
    import importlib.machinery; spec = importlib.util.spec_from_loader('ordr.episode', importlib.machinery.SourceFileLoader('ordr.episode', 'scratch/round_split/episode.py.orig'))
    mod = importlib.util.module_from_spec(spec); sys.modules['ordr.episode'] = mod; spec.loader.exec_module(mod); ordr.episode = mod
from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty
import hashlib
def h(x): return hashlib.sha256(repr(x).encode()).hexdigest()[:16]

def snap(env):
    return {'r': env.r, 'gold': env.res['gold'], 'wood': env.res['wood'], 'army': h(sorted(a.raw for a in env.army)),
            'n_army': len(env.army), 'line': h([[round(x, 9) if isinstance(x, float) else x for x in u] for u in env.line]),
            'n_line': len(env.line), 'boss_left': h(sorted(env.boss_left.items())), 'deaths': env.deaths, 'lost': env.lost,
            'rng': h(env.rng.getstate()), 'procs': list(env.procs), 'graduated': env.graduated, 'high': env.high,
            'high_won': env.high_won, 'cheap': env.cheap, 'researched': env.researched, 'max_count': env.max_count,
            'boss_timeout': env.boss_timeout, 'select_wisps': env.select_wisps, 'mand': (env.combat_mandatory_gold_delta, env.combat_mandatory_wood_delta),
            'auto': (env.combat_auto_gold_delta, env.combat_auto_wood_delta)}


def mk(seed, diff, mode, config=None, **kw):
    env = EpisodeEnv(); env.reset(seed, diff, config=FidelityConfig() if config is None else config, control_mode=mode, **kw); return env

def rounds(env, n):
    out = []
    for _ in range(n):
        if env.terminated: break
        env._advance(); out.append(snap(env))
        if env.lost: break
    return out

def boundary(seed, extra):
    env = mk(seed, Difficulty.EASY, 'policy'); env.army.clear()
    n_spawn = len(ep.round_units(env.r, env.difficulty)); lim = ep.unit_count_limit(env.difficulty, env.r)
    for _ in range(lim - n_spawn + extra): env.line.append([1e12, 0.0, 0.0, 0.0, None])
    return rounds(env, 1)

def set_round(seed, diff, r, config=None, **attrs):
    env = mk(seed, diff, 'policy', config=config); env.r = r
    for k, v in attrs.items(): setattr(env, k, v)
    return rounds(env, 1)

cases = {
  'policy_autoshop_on_1000': rounds(mk(1000, Difficulty.EASY, 'policy', auto_shop=True), 12),
  'policy_autoresearch_on_1001': rounds(mk(1001, Difficulty.EASY, 'policy', auto_research=True), 12),
  'legacy_autoshop_off_1002': rounds(mk(1002, Difficulty.EASY, 'legacy', auto_shop=False), 12),
  'spawn_boundary_at_limit_1003': boundary(1003, 0),
  'spawn_boundary_below_limit_1003': boundary(1003, -1),
  'r35_deadline_hard_1004': set_round(1004, Difficulty.HARD, 35, config=FidelityConfig(story_track='cited-route'), story_k=0),
  'r50_reset_hard_1004': set_round(1004, Difficulty.HARD, 50, deaths=7),
}
src = hashlib.sha256(pathlib.Path(ep.__file__).read_bytes()).hexdigest()
pathlib.Path(sys.argv[1]).write_text(json.dumps({'episode_module_sha256': src, 'cases': cases}, indent=0), encoding='utf8')
print(src[:12], {k: len(v) for k, v in cases.items()}, [ (k, v[-1]['deaths'], v[-1]['lost']) for k, v in cases.items() if 'boundary' in k or 'r3' in k or 'r5' in k])

