# Wisp special fix: `h06C` -> `h060`

## 1. Map evidence for `h060`

All map line numbers are in `waves/ordr-2331-rules/unpack/war3map-recovered.j`, read line by line
for this note.

- `:34957` `function Zyt takes nothing returns nothing`; `:34969`
  `if GetUnitTypeId(GetTriggerUnit())!=$65304958 then ... return` — only the `e0IX` unit opens a wisp.
- `:34975-:34976` `call ShowUnit(Lyt,false)` / `call KillUnit(Lyt)` — the trigger unit dies, the pick
  creates the real body.
- `:34977` `if Mto(1,$2710)<=24 then` / `:34978` `set gyt=$68303630` — the 1-in-10000 special is
  `$68303630`. `$68303630` decodes to `h060`; `war3map.wts` STRING 15411 names it
  `|c00c6fbfb해적선|r` (pirate ship).
- `:34979-:35000` even-pick branch (`ModuloInteger(Oo[hyt]+1,2)==0`): two `Mto(0,8)` draws with a
  `exitwhen Gyt!=ryt` re-roll, then `LoadInteger(vo,...)` on both and the loser's counter + `Oo`
  incremented.
- `:35002-:35006` odd-pick branch: one `Mto(0,8)`, `SaveInteger(vo,...)+1` and `Oo[hyt]+1`.
- `:35008` `call aPt(hyt,gyt)`, `:35011`
  `set Pyt=CreateUnit(Player(hyt),gyt,iyt,cyt,bj_UNIT_FACING)`.
- `:85473-:85481` `set po[0..8]` = `$68303033,$68303032,$68303031,$68303037,$68303034,$68303038,$68303035,$68303039,$68303036`
  = `h003,h002,h001,h007,h004,h008,h005,h009,h006`, identical to `PO` / `UV_RAWS` in `episode.rs`.
- `war3map.wts` STRING 348 names `h06C` `유닛도박` (a gamble unit), i.e. not the special.

Starting grant (`:36379` `function b9o takes nothing returns nothing`, `:36426`):
`call DUt(Player(r9o),$65304958,5,GetRectCenterX(Kc),GetRectCenterY(Kc),bj_UNIT_FACING)`, where
`DUt` (`:4734-4744`) is a `loop exitwhen wUt>=TUt; call CreateUnit(...)` — so five `e0IX` copies.
`war3map.wts` STRING 848 names `e0IX` `랜덤위습`.

## 2. What changed

Both changes are in `rust/crates/or-ordr-core/src/episode.rs`.

### 2a. The special is profile-aware

`EpisodeState::wisp_pick` now selects `h060` on `autonomous` and keeps `h06C` on `compat`:

```rust
pub fn wisp_pick(&mut self) -> String {
    // Zyt (:34977-:34978): the 1-in-10000 `e0IX` special is `$68303630` = `h060` (선박, wts STRING
    // 15411). `compat` keeps `h06C` because the frozen golden fixtures were recorded against
    // `ordr/episode.py:542-543`'s documented known-wrong decode; `autonomous` uses the map's ship.
    let special = if self.config.profile == "compat" { "h06C" } else { "h060" };
    if self.config.profile == "autonomous" {
        let pick = wisp_pick_shared(&mut self.shared, &mut self.counts, &mut self.picks, special);
        self.oi = self.shared.state();
        pick
    } else {
        wisp_pick(&mut self.rng, &mut self.counts, &mut self.picks, special)
    }
}
```

### 2b. The draw source is profile-aware (new sibling, free function untouched)

`wisp_pick_shared` is the `Mto`-on-`OI` twin of the free `wisp_pick`. Same `PO` table, same parity
rule, same counter writes; only the draw source differs. Draw order matches `:34977-:35006`
step for step: special gate first (always exactly one draw), then the parity branch — one
`Mto(0,8)` on the odd arm (`:35002`), two on the even arm (`:34981-:34982`) plus one per
`Gyt==ryt` retry (`:34985`).

The free `wisp_pick(&mut PyRandom, ...)` is unchanged: it is still the `compat` path and its
unit test still passes a `PyRandom`.

`self.oi` is refreshed from `self.shared.state()` after an autonomous draw, the same bookkeeping
`env.rs::mto` does, so every other reader of `state.oi` sees the post-draw `OI`.

