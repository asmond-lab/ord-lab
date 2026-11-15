# `navi:gPo:2` - the three residuals

Lane GPO. Scope: `crates/or-ordr-core/src/berry.rs`,
`crates/or-ordr-core/tests/scenarios/berry.rs`, this note. Nothing outside that was edited.

Script: `../waves/ordr-2331-rules/unpack/war3map-recovered.j` (line numbers below are that file).
Tables: `war3map.w3a` / `war3map.w3u` in the same unpack directory.

| # | residual | verdict | pinning test |
|---|----------|---------|--------------|
| 1 | `Iv` (`:62574`) | **(c)** out of episode | `scenarios::berry::iv_reaches_only_the_data_free_aimp_row_a0vn` |
| 2 | `uyo` 꾸러미상자 box (`:23214-:23244`) | **(a)** implemented as a pure rule | `berry::tests::the_bundle_box_grants_only_a_live_unique_pool_entry`, `scenarios::berry::the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool` |
| 3 | three extra treasure spawn points (`q5o=3`, `:62576-:62588`) | **stale** - already implemented in `env.rs` | `scenarios::berry::a_treasure_map_open_appends_the_three_buried_points` |

---

## Residual 1 - `Iv`: (c), out of episode

`Iv[p]` is a per-player integer with eight writers and seven readers.

Start and writers:

```
:57268 set Iv[Aoo]=26
:62574 set Iv[H5o]=Iv[H5o]+10            o9F, the One Piece transition
:15218 set Iv[mvo]=Iv[mvo]+5             Gvo AI21 (line-zone magic resist 5% loss)
:28793 set Iv[ueo]=Iv[ueo]+10            Teo, +10 to all four
:28801 set Iv[ueo]=Iv[ueo]+5             Teo nightmare, +5 to all four
:51941 set Iv[aZt]=Iv[aZt]+3             Brook ultimate
:12490-:12493 set Iv[0..3]=Iv[p]-10      Warcury
:12507-:12510 set Iv[0..3]=Iv[p]-5       Warcury nightmare
```

Readers - the complete list, from `grep -n 'Iv\[' war3map-recovered.j`:

```
:8594  call H9F(gZo,Iv[mZo])
:36722 call H9F(hJt,Iv[CJt])
:52243 call H9F(r0o,Iv[m0o])
:52270 call H9F(r0o,Iv[m0o])
:52298 call H9F(r0o,Iv[m0o])
:58300 call H9F(w0o,Iv[K0o])
:58322 call H9F(w0o,Iv[K0o])
```

`H9F` has no other effect:

```
:8456 function H9F takes unit a9F,integer V9F returns nothing
:8457 if V9F>0 and GetUnitAbilityLevel(a9F,$41303451)==0 then
:8458 call UnitAddAbility(a9F,$41303451)
:8460 call SetUnitAbilityLevel(a9F,$41303451,V9F)
```

`$41303451` is `A0VN`, and the port's own `war3map.w3a` decode says what that row is:

- `A0VN` `original` = **`Aimp`** (the data-free aura shell).
- Its entire override set is `aart`, `achd`, `anam`, `arac`, `areq`, `atp1@1`, `aub1@1` - icon,
  name, race, requirement, tooltip. There is **no** `Data*`, `Had*`, `Oae*`, `Cac*`, `Isx*` or any
  other data field for the level to scale.

The tooltip describes "매 9번째 공격시 ... 공격속도 25% 증가" (라분의 노래), but no script statement
in this map reads `A0VN`'s level except the `==0` guard in `H9F`/`OUt`. The periodic-attack effect
that the tooltip implies is emitted by whatever unit code the row belongs to, not by the level, and
the ability is applied to lane-zone units at constant `Iv`, so nothing about the episode's numbers
moves with it. `grep -n '41303451'` over the whole script returns only three statement shapes:

- `call UnitAddAbility(...,$41303451)` - 2 sites (`:8458`, `:8515`)
- `call SetUnitAbilityLevel(...,$41303451,...)` - 16 sites
- `if ... GetUnitAbilityLevel(...,$41303451)==0 then` - 2 zero guards (`:8457`, `:8514`)

No statement compares the level to a nonzero constant, subtracts it, or branches on `Iv` itself.

