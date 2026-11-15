"""Preflight for every training / evaluation entry (step 29 env check, step 30 entry gate).

Entry roles (step 30):
  GATED (model fit / weights write / evaluation episodes):  aux_train.run_aux_experiment (+__main__),
  learn_smoke.run_learn_smoke (+__main__), policy_driver.train_policy, scripts/eval_easy.main,
  scripts/eval_normal.main.
  REMOVED: bc.run_experiment and capability_diagnosis.run_diagnosis, because both ran a hand-written teacher
  (as a labeler and as a comparison arm). Teacher use is banned from production, so those entries no longer exist.
  NOT gated, by role: unit/regression tests and their helpers, env_smoke (random-legal regression smoke, no model),
  action_audit (inspection only, runs on the test fixture, never a training env), gate_evidence (reads existing logs),
  internal library functions (bc.train_bc, collect_*, evaluate_* used by unit tests).

require_eval_ready(entry, purpose, difficulty=None, mode='off') is the FIRST statement of each gated entry, before any
output dir, env creation, reset, episode, fit or write. It passes only if BOTH (a) a real production autonomous reset
(fresh env, no fixture) succeeds with roll_source='guarded-map-lcg' for TRAIN 1000-1004 at that difficulty, and (b) no
FIDELITY_BLOCKERS entry is in scope for that difficulty/mode (blockers_for). An undeclared difficulty is checked
against every blocker. There is no flag, env var or argument to skip it.
Step35: (c) every action family in scope for that difficulty/mode must be 'full' (family_gaps_for).
Step34: the PlaceRandomUnit item moved to RESOLVED_BLOCKERS on engine-external evidence; the Q005/Player(7) item is
out of scope for EASY/NORMAL only. scripts/eval_easy and scripts/eval_normal run the legacy hand-written episode
runner (run_easy_episode), so they deliberately do not declare a difficulty and stay refused.
"""


class PreflightRefused(RuntimeError):
    pass


PROBE_SEEDS = (1000, 1001, 1002, 1003, 1004)

# Fidelity gaps that make the overall goal's evaluation conditions unmet. Removing an item needs source evidence and
# a test; this list is data, not a switch. Both entries can change an episode outcome: the drawn rawcode is appended
# to the line army, and a spent wildcard clones a real unit into the army.
# rng audit basis: SetRandomSeed appears 0 times and no PlaceRandomUnit call site passes entropy (all 13 end
# ',bj_UNIT_FACING)'); all 382 UnitPoolAddUnitType adds carry weight 1.0 and no pool adds a rawcode twice, so the
# distribution itself is exact, not in doubt. The 382 adds span 14 pools but only 13 are ever drawn (SU, 14 adds, is
# never passed to PlaceRandomUnit): 368 member entries over the drawn pools. The order still decides the outcome -
# JU's first six run 908.9 to 316.0 DPS (~2.9x) - and the engine stream that picks it is unobservable and unseeded,
# shared with GetRandomInt/GetRandomReal/GroupPickRandomUnit, which the map's own OI seeding also consumes. So this
# item is irreducible (the sampling order), not an open question about the pool data.
# quest: rewritten 2026-11-09 after reading FXo (:69773-:69780) and RcF (:26723-:26755) end to end. The old wording
# said Q005 "duplicates a special unit per charge at the player start location (:26724)" and conflated two functions:
# Q005 pays a CHARGE (`call FXo(QXo)` -> A09C level +1 on wW[p], text "[와일드카드] 1개 획득" :69789) and RcF (the
# wildcard's own use handler) creates the clone at GetStartLocation. Both are modelled: env.py:1066 pays the charge,
# env.py:932 spends it, episode.py:36 WILDCARD_SPECIAL_UNITS = ('h01C','h015') matches the two special rawcodes
# $68303143/$68303135. What remains is only the Player(7) target source: RcF's ownership guard is
# `!=Player(7) and !=ccF`, so Player(7) targets are LEGAL. The board is created by USF :29747 (2.0 s
# timer :85369-:85371) in every mode; 32 of its raws are legal (A0BA or h01C/h015), modelled as
# wildcard_board:<raw>.
# Removed on audit evidence, one reason each:
#   evolution: gain_evolution_exp has no production caller, so exp stays 0 and evolution_active stays False.
#   labels: ForGroup/Leaderboard/mkF are metadata strings only. step37: the story now runs in the production reset, so the
#     story-reward side effects those labels name (ForGroup AddHeroXP, mkF A13A, R01x markers) are listed as residuals of
#     the story_portal action family (partial), which the family gate refuses; nothing is unblocked by this note.
#   compat: require_source_verified refuses profile != 'autonomous', so every compat branch is unreachable.
FIDELITY_BLOCKERS = (
    'quest: Q005 pays one A09C wildcard charge (FXo :69773-:69780, +1 ability level on wW[p]; text :69789) and RcF :26723-:26755 spends a wildcard charge to clone the target at the player start; both are modelled. The Player(7) target set is the Hv board from USF :29747-:30089 (every mode, 32 legal raws) and is modelled by wildcard_board:<raw>; the earlier "ISF :15993, dx only" wording was wrong',
)