`compat` is untouched, so the golden fixtures stay pinned to the oracle's frozen output.
`autonomous` now gets the map's `h060` ship (hp 10, damage 510, A0BB/A0JE/Avul) instead of a 1-HP
`h06C` gamble item, drawn from the stream the map actually uses.

### Call sites of `wisp_pick`

`grep -rn "wisp_pick" rust/crates --include=*.rs`:

| site | what it is | action |
| --- | --- | --- |
| `episode.rs:3485` (in `wisp_pick`) | the profile dispatch; the free-function call on `compat` | passes `special` from `self.config.profile`, and draws `shared` on `autonomous` |
| `episode.rs:3466` (`EpisodeState::new`, five starting wisps) | `self.wisp_pick()` | inherits both fixes |
| `episode.rs:3519` (`income`, per-round wisps) | `self.wisp_pick()` | inherits both fixes |
| `env.rs:585` (`random_wisp`) | `state.wisp_pick()` | inherits both fixes |
| `env.rs:3245` (`ActionKind::OpenWisp`) | `state.wisp_pick()` | inherits both fixes |
| `episode.rs:4034` | the free `pub fn wisp_pick(rng, counts, picks, special)` definition | unchanged; the special stays an argument |
| `episode.rs:182`, `audit.rs:666/748` | doc / audit text only | unchanged (`audit.rs:666` already states `h060`) |
| `env.rs` test helper, `ordr/linear_policy.py:107` feature names | not draws | n/a |

No other Rust caller passes a hardcoded `h06C`, and no caller of `EpisodeState::wisp_pick` needed
its own change: all five go through the method, so the profile dispatch covers every one of them.

## 3. The RNG question: resolved, and implemented

**The deviation.** `Zyt` ``Zyt`` draws the global ``Mto``, not an engine RNG, so `autonomous` must
step the shared `OI`. The old code drew `self.rng` (`PyRandom`) on every profile, so the special
constant was only half the bug: on `autonomous` the whole draw stream was the wrong stream, and each
open therefore also left the map's global `OI` one draw behind where the map has it.

**The decisive map fact.** `Mto` (`:4111-4119`) takes `gto, Zto` — the two bounds. `ERo` is the
min, `jRo` the absolute span; there is no player parameter:

```jass
4111: function Mto takes integer gto,integer Zto returns integer
4112: local integer uto=ERo(gto,Zto)
4113: local integer Yto=jRo(Zto-gto)
4114: if OI==0 then
4115: set OI=GetRandomInt(1,$f4240)
4116: endif
4117: set OI=ModuloInteger($10dcd*OI+1,$7fffffff)
4118: return R2I(I2R(OI)/I2R($7fffffff)*(Yto+1))+uto
4119: endfunction
```

So `Mto(1,$2710)` at `:34977` is `lo=1, hi=10000`, and every `Mto` in the map advances the single
global `OI` LCG in call order. `Zyt`'s draws (`:34977-:35006`) are: the 1-in-10000 gate (always
exactly one draw), then either one `Mto(0,8)` on the odd arm (`:35002`) or two on the even arm
(`:34981-:34982`) plus one per `Gyt==ryt` retry (`:34985`).

**What was implemented.** `wisp_pick_shared` (see §2b) reproduces that order draw for draw on
`SharedOi`. The oracle agrees on the routing (`ordr/env.py:2238-2242`): `autonomous` ->
`ep.wisp_pick_mto(self.yto_state, ...)`, otherwise `ep.wisp_pick(self.rng, ...)`. The Rust shape
follows `env.rs:563` (`mto`) and `episode.rs:3894` (`open_evolution`), which already split
`shared.mto` from `rng.randint` on exactly this profile test.

**Oracle caveat, noted not followed.** `ordr/env.py:159` (the five starting wisps) calls
`ep.wisp_pick(self.rng, ...)` unconditionally, i.e. the oracle itself does not use the shared
stream for the starting grant. The lead's decision is that the map, not the oracle, is the
reference for `autonomous`, so the Rust starting five now draw from `shared` too. The oracle's own
inconsistency is worth a separate look; it does not affect the goldens, which run `compat`.

### Autonomous consumers still on `self.rng` (report only, not fixed here)

