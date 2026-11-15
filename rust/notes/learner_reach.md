# learner_reach: does the winning priority order survive the learner's action filter?

Question: `wisp_probe` clears 10/10 by reading the **raw** mask (`env.mask().actions`). The learner
never sees that list - `Sim::legal_actions` runs `prioritize`, which drops every token
`action_supported` (`linear.rs:798`) does not know. `kc_cast:*` and `alchemy:*` have no branch
there. Does the same priority order still clear when it may only choose from the filtered list?

## Command

```
cd rust
cargo run --release -p or-ordr-learn --example learner_reach_probe
```

Example: `crates/or-ordr-learn/examples/learner_reach_probe.rs` (new file; no library source,
no `wisp_probe.rs` / `priority_encode.rs` edit, no rule or constant change).

Protocol per step, no state mutation between the two reads: `Sim::observe` for the stall
fingerprint, then `env.mask().actions` (raw), then `Sim::legal_actions(&mut env)` (filtered +
`prioritize`-sorted), then `Sim::step(&mut env, ActionId)`. Config is `wisp_probe::probe_config`
verbatim (Easy, `max_rounds: 66`, `profile: "autonomous"`, `control_mode: "policy"`,
`story_track: "cited-route"`, `hidden_track: "cited-air"`, `wisp_track: "held"`); order is
`wisp_probe::choose` verbatim (same 17 clauses). `MAX_STEPS = 12_000`,
`STALL_LIMIT = 400` consecutive equal fingerprints (as `priority_encode`).

## Exact output

```
seed=2000 won=true round=41 stalled=false steps=351 tokens_seen=917 pick_divergences=0 first_divergence=none
seed=2001 won=true round=41 stalled=false steps=341 tokens_seen=916 pick_divergences=0 first_divergence=none
seed=2002 won=true round=41 stalled=false steps=360 tokens_seen=954 pick_divergences=0 first_divergence=none
seed=2003 won=true round=41 stalled=false steps=337 tokens_seen=915 pick_divergences=0 first_divergence=none
seed=2004 won=true round=41 stalled=false steps=360 tokens_seen=988 pick_divergences=0 first_divergence=none
seed=2005 won=true round=41 stalled=false steps=349 tokens_seen=919 pick_divergences=0 first_divergence=none
seed=2006 won=true round=41 stalled=false steps=348 tokens_seen=932 pick_divergences=0 first_divergence=none
seed=2007 won=true round=41 stalled=false steps=382 tokens_seen=983 pick_divergences=0 first_divergence=none
seed=2008 won=true round=41 stalled=false steps=342 tokens_seen=908 pick_divergences=0 first_divergence=none
seed=2009 won=true round=41 stalled=false steps=345 tokens_seen=913 pick_divergences=0 first_divergence=none

dropped_by_prioritize=97565 over 3515 states, distinct_tokens=43
  dropped prefix=alchemy occurrences=814
  dropped prefix=available_fuses occurrences=3515
  dropped prefix=available_research occurrences=3515
  dropped prefix=gamble occurrences=1636
  dropped prefix=kc_cast occurrences=84664
  dropped prefix=open_chest occurrences=3421
  distinct prefix=alchemy count=7 alchemy:105,alchemy:146,alchemy:157,alchemy:188,alchemy:54,alchemy:62,alchemy:66
  distinct prefix=available_fuses count=1 available_fuses
  distinct prefix=available_research count=1 available_research
  distinct prefix=gamble count=1 gamble
  distinct prefix=kc_cast count=32 abilities=[A07T,A07U,A081,A0BZ] aims=8 tokens=32
  distinct prefix=open_chest count=1 open_chest
stop seed=2000 reason=won round=40 raw_len=176 legal_len=141 raw_choice=advance legal_choice=advance raw_special=kc_castx32
  stop-raw-token seed=2000 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2001 reason=won round=40 raw_len=185 legal_len=149 raw_choice=advance legal_choice=advance raw_special=alchemyx1,kc_castx32
  stop-raw-token seed=2001 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2002 reason=won round=40 raw_len=198 legal_len=163 raw_choice=advance legal_choice=advance raw_special=kc_castx32
  stop-raw-token seed=2002 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2003 reason=won round=40 raw_len=190 legal_len=155 raw_choice=advance legal_choice=advance raw_special=kc_castx32
  stop-raw-token seed=2003 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2004 reason=won round=40 raw_len=161 legal_len=125 raw_choice=advance legal_choice=advance raw_special=alchemyx1,kc_castx32
  stop-raw-token seed=2004 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2005 reason=won round=40 raw_len=190 legal_len=153 raw_choice=advance legal_choice=advance raw_special=alchemyx2,kc_castx32
  stop-raw-token seed=2005 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2006 reason=won round=40 raw_len=167 legal_len=132 raw_choice=advance legal_choice=advance raw_special=kc_castx32
  stop-raw-token seed=2006 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2007 reason=won round=40 raw_len=145 legal_len=109 raw_choice=advance legal_choice=advance raw_special=alchemyx1,kc_castx32
  stop-raw-token seed=2007 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2008 reason=won round=40 raw_len=176 legal_len=141 raw_choice=advance legal_choice=advance raw_special=kc_castx32
  stop-raw-token seed=2008 token=advance class=supported pick_divergences=0 first_divergence=none
stop seed=2009 reason=won round=40 raw_len=186 legal_len=150 raw_choice=advance legal_choice=advance raw_special=alchemyx1,kc_castx32
  stop-raw-token seed=2009 token=advance class=supported pick_divergences=0 first_divergence=none

learner-reachable clears=10/10
```