# Step34 (user decision t30, 2026-11-10 04:00 KST): the PlaceRandomUnit blocker is RESOLVED on engine-external evidence.
# The map half is unchanged and still pinned by tests (0 SetRandomSeed, 382 adds all weight 1., 13 drawn pools, 368
# members, no duplicates). The engine half comes from outside the map and is labelled as such; see
# ENGINE_EXTERNAL_EVIDENCE and docs/engine-external-evidence.md. What it establishes: PlaceRandomUnit is a weighted pick
# over the pool's entries with weight proportional to chance, and the pool is not consumed by a draw (a map must call
# UnitPoolRemoveUnitType itself to avoid repeats); the engine PRNG is one global shared stream that only SetRandomSeed
# seeds. The map never calls SetRandomSeed, so no real game's draw sequence is reproducible either; the faithful target
# is the distribution, which the env reproduces as an independent per-call uniform (all weights 1.) draw from its
# seeded RNG over the full pool list. The exact engine stream (state table, initial seed) stays unknown by design.
RESOLVED_BLOCKERS = (
    {'id': 'rng',
     'was': 'rng: PlaceRandomUnit sampling order - distribution is source-exact (382 UnitPoolAddUnitType adds, all weight 1.0; 368 members across the 13 drawn pools, none duplicated in a pool) but the engine stream that picks the order is unobservable: the map never seeds it (0 SetRandomSeed) and no call site passes entropy',
     'resolution': 'distribution-level model accepted: independent per-call weighted (here uniform, all weights 1.) '
                   'draw with replacement from the env seeded RNG; engine stream order not reproducible (map never '
                   'calls SetRandomSeed), so no real game is reproducible either',
     'decided_by': 'user t30 2026-11-10 04:00 KST: engine-external WC3 sources allowed as evidence',
     'evidence': ('engine-external:jassdoc-random', 'engine-external:wc3c-unitpools', 'engine-external:hive-random')},
)

# Sources from OUTSIDE the map. Each item is quoted verbatim from the page as fetched on 2026-11-10 (KST).
ENGINE_EXTERNAL_EVIDENCE = {
    'engine-external:jassdoc-order-ids': {
        'url': 'https://github.com/lep/jassdoc/blob/master/common.j',
        'states': (
            'jassdoc EVENT_UNIT_ISSUED_ORDER: stop=851972, holdposition=851993',
            'jassdoc EVENT_UNIT_ISSUED_POINT_ORDER: move=851986, smart=851971, patrol=851990',
            'jassdoc EVENT_UNIT_ISSUED_TARGET_ORDER: attack=851983',
            'engine version not stated on order-id notes (file comments cite patches through 3.0.0.24268)',
            'does not claim pathfinding or attack-acquisition semantics',
        ),
    },
    'engine-external:jassdoc-random': {
        'url': 'https://github.com/lep/jassdoc/blob/master/common.j (commit 509c14dd0f23e6847516b8a813478974268e9f44)',
        'states': [
            'GetRandomInt: "@note **Desyncs!** The random number generator is a global, shared resource."',
            'SetRandomSeed: "Sets the internal [PRNG\'s](https://en.wikipedia.org/wiki/Pseudorandom_number_generator) seed."',
            'UnitPoolAddUnitType / PlaceRandomUnit: signature only ("native PlaceRandomUnit takes unitpool whichPool, '
            'player forWhichPlayer, real x, real y, real facing returns unit"), no documented sampling semantics.',
        ]},
    'engine-external:wc3c-unitpools': {
        'url': 'https://wc3c.hiveworkshop.com/showthread.php?t=97706 (Pyrogasm, "Unitpools Tutorial", 11-06-2007)',
        'states': [
            '"keep in mind that the bigger the number the more often the unit will be picked."',
            '"As far as I know, weight should scale linearly. Thus, 15.00:100.00 is the same as 0.15:1.00."',
            'The example calls UnitPoolRemoveUnitType(RandomPool, GetUnitTypeId(U)) after PlaceRandomUnit to stop the '
            'same hero being picked twice, i.e. a draw does not remove the entry (sampling with replacement).',
        ]},
    'engine-external:hive-random': {
        'url': 'https://www.hiveworkshop.com/threads/random.286109/ (2016 thread; linked from jassdoc GetRandomInt)',
        'states': [
            'Hex-Rays decompile of GetRandomInt: "result = a1 + ((unsigned int)v3 * (unsigned __int64)(unsigned int)'
            'sub_6F011390(dword_6FAB73D8) >> 32);" - one global state advanced per call.',
            'LeP: "Also notice that `SetRandomSeed` does stuff to init seed1 and seed2 which i have no idea about." - '
            'the state table and seeding are not published, so the exact stream cannot be reproduced.',
        ]},
    'engine-external:blizzard-j-modulointeger': {
        'url': 'Blizzard.j (engine library shipped with Warcraft III; not part of the .w3x). war3map-recovered.j has 46 '
               'ModuloInteger call sites and no definition of it.',
        'states': [
            'function ModuloInteger: "local integer modulus = dividend - (dividend / divisor) * divisor" then '
            '"if (modulus < 0) then set modulus = modulus + divisor endif" "return modulus" '
            '(implemented in ordr.combat.modulo_integer).',
        ],
        'decided_by': 'user 2026-11-10 04:17 KST: accepted as engine-external evidence; no behaviour change'},
}