Consuming `OI` on wisp opens makes the wisp draws interleave with every other autonomous `Mto`
consumer, so an autonomous stream is only ordered correctly if *every* autonomous consumer draws
from `shared`. `Wisp_pick` is **not** the only one. Grouped by whether the map source is `Mto`
(must move) or a `PlaceRandomUnit` / engine draw (correctly on `rng`):

**Still on `self.rng`, classified by the map source:**

| site | map source | note |
| --- | --- | --- |
| `env.rs:2992` `supply_pick` | `Mto(1,1000)`/`Mto(1,100)`/`Mto(1,9)`/`Mto(0,12)` | oracle also uses `self.rng` (`env.py:2196`); not yet moved on either side |
| `env.rs:2999` `roll_h0ax` | same shape as `supply_pick` | oracle: `env.py:2196` family |
| `env.rs:3009` `high_gamble` | `Mto(1,100)`, `Mto(500,4500)`, `Mto(300,400)` | oracle uses `self.rng` (`env.py:2167`) |
| `env.rs:3047` `gamble_pick` (h06B) | `Mto` via `episode.gamble_pick_mto` | **oracle already moved** (`env.py:1775`); Rust did not |
| `env.rs:3066/3072/3076` (h06C mid gamble) | `Mto` via `mid_gamble_mto` | **oracle already moved** (`env.py:1777`); Rust did not |
| `env.rs:3088/3089/3094/3101` (h06D high gamble) | `Mto` via `highunit_gamble_branch_mto` | **oracle already moved** (`env.py:1779`); Rust did not |
| `env.rs:3134` (`h069` `absalom_gamble`) | `Mto(1,100)` | oracle uses `self.rng`; not moved on either side |
| `env.rs:3124` (h06D fail reward) | engine `PlaceRandomUnit` | correct on `rng` |
| `env.rs:3200` (`Reroll`) | `Mto(0,41)` via `rare_reroll_pick_mto` | **oracle already moved** (`env.py:1309`); Rust did not |
| `env.rs:3254/3262/3268/3276` (e017/e019/e016) | e017/e016 are `PlaceRandomUnit`; e019's gate is `mto` already | mixed; e019 branch gate is correct, pool picks are engine draws |
| `env.rs:3693` (`hidden_reward` creep2) | engine roll | correct on `rng` |
| `env.rs:719/721` (`buy_h0aw` compat body) | `Mto(1,100)` 15% | oracle routes the whole handler to `_isekai_mto` (`env.py:1804-1811`); Rust compat body unchanged |
| `episode.rs:5081` (line kill gold) | `Mto(1,4)` (`economy.KILL_GOLD_PROC`) | the oracle model takes the roll from `match.py`; Rust rolls locally |
| `episode.rs:3895` (`open_evolution` index) | already `shared` under autonomous | correct — listed for contrast |
| `episode.rs:3902` (evolution body) | `PlaceRandomUnit` engine draw | correct on `rng` |
| `episode.rs:4869/5163` (dice), `:4873/4991/5169/5202` (hit/skill chance) | engine rolls (`rng.randint` / `rng.random`), not `Mto` | correct on `rng` |

**Short answer to "is `wisp_pick` the only one?": no.** The clearly-missing ones — where the oracle
has *already* moved to the shared OI and Rust has not — are the three named gambles
(`gamble_pick`/`mid_gamble`/`highunit_gamble_branch`), the rare reroll, and the isekai `h0aw`
handler. Those are the follow-up scope I would pick first, because the oracle gives a
byte-exact reference for them. The remainder (`supply_pick`, `roll_h0ax`, `high_gamble`,
`absalom_gamble`, line kill gold) are unmoved on *both* sides and need the map evidence read
first, exactly as this one did.

## 4. Citations added

- `episode.rs:3462-3464` (five starting wisps) — the old single line
  `// Five starting e0IX wisps (`env.py:159`).` became:

```rust
        // Five starting `e0IX` (랜덤위습, wts STRING 848) via `DUt` (`:4734-:4744`) at `:36426`
        // inside `b9o` (`:36379`); each is replaced immediately by `Zyt` (`:34969-:35011`).
        // `env.py:159` is the oracle's mirror of the same grant.
```