## Per-seed table

| seed | won | round | stalled | steps | tokens_seen | pick divergences |
|------|-----|-------|---------|-------|-------------|------------------|
| 2000 | true | 41 | false | 351 | 917 | 0 |
| 2001 | true | 41 | false | 341 | 916 | 0 |
| 2002 | true | 41 | false | 360 | 954 | 0 |
| 2003 | true | 41 | false | 337 | 915 | 0 |
| 2004 | true | 41 | false | 360 | 988 | 0 |
| 2005 | true | 41 | false | 349 | 919 | 0 |
| 2006 | true | 41 | false | 348 | 932 | 0 |
| 2007 | true | 41 | false | 382 | 983 | 0 |
| 2008 | true | 41 | false | 342 | 908 | 0 |
| 2009 | true | 41 | false | 345 | 913 | 0 |

**`learner-reachable clears=10/10`** — same wins, same `round=41` terminal round as `wisp_probe`.

## Dropped-token evidence

`prioritize` really does drop the families the brief named. Summed over 3,515 sampled states
(one per step, all ten seeds):

| prefix | occurrences | distinct tokens |
|--------|-------------|-----------------|
| `kc_cast` | 84,664 | 32 (8 aim points x A07T/A07U/A081/A0BZ) |
| `open_chest` | 3,421 | 1 |
| `available_fuses` | 3,515 | 1 |
| `available_research` | 3,515 | 1 |
| `gamble` | 1,636 | 1 |
| `alchemy` | 814 | 7 |

`dropped_by_prioritize=97565`, 43 distinct tokens. Two of the six prefixes are mask
*placeholder* keys, not actions (`env.rs:2355-2356` inserts `available_fuses` /
`available_research` unconditionally, and the real `fuse:` / `research:` tokens are the ones that
carry the payload), so their absence from the learner list is expected and inert. `open_chest`
and bare `gamble` are genuine core actions with no `action_supported` branch; they also never
appear in any clause of `choose`, so they were never candidates either.

## Load-bearing branch: not applicable, and why (with evidence)

The brief's follow-up ("only if clears < 10/10") does not trigger. The evidence for *why* the
filter is harmless is stronger than a clear count, so it is recorded anyway:

`pick_divergences=0` on every seed. That counter increments on any step where
`choose(&raw_mask)` and `choose(&filtered_legal)` return different tokens. It never fired in
3,515 steps. The reason is structural: `choose` tests 17 clauses, and none of them names
`kc_cast:*`, `alchemy:*`, `open_chest`, or `gamble`. Dropped tokens can only be reached by the
final `actions.first()` fallback, and `advance` is unconditionally legal, so that fallback never
fires. The dropped families were therefore never *offered* to this order - removing them removes
nothing the order wanted.

The stop-state row shows this at the terminal step: both lists would pick `advance`, and the raw
list's only extra content is `kc_castx32` (plus, on five seeds, one or two `alchemy:<uid>`) -
tokens no clause of `choose` names, so their rank is irrelevant.

## Verdict

**Yes - the winning priority order still clears 10/10 on seeds 2000..2009 when restricted to
`Sim::legal_actions`, every run terminating on `round=41` in 337-382 steps with zero stalls and
zero pick divergences.** Dropping `kc_cast:*` and `alchemy:*` is harmless *for this policy*
because this policy never asks for them: its 17 clauses cover only supported families and it
reserves `advance` as the last resort, so the raw mask's extra tokens are all ranked below the
clause that already fires. Consequently the `family-flat` claim that Easy is winnable inside the
learner's action class is **not** falsified by the missing vocabulary, and the missing vocabulary
is **not** a first-order blocker to reachability. It remains a capability ceiling rather than a
reachability bug: `kc_cast:A0BZ` (7,000,000 damage, 450 radius, 500 mana) has no feature slot and
no `action_supported` branch, so no learner in this class can ever select it - the win has to be
earned through supported families only, which this probe confirms it can be.
