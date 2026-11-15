# Autonomous-profile oracle fixture

Status: **frozen fixture produced, generator reproducible** (2026-11-10).

`rust/oracle/autonomous_golden.json` captures the Python oracle running the production
autonomous profile (`ordr.autonomous_rl.make_env`) on five pinned EASY seeds, driven by a
hard-coded literal action cycle. It is a **new file**: `golden.json`, `freeze.json`,
`snapshot.json`, `verify.py` and everything under `ordr/` are untouched.

- Generator: `rust/oracle/autonomous_golden.py`
- Output: `rust/oracle/autonomous_golden.json` (229,699 bytes)
- **sha256: `64eb5b2ce3aa855f30f541a48864ec5d4b02675f6bd075f8bac388976b100342`**
- `actions_sha256` (literal cycle): `8e1079246d28c551192963b6876822b635ba96d4f6707ac0c4d95a17c5cbcc8c`

## Regenerate

From the repo root (`C:/Users/123/OmO Projects/ord-lab`):

```
python rust/oracle/autonomous_golden.py            # rewrite autonomous_golden.json
python rust/oracle/autonomous_golden.py --check    # regenerate in memory, compare to disk
```

Two consecutive runs produce byte-identical bytes (sorted keys, `ensure_ascii=False`,
`indent=2`, trailing newline, no timestamps, no wall clock). The generator writes to
`autonomous_golden.json.tmp` and `os.replace`s it onto the final path, so a partial file is
never visible.

The env is **never hand-rolled**: each episode is `make_env(seed, Difficulty.EASY)`, which sets
`profile='autonomous'`, `control_mode='policy'`, `step_mode='event'`, `wisp_track='held'`,
`story_track='cited-route'`, `hidden_track='cited-air'`, `spatial=GROUND_GRID_MODE`. The
generator asserts all six at every seed before stepping.

## Schema contract (`ordr-oracle/autonomous/1`)

```json
{
  "schema": "ordr-oracle/autonomous/1",
  "meta": {
    "generated_by": "rust/oracle/autonomous_golden.py",
    "map_sha256": "<copied from golden.json meta.map_sha256>",
    "script_sha256": "<copied from golden.json meta.script_sha256>",
    "source_sha256": { "<repo-relative python path>": "<sha256>", "...": "..." },
    "config": {
      "profile": "autonomous", "control_mode": "policy",
      "auto_research": false, "auto_shop": false,
      "wisp_track": "held", "spatial": "GROUND_GRID_MODE", "step_mode": "event"
    },
    "env_observed": { "profile": "...", "spatial": "...", "ground_grid_mode": "...",
                      "step_mode": "...", "roll_source": "...",
                      "story_track": "cited-route", "hidden_track": "cited-air" },
    "seeds": [500, 501, 502, 503, 504],
    "difficulty": "EASY",
    "action_cycle": ["advance", "fuse", "advance", "buy_supply",
                     "advance", "buy_h0ax", "advance", "gamble"],
    "action_cycle_proposed": ["..."], "action_cycle_repeats": 12,
    "actions": ["..."], "actions_sha256": "...",
    "max_steps": 60, "mask_at_reset": {"advance": "allowed", "...": "..."},
    "dropped_tokens": [], "stop_rule": "...", "note": "..."
  },
  "episodes": [
    {
      "seed": 500, "difficulty": "EASY", "actions_executed": 0,
      "initial":   { "round": 1, "gold": 0, "wood": 0, "deaths": 20, "line_count": 0,
                     "army": {}, "wisps": {}, "held": {} },
      "steps":     [ { "token": "advance", "accepted": true, "snapshot": { "...": "..." } } ],
      "rounds":    [ { "round": 2, "...": "..." } ],
      "result":    { "win": false, "lost": true, "rounds": 0, "final_units": [],
                     "final_count": 0, "gold": 0, "wood": 0, "deaths_left": 0,
                     "fusions": 0, "procs": 0, "researched": 0, "high_made": 0,
                     "max_count": 0, "ucz_map": false, "ucz_strict": false,
                     "difficulty": "EASY", "boss_timeout": false }
    }
  ]
}
```

Every `snapshot` (in `initial`, `steps[].snapshot` and `rounds[]`) has exactly these keys and
is read from public env state only:

| key | Python accessor |
|---|---|
| `round` | `int(env.r)` |
| `gold` | `int(env.res["gold"])` |
| `wood` | `int(env.res["wood"])` |
| `deaths` | `int(env.deaths)` |
| `line_count` | `len(env.line)` |
| `army` | multiset of `a.raw` over `env.army` (sorted JSON keys) |
| `wisps` | `{counts: env.counts, picks: env.picks[0], select_wisps: env.select_wisps, evolution_wisps: env.evolution_wisps}` |
| `held` | `{e0IX: env.held_wisps, e016: env.held_e016, e017: env.held_e017, e019: env.held_e019, e01A: env.held_e01A}` |

`rounds` gains one entry (a full snapshot) at every step where `env.r` changed. `steps` has one
entry per **executed** `env.step`, accepted or not. A `snapshot` is taken after the step, so a
rejected step repeats the pre-step state — that is the oracle's behaviour, not an omission.

## Action cycle and dropped tokens