**Verdict (c).** `Iv` is a tracked write (`EpisodeState::iv`, initialised to `[26; 4]` at reset,
`o9F`'s `+10` at `env.rs`), and the level it feeds lands on a row the table cannot decode. It stays
`#[serde(skip)]` and out of the fingerprint. **No magic-resistance number was invented.** The
pinning test asserts the `Aimp` base, the exact seven-field override set, and the three statement
shapes (2 add / 16 level write / 2 zero guard) over the recovered script, so a future edit that
"models" `Iv` has to delete that assertion.

## Residual 2 - `uyo` 꾸러미상자: (a), implemented

The earlier claim ("the port has no handler") was about **`env.rs`**, and it is still true there:
`grep -rn 'uyo\|bundle\|꾸러미' crates/ --include=*.rs` returns only doc comments (`audit.rs`,
`env.rs`, `item_flags.rs`, `nav.rs`, and the existing berry test). But the body is a real map rule,
so per the classification rule that is still **(a)** and it is now built in `berry.rs`.

Body, `:23214-:23246`:

```
:23214 function uyo takes player Gyo,integer ryo returns integer
:23219 loop
:23220   exitwhen Xyo>=pN[Ryo]
:23221   if AN[Ryo*$1f4+Xyo]==ryo then      find the requested raw in the unique pool
:23223     call Vvo(Ryo,Xyo,1)              swap-remove that entry
:23228 if not gyo then                      -1: already obtained
:23236   return -1
:23239 set hv[Ryo]=hv[Ryo]+1                unique-acquisition counter
:23240 call SetPlayerAbilityAvailable(Gyo,ryo,true)
:23241 call SaveBoolean(vN,GetPlayerId(Gyo),ryo,true)   item flag
:23242 call Gvo(Gyo,ryo)                    apply the item effect
:23244 call TriggerEvaluate(sQ)             quest handler pass
:23245 return ryo
```

and the wrapper that calls it, `Obo` `:23247-:23278`:

```
:23252-:23271 if pbo==$41313441..$4131344a then set vbo=$41493032..$41493230   ten casts -> ten raws
:23273 if uyo(Wbo,vbo)!=-1 then
:23274   call ShowUnit(Abo,false)
:23275   call KillUnit(Abo)
:23276   call SetPlayerState(Wbo,PLAYER_STATE_RESOURCE_LUMBER,...,+4)
```

What it grants: **one unique-pool item**, chosen by the cast (not drawn). What it costs: **the
box**, if `A149`'s carrier `h0BR` is the open body - killed at `:23274-:23275`, no mana, no gold.
What counters move: `hv[p] + 1` (`:23239`), the `vN` item flag for that raw (`:23241`), the item's
own `Gvo` effect (`:23242`), the quest handler pass (`:23244`), and **4 lumber** (`:23276`).

The ten casts and their raws, from the script's if-chain in order:

| cast | raw | item |
|------|-----|------|
| `A14A` | `$41493032` | `AI02` |
| `A14B` | `$41493030` | `AI00` |
| `A14C` | `$41493031` | `AI01` |
| `A14D` | `$41493033` | `AI03` |
| `A14E` | `$41493138` | `AI18` |
| `A14F` | `$41493231` | `AI21` |
| `A14G` | `$41493137` | `AI17` |
| `A14H` | `$41493139` | `AI19` |
| `A14I` | `$41493136` | `AI16` |
| `A14J` | `$41493230` | `AI20` |

`war3map.w3a` `A149` (base `Aspb`, `anam` `꾸러미상자_아이템선택`) lists exactly these ten in this
order at `spb1@1`, and `war3map.w3u` shows the only carrier: `h0BR` (original `hrif`) with
`uabi = A149,A0KA,Avul`. The script creates `h0BR` twice (`:68491`, `:81367`), and both are map-side
unit placements the episode never fabricates, which is why nothing in `env.rs` calls this rule yet.

### Implemented in `berry.rs`

```rust
pub const BUNDLE_BOX_SPELLS: [(&str, &str); 10]   // script order, table above
pub const BUNDLE_BOX_LUMBER: i64 = 4;             // :23276
pub struct BundleBoxClaim { item, hv_after, lumber }
pub fn bundle_box_item(spell: &str) -> Option<&'static str>          // Obo :23252-:23271
pub fn bundle_box_open(requested: &str, pool: &mut Vec<String>, hv: u32) -> Option<BundleBoxClaim>
```

`bundle_box_open` is the whole `uyo` rule: find the raw in the pool (`:23221`), swap-remove through
[`crate::nav::unique_pool_take`] (`:23223`), then `hv + 1` (`:23239`) and 4 lumber (`:23276`).
`None` is the `-1` refusal (`:23228-:23236`), which skips the `hv` bump and the lumber exactly as
`:23273` does. The rule stays pure: no `EpisodeState`, no RNG - the map draws nothing here, the
player picks the entry by casting a specific one of the ten.

### Exact `env.rs` block for the integration lane

This is the only piece that needs the file it does not own. It assumes a new `ActionKind::OpenBundle`
and token `open_bundle:<cast>`; the pieces it needs already exist (`EpisodeEnv.state.hv`,
`state.item_pool_unique`, `state.lumber`, `state.item_flags`, `apply_item_effect`,
`pay_archaeologist`, `state.spawns`).

```rust
// `Obo` `:23247-:23278` dispatch, `uyo` `:23214-:23246` body. The box cast names the rawcode
// directly (no draw), so the rule is a lookup, not an RNG call.
ActionKind::OpenBundle => {
    let cast = token.strip_prefix("open_bundle:").unwrap_or_default();
    let Some(item) = crate::berry::bundle_box_item(cast) else {
        return rejected(state, token);
    };
    let Some(claim) = crate::berry::bundle_box_open(
        item,
        &mut state.item_pool_unique,
        state.hv[0],
    ) else {
        // `:23228-:23236` returns -1; `:23273` then skips the kill and the lumber.
        return rejected(state, token);
    };
    // `:23274-:23275` ShowUnit/KillUnit of the A149 carrier h0BR.
    state.spawns.remove_first(crate::entity::H0BR_RAW);
    // `:23276` +4 lumber.
    state.lumber += claim.lumber as i32;
    // `:23239` hv, `:23241` vN flag, `:23242` Gvo.
    state.hv[0] = claim.hv_after;
    state.item_flags.insert(claim.item.clone());
    apply_item_effect(state, &claim.item);
    // `:23244` TriggerEvaluate(sQ).
    pay_archaeologist(state, 0);
}
```

Gate for the autonomous mask (only while a live `h0BR` exists, mirroring `open_chest`):

```rust
for (cast, item) in crate::berry::BUNDLE_BOX_SPELLS {
    mask.insert(
        format!("open_bundle:{cast}"),
        status(
            !terminated
                && state.spawns.find(crate::entity::H0BR_RAW).is_some()
                && state.item_pool_unique.iter().any(|held| held == item),
        ),
    );
}
```

Two things the integration lane must add itself: `entity::H0BR_RAW` (`"h0BR"`) and the
`ActionKind::OpenBundle` + `open_bundle:` token parse. Neither exists today, and neither is in this
lane's file set.

## Residual 3 - three treasure spawn points: stale, already implemented

The claim was that `AE`/`pE` (`:977-:979`) along with `q5o=3` (`:62576-:62588`) had no consumer in
the port. That is no longer true, and it was already false when this lane opened.
`env.rs`'s `TreasureBox::TreasureMap` arm reads:

```rust
crate::berry::TreasureBox::TreasureMap { maps_left } => {
    state.treasure_maps[player] = maps_left;
    // `:62577 set q5o=3` then `:62582-:62584`: three `yto` points inside `Xc` (`:81304`).
    for _ in 0..crate::hidden::TREASURE_MAP_ENTRIES {
        state.treasures.push_rect(
            crate::hidden::TREASURE_RECT.0,
            crate::hidden::TREASURE_RECT.1,
            &mut state.shared,
        );
    }
    state.oi = state.shared.state();
}
```

- `hidden::TreasureList` is `AE`/`pE` with `vE` as the append cursor, `push_rect` is the
  two-step `yto` pair of `:62582-:62583`, and `TREASURE_MAP_ENTRIES = 3` is `q5o=3` (`:62577`).
- `TREASURE_RECT = ((-6016.0, -2336.0), (3744.0, 6080.0))` is `Xc` (`:81304`).
- `EpisodeState::treasures` is that list, and the `xjF` walk (`:22775-:22800`) consumes it through
  `hidden::treasure_walk` from `env.rs`.
- The arm appends per open and never rewrites: two map opens leave six slots.

**Verdict: stale.** The three points are implemented. The new test
`a_treasure_map_open_appends_the_three_buried_points` drives the public `open_chest` action on a
seeded shared OI, asserts `up[p]` 5 -> 4, asserts three live points inside `Xc`, and asserts a
second open appends three more. No edit to `env.rs` was needed and none was made.

## Tests added

1. `berry::tests::the_bundle_box_grants_only_a_live_unique_pool_entry` - the rule: one grant per live
   pool entry, `hv + 1`, 4 lumber, refusal on the second ask, ten distinct unique items, and
   `A149`/`A0VN` rejected as box casts.
2. `berry::iv_reaches_only_the_data_free_aimp_row_a0vn` - residual 1 (c): `A0VN` is `Aimp` with the
   seven-field override set, and every `$41303451` statement is an add, a level write, or a
   `==0` guard (2 / 16 / 2).
3. `berry::the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool` - residual 2 (a):
   the port's table equals the script's `:23252-:23271` pairs in order and equals
   `war3map.w3a` `A149`'s `spb1@1`, and `bundle_box_open` grants/refuses correctly.
4. `berry::a_treasure_map_open_appends_the_three_buried_points` - residual 3 stale-proof: three
   points per treasure-map open, inside `Xc`, appending across opens.