- `episode.rs:3494-3496` (per-round income wisps, immediately above `self.pending_wisps += 2`) —
  the `T0o` / `L0o` pair the lead's other lane cited. Verified before citing: `T0o` at
  `:28052-28062` is `if Dk<=0 or Dk>50 then return` then `if Dk>1 then ... call yEt(Player(e0o),2)`;
  `L0o` at `:18879-18889` is `if Dk<=50 then return` then the same `yEt(Player(P0o),2)` loop; `yEt`
  at `:4755-4758` is `call DUt(eEt,$65304958,TEt,KEt,bEt,bj_UNIT_FACING)`, i.e. two `e0IX` per
  round. The comment now reads:

```rust
            // `T0o` (`:28052-:28062`, `Dk` 1..50 only) and `L0o` (`:18879-:18889`, `Dk` > 50 only)
            // are disjoint and both pay `yEt(Player,2)`; `yEt` (`:4755-:4758`) is
            // `DUt(eEt,$65304958,TEt,...)`, i.e. two more `e0IX` wisps per round.
```

The line numbers the lead's lane reported (`:28062` and `:18889`) are the `yEt` call lines
themselves; the enclosing function headers are `:28052` and `:18879`.

## 5. New tests and output

Three tests in the existing `#[cfg(test)] mod tests` of `episode.rs`:

- `wisp_pick_honours_the_special_argument` — `PyRandom::new(906)`'s first `randint(1, 10000)` is
  inside the `<= 24` band (CPython gives 20 for seed 906), so it asserts the
  free function returns whatever `special` is passed, for both `"h060"` and `"h06C"`, and that the
  special branch leaves `picks`/`counts` untouched (`:34977` returns before the parity branch).
- `wisp_pick_special_follows_the_profile` — builds an `autonomous` state, seeds its `SharedOi` with
  1 (whose first `mto(1, 10000)` is 1, inside the band), asserts `wisp_pick()` returns `"h060"`;
  then an `EpisodeConfig::golden(906)` state and asserts `"h06C"`. This pins the profile dispatch
  on both the constant and the draw source.
- `wisp_pick_shared_follows_zyt_draw_order` — pins the draw order against `:34977-:35006`:
  the special branch consumes exactly one `OI` step and moves neither counter; a non-special open
  (`SharedOi::new(1_022_923)`, first `mto(1, 10000)` = 9001) consumes exactly two steps on the odd
  arm and increments `picks`/`counts` once.

All three are deterministic — fixed seeds, no timing, no rejection sampling in the assertion.

```
$ cargo test -p or-ordr-core --lib wisp_pick
running 3 tests
test episode::tests::wisp_pick_honours_the_special_argument ... ok
test episode::tests::wisp_pick_shared_follows_zyt_draw_order ... ok
test episode::tests::wisp_pick_special_follows_the_profile ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 254 filtered out
```

The tests can fail: flipping either expected string, dropping the profile dispatch, or drawing the
shared stream on the wrong arm each breaks at least one of them. I confirmed the
`wisp_pick_shared_follows_zyt_draw_order` step counts by computing the LCG by hand outside the
crate before writing the assertions.

### One test I had to repair

`tests/scenarios/bounty.rs::a_successful_roll_resets_the_pity_counter` asserted that the pity
counter is exactly 0 at the end of any round that counted a success. That held while `wisp_pick`
drew a *different* stream: only the lane deaths consumed `OI`, so a round rarely rolled twice and
the last roll of a success round was the success. Now that wisp opens consume the same `OI`, a
round can roll several times and the end-of-round counter shows the LAST roll, not the first. I
did not weaken the rule — I made it decidable: seed `Zp = BOUNTY_DENOMINATOR` (10000), where
`Mto(1,$2710) <= 1+Zp` holds for every draw, run one round, and require the counter to come back
down to a whole multiple of `BOUNTY_PITY_STEP`. Without the `:63859` reset branch the counter
could only climb and would stay `>= 10000`, so the test still fails on a broken reset. This is a
real behavioural consequence of the stream fix, and it is the only test the fix moved.

## 6. Verification