# Mode scope of each remaining blocker (step37 decision, user 2026-11-10 05:23 KST): the Q005/Player(7) path needs the
# Player(7) board, which ISF :15993 fills only when dx is true. dx is set ONLY by the 이세계 mode block (:5173-:5181,
# `set dx=true` :5180), whose toggle rp[2] (:17840-:17848) can be chosen only at Lp>=4 (:17827 `if Lp<4 then ... return`).
# So the blocker is keyed to the MODE, not the difficulty: every isekai-off run (any difficulty) cannot reach the path,
# and every isekai-on run stays blocked until the board is implemented. This narrows the scope to what the source
# allows; it does not weaken it (an undeclared difficulty is still checked against everything).
QUEST_BLOCKER_MODES = ('isekai',)
QUEST_OUT_OF_SCOPE = ('EASY', 'NORMAL', 'HARD', 'HELL', 'GOD', 'NIGHTMARE')  # with mode != 'isekai' (kept name for readers)


def blockers_for(difficulty=None, mode='off'):
    """FIDELITY_BLOCKERS that apply to an entry running at `difficulty` / `mode`.

    difficulty=None means the entry did not declare one, and then every blocker applies (the strict reading)."""
    if difficulty is None:
        return tuple(FIDELITY_BLOCKERS)
    from ordr.rules import Difficulty
    name = Difficulty(int(difficulty)).name
    out = []
    for b in FIDELITY_BLOCKERS:
        if b.startswith('quest:') and mode not in QUEST_BLOCKER_MODES:
            continue  # dx off -> ISF :15993 never fills the Player(7) board (see QUEST_BLOCKER_MODES)
        out.append(b)
    return tuple(out)


# Step35 (user decision 2026-11-10 04:41 KST): training/evaluation starts only after every action family that can
# arise at the declared difficulty/mode is 'full'. ordr.action_audit.families() is the single source of each family's
# fidelity; promotion to 'full' is policed by tests/test_action_family_full_is_earned.py. A family counts as a gap when
# its fidelity is partial / unsupported / unknown. The only scoping is source-cited unreachability: a remaining item
# tagged as dx(이세계)/isekai-only cannot arise with mode='off' (dx is set only by the 이세계 mode, :5180, chosen only at
# Lp>=4, :17827), so with mode='off' those items are dropped; a family whose every remaining item is isekai-only is then
# in-scope full. A partial family with no itemised remainder is always a gap (fail-closed).
FAMILY_GAP_FIDELITY = ('partial', 'unsupported', 'unknown')
ISEKAI_ONLY_MARKERS = ('isekai-only', 'dx(이세계)', '(이세계)', 'dx only', 'unless dx')


def _isekai_only(item):
    return any(m in item for m in ISEKAI_ONLY_MARKERS)