Proposed cycle (from the mission brief), repeated 12 times (96 actions, hard cap 60 executed):

```
["advance","fuse","advance","buy_supply","advance","buy_h0ax","advance","gamble"]
```

**`dropped_tokens` is empty.** All five tokens exist in `env.mask()` at reset on all five
seeds, so nothing was dropped and nothing was invented. The reset mask values are:

```
advance=allowed, fuse=unavailable, buy_supply=unavailable,
buy_h0ax=unavailable, gamble=unavailable
```

They are **present but unavailable** (gold 60 < SUPPLY_COST 100 / H0AX_COST 100 / GAMBLE_GOLD 200,
wood 0 < GAMBLE_WOOD 1, and `fuse` requires `control_mode=='legacy'` — see `ordr/env.py:786`).
Presence, not legality, is what the brief asked to check, and the mask stays `unavailable` for
the whole trajectory at these seeds, so every occurrence is rejected. That rejection pattern is
real mask information for the Rust port: an autonomous `fuse` is `unavailable` by construction,
and the three buys stay gated by gold/wood/stock on these seeds.

## accepted=false inventory

253 executed steps total; **124 rejected**.

| seed | executed | rejected | fuse | buy_supply | buy_h0ax | gamble | advance |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 51 | 25 | 7 | 6 | 6 | 6 | 0 |
| 501 | 51 | 25 | 7 | 6 | 6 | 6 | 0 |
| 502 | 49 | 24 | 6 | 6 | 6 | 6 | 0 |
| 503 | 51 | 25 | 7 | 6 | 6 | 6 | 0 |
| 504 | 51 | 25 | 7 | 6 | 6 | 6 | 0 |

No `advance` was ever rejected. The fixture therefore pins the **round/combat/income/spatial**
side of the autonomous profile in accepted form, and the **rejection path** for the other four
tokens. It does not contain a single accepted `fuse`/`buy_supply`/`buy_h0ax`/`gamble` handler
execution; if those handlers need oracle coverage, a different literal cycle (e.g. more
`advance` before the first purchase, or a seed whose gold crosses the cost) is a NEW fixture,
not an edit of this one.

## Per-episode summary (all five lost in round 4 at EASY, which ends entering round 41)

| seed | executed | steps | round entries | win | lost | res.rounds | deaths_left | final_count |
|---:|---:|---:|---:|---|---|---:|---:|---:|
| 500 | 51 | 51 | 3 | false | true | 4 | 0 | 109 |
| 501 | 51 | 51 | 3 | false | true | 4 | 0 | 105 |
| 502 | 49 | 49 | 3 | false | true | 4 | 0 | 113 |
| 503 | 51 | 51 | 3 | false | true | 4 | 0 | 111 |
| 504 | 51 | 51 | 3 | false | true | 4 | 0 | 108 |

`result.rounds` is `EpisodeResult.rounds`, i.e. the round the episode reached (4), not the number
of `rounds[]` entries (3 = transitions into rounds 2, 3, 4).

## Where the schema forced an approximation

1. **`wisps` is not a flat multiset in the oracle.** The oracle has no `env.wisps` object. The
   Zyt pick pool lives in `env.counts` (raw -> count) plus `env.picks[0]` (draw counter), and the
   wisp *currency* counters are `env.select_wisps` and `env.evolution_wisps`. The schema's
   `wisps: {}` is therefore filled with those four fields rather than a fabricated multiset.
   The army-side wisp composition is in `army`.
2. **`held` is five separate pools**, not one dict: `held_wisps` (e0IX), `held_e016`,
   `held_e017`, `held_e019`, `held_e01A`. Keys are the raw-family names; all five always exist
   (they are initialised in `reset` and read without `getattr` fallbacks).
3. **`result.lost` is not on `EpisodeResult`.** It is `bool(env.lost)` at the end of the
   episode; `EpisodeResult` only carries `win`, `rounds`, `deaths_left`, etc.
4. **`line_count` is `len(env.line)`**, matching `golden.py`'s compat snapshot; the oracle also
   exposes it as `observe()['line_count']`, which is the same value.
5. `env.ep` does not exist as an attribute on `EpisodeEnv` (the module is imported as `ep`);
   `len(env.line)` is the real accessor and is what the generator uses.
6. `spatial` is reported as the config string `"GROUND_GRID_MODE"` in `meta.config`, while the
   observed value is the module constant `"ground-grid-experimental"` (recorded in
   `meta.env_observed.spatial`). Both are exact strings from the oracle, not translations.

## Determinism and provenance

`meta.source_sha256` hashes the live files at generation time, including
`rust/oracle/autonomous_golden.py` itself. Because `ordr/` is currently drifting from
`freeze.json`, those hashes differ from `golden.json`'s frozen values — that is expected and is
the intended signal that this fixture was produced from the live oracle. `meta.map_sha256` and
`meta.script_sha256` are copied from `golden.json` (they are the mandated anchors and are
unchanged).

Verification evidence for this fixture lives in the task report; `golden.py --check-layers`
still reports `layer2: OK`, `layer3: OK` (its `layer1` drift is pre-existing, caused by
`ordr/action_audit.py` drifting from `freeze.json`, not by this fixture).