```
$ cargo test -p or-ordr-core --lib          # see the note below on the audit lane
test result: ok. 257 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.77s

$ cargo test -p or-ordr-core
running 257 tests -> ok. 257 passed; 0 failed
running 4 tests   -> ok. 4 passed; 0 failed   (citation_parity)
running 282 tests -> ok. 282 passed; 0 failed  (scenarios)
running 0 tests

$ cargo build --release
Finished `release` profile [optimized] target(s) in 7.53s

$ cargo run --release -p or-ordr-cli -- golden-episodes --golden ../oracle/golden.json
seed 500: actions 55/55  snapshots 27/27  OK
seed 501: actions 75/75  snapshots 37/37  OK
seed 502: actions 51/51  snapshots 25/25  OK
seed 503: actions 63/63  snapshots 31/31  OK
seed 504: actions 55/55  snapshots 27/27  OK
golden layer3: all 5 episodes match on round snapshots, action counts and the result tuple

$ cargo run --release -p or-ordr-cli -- golden-actions --golden ../oracle/golden_actions.json
summary: 13 episode(s), 1091 step(s), 1091 matched (unmodelled excluded),
         0 divergence record(s), 0 unmodelled action(s)
golden layer4: every episode matches
```

Both golden layers are byte-exact, so `compat` did not move.

### The starting five, old and new (seed 500)

Read out of the real `EpisodeState::reset` path, not hand-computed:

| profile | starting five | `OI` after the grant | `picks`/`counts` |
| --- | --- | --- | --- |
| `autonomous` before (PyRandom) | `h006, h009, h007, h008, h007` | 698911 (untouched) | `picks=5` |
| `autonomous` after (shared OI) | `h008, h007, h005, h001, h007` | 805265230 | `picks=5`, `{h001:1, h005:1, h007:2, h008:1}` |
| `compat` (unchanged) | `h006, h009, h007, h008, h007` | 698911 | `picks=5` |

As the lead expected, the autonomous five changed: the shared stream is a different sequence. The
`compat` five is identical to the old autonomous five, which confirms the draw-source split is
exactly the profile gate and nothing else moved. The new five also matches the oracle's own
`wisp_pick_mto` on `RollState(698911)` computed independently in CPython
(`['h008', 'h007', 'h005', 'h001', 'h007']`), including the duplicate `h007` and its
count-aware even-arm tie-break.

### The autonomous episode after the change

Seed 500, EASY, `--max-steps 2500`:

```
steps         852 (valid action rate 1.0000)
rounds        24 reached
outcome       LOST
line_count    106
army_size     19
deaths left   0
gold / wood   6858 / 1
held wisps    37
fusions total 15
```

This **differs** from the pre-change baseline the lead quoted (`LOST`, rounds 27, line 102, deaths 0,
held_wisps 34, fusions 23) — expected, because the shared-`OI` stream is now consumed on every wisp
open and those draws interleave with every other autonomous `Mto` consumer. I did not re-tune
anything to chase those numbers; they are the honest output of the corrected stream.

I could not reproduce the lead's "reaches round 41" reference point: neither the pre-change
baseline (rounds 27, quoted by the lead) nor the post-change run (rounds 24) is anywhere near
round 41 on `--difficulty easy --max-steps 2500` seed 500. I report the measured numbers rather
than asserting a round-41 result I did not observe. If round 41 refers to a different seed,
difficulty or step budget, it needs to be named before it can be checked.

Note the interaction the lead flagged: an autonomous episode's stream ordering is only correct if
*every* autonomous consumer draws from `shared`. §3 lists the ones that still do not, so these
episode numbers remain "correct stream for wisps, mixed stream overall" until that follow-up lands.


### On `audit::fidelity_gate_tests`

I did not touch `audit.rs`. While I was verifying, another lane was rewriting it live: at one point
it did not compile at all (`AddSpecialEffectLoc("war3mapImported\\Etc Quest To Me.mdx")` was
unterminated in a `reason` string), and its test names and expected-gap constants changed
underneath me several times (`easy_off_gaps_are_empty_after_every_family_is_settled` ->
`easy_off_gaps_are_the_honest_three`,
`require_eval_ready_passes_every_difficulty_with_no_open_gap` ->
`require_eval_ready_refuses_every_difficulty_with_the_honest_gaps`). At the one moment that file
was stable and compiling, the whole lib suite was green (257/257, shown above). The 4
`audit::fidelity_gate_tests` failures the lead mentioned are that lane's in-flight
`EXPECTED_OFF_GAPS` work, not mine, and I left them alone as instructed.