def _split_items(item):
    """Split one audit string on top-level commas/semicolons (not inside parentheses): the audit often packs several
    gaps into one entry, and only the isekai-only parts may be scoped away."""
    parts, depth, cur = [], 0, ''
    for ch in item:
        depth += (ch == '(') - (ch == ')')
        if ch in ',;' and depth == 0:
            parts.append(cur.strip()); cur = ''
        else:
            cur += ch
    parts.append(cur.strip())
    return [x for x in parts if x]


def engine_approx_evidenced(fam):
    """True only when every engine_external entry names a URL, a verbatim quote and the residual it covers."""
    ev = fam.get('engine_external') or ()
    return bool(ev) and all(isinstance(e, dict) and str(e.get('url', '')).startswith('http') and e.get('quote') and e.get('residual')
                            for e in ev)


def family_gaps_for(difficulty=None, mode='off', families=None):
    """[(stable_id, fidelity, remaining_in_scope)] for every action family that is not full at difficulty/mode."""
    if families is None:
        from ordr import action_audit
        families = action_audit.families()
    gaps = []
    for fam in families:
        fid = fam.get('fidelity')
        if fid == 'engine-approx':
            # step36 decision: accepted ONLY with cited engine-external evidence for the residual; otherwise a gap
            if engine_approx_evidenced(fam):
                continue
            gaps.append((fam.get('stable_id'), fid, ('engine-approx without engine_external url/quote/residual',)))
            continue
        if fid not in FAMILY_GAP_FIDELITY:
            continue
        remaining = list(fam.get('remaining_unmodelled') or ())
        if mode != 'isekai' and difficulty is not None and fid == 'partial' and remaining:
            in_scope = [part for item in remaining for part in _split_items(item) if not _isekai_only(part)]
            if not in_scope:
                continue
            remaining = in_scope
        gaps.append((fam.get('stable_id'), fid, tuple(remaining)))
    return gaps


def require_source_verified(env):
    src = getattr(env, 'roll_source', None)
    if getattr(env, 'invalid', None):
        raise PreflightRefused('env invalid: ' + str(env.invalid))
    if getattr(env, 'profile', None) != 'autonomous':
        raise PreflightRefused('profile is not autonomous (compat is not source-verified)')
    if src != 'guarded-map-lcg':
        raise PreflightRefused(f'roll_source={src!r} is not source-verified (test-fixture / compat / unknown refused)')
    return None


def _probe_production_reset(difficulty=None):
    """Fresh production autonomous envs; returns list of failures (empty only if every reset is valid)."""
    from ordr.env import EpisodeEnv
    from ordr.rules import Difficulty
    from ordr import autonomous_rl as ARL
    diff = Difficulty.EASY if difficulty is None else Difficulty(int(difficulty))
    bad = []
    for s in PROBE_SEEDS:
        e = EpisodeEnv()
        try:
            # step37: probe the exact production reset (autonomous_rl.make_env): held wisps, simulated story, spatial track
            e.reset(s, diff, config=ARL.autonomous_config(), control_mode='policy', profile='autonomous',
                    spatial=ARL.autonomous_spatial(), step_mode=ARL.AUTONOMOUS_STEP_MODE)
            require_source_verified(e)
            if not getattr(e, 'story_enabled', False) or getattr(e, 'spatial', None) != ARL.autonomous_spatial():
                raise PreflightRefused('production reset does not simulate the map story (r7F :68388 / o0o :62253)')
        except Exception as ex:  # InvalidSimulation or PreflightRefused: any failure blocks
            bad.append(f'{s}: {type(ex).__name__}: {ex}')
    return bad


def require_eval_ready(entry, purpose, difficulty=None, mode='off'):
    """Refuse unless the production reset probe and every blocker in scope for `difficulty`/`mode` are clear.

    An entry that does not declare its difficulty is checked against every blocker."""
    if purpose not in ('train', 'eval'):
        raise PreflightRefused(f'unknown purpose {purpose!r}')
    reasons = []
    bad = _probe_production_reset(difficulty) if difficulty is not None else _probe_production_reset()
    if bad:
        reasons.append('production autonomous reset blocked: ' + '; '.join(bad))
    scoped = blockers_for(difficulty, mode)
    if scoped:
        reasons.append('fidelity blockers: ' + ' | '.join(scoped))
    fam_gaps = family_gaps_for(difficulty, mode)
    if fam_gaps:
        reasons.append(f'action families not full ({len(fam_gaps)}): ' + ', '.join(f'{sid}={fid}' for sid, fid, _r in fam_gaps))
    if reasons:
        raise PreflightRefused(f'{entry} ({purpose}) refused: ' + ' || '.join(reasons))
    return None
