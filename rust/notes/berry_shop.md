# `berry_shop` residual closure

Family: `berry_shop` (`rust/crates/or-ordr-core/src/berry.rs`).
Reconciled against `waves/ordr-2331-rules/unpack/war3map-recovered.j` (recovered script, 1-based
lines). Every claim below names the line it rests on; the line text is quoted verbatim where the
claim is a rule.

## Classification rule

| class | meaning | consequence |
|---|---|---|
| (a) | map rule that affects episode outcome | implement in the port, pin with a test |
| (b) | engine behaviour (war3, not the map) | register the engine-external source; family becomes `EngineApprox` |
| (c) | no episode effect, or no source exists | `out-of-episode`, with the line proof plus a test pinning it |

`out-of-episode` here means: the map does execute the code, but no input the simulator can reach
feeds it, so its value is a constant (or an absent tier) for every simulated episode. It is not a
confession of missing work and it does not weaken a golden.

## Verdicts

| # | residual | class | evidence | pinning test |
|---|---|---|---|---|
| 1 | registered-account tier `cet` / `oIo` | (c) | `:8263-:8293` gate, `:9145` name source, `:85582-:85679` literal table, `:84789` + `:84813-:84819` kind 2, `:35344`/`:35360`/`:35380` purchase branches | `berry::the_cet_tier_cannot_change_a_purchase` |
| 2 | 포네그리프 ritual | (a) | `:6060-:6133` completion body, `:6069` `Pp`, `:6071-:6077` per-player loop, `:6109` `jj` spend, `:73979-:73998` death abort, `:77108-:77160` admission, `:77152`/`:77155` timers | `berry::the_ritual_pays_one_berry_per_connected_player`, `berry::the_ritual_channel_is_fifty_with_a_decoder_and_150_without`, plus the existing `env::tests::the_glyph_channel_pays_one_berry_and_aborts_on_a_dead_decoder` |
| 3 | 원피스 | (a) | `:62562-:62574` (decrement, ten berries, `A0KV`, four abilities, `lp`, `Iv`), `:57281` start value, `:83551` registration, `:63858-:63860` chest body | `berry::the_one_piece_reward_is_the_whole_zero_transition` |
| 4 | save-code load / POINT boxes | (c) | `:51359` slot restore, `:51098-:51099` sync writer, `:51352` save-code gate, `:51266-:51269` / `:51304-:51307` `POINT` parse, `:28398-:28412` splitter | `berry::save_code_and_point_boxes_have_no_input_path` |

---

## Residual 1 — registered-account tier: (c)

The gate is a pure string comparison against names compiled into the map:

```text
:8263 function oIo takes integer BQo,integer dQo returns boolean
:8265 local string fQo=AO[BQo]
:8273 if IE[qQo]==dQo and fQo==tIo then
:8280 function cet takes integer het,integer iet returns boolean
:8281 if iet==47 then
:8282 return oIo(het,1)
:8283 elseif iet==49 then
:8284 return oIo(het,2)
:8285 elseif iet==41 then
:8286 return oIo(het,4)
:8287 elseif iet==46 then
:8288 return oIo(het,3)
:8289 elseif iet==48 then
:8290 return oIo(het,5)
:8291 endif
:8292 return true
```

`AO[p]` is the runtime player name and nothing else:

```text
:9141 function DKo takes nothing returns nothing
:9145 set AO[wKo]=GetPlayerName(Player(wKo))
```

The tier table is emitted by `iOF` (`:85580-:85681`) as literal `set QE[FE]="..."` / `set IE[FE]=n`
pairs. It has no input: no save slot, no hash, no `GetPlayerTechCount`, no game-cache read. The only
readers of the tier are `cet` itself and its wrappers `BrF` (`:8294-:8295`) and `Uao`
(`:9514-:9517`), and the equip path `Qao` (`:15656`). None of them is a spend.

**Why the tier cannot change a purchase.** Every id `cet` gates is `dE` kind 2:

```text
:84789 call SaveInteger(dE,41,3,2)
:84813 call SaveInteger(dE,43,3,2)
:84814 call SaveInteger(dE,44,3,2)
:84815 call SaveInteger(dE,45,3,2)
:84816 call SaveInteger(dE,46,3,2)
:84817 call SaveInteger(dE,47,3,2)
:84818 call SaveInteger(dE,48,3,2)
:84819 call SaveInteger(dE,49,3,2)
```

and `aDo` branches only on kind 0 and kind 1:

```text
:35339 if not cet(KDo,bDo) then
:35344 if yDo==0 then
:35360 elseif yDo==1 then
:35363 if DDo<lDo then
:35368 set gE[KDo]=DDo-lDo
:35380 endif
```

There is no kind-2 arm before `:35380`, so a kind-2 title returns without spending whether `cet`
passes or not. `cet` returning false at `:35339` merely returns one branch earlier to the same
state. The port models this exactly: `title_row` reports kind 2 for those ids, `claim_title`
returns `allowed: false` for kind 2 before any berry moves, and `registered_ok` is therefore inert
for every purchase.

The test reads the verdict from the port's own catalogue rather than trusting this paragraph:
`the_cet_tier_cannot_change_a_purchase` iterates the five gated ids, asserts `title_row(id).kind == 2`,
asserts `claim_title` refuses at tier 0 **and** at tier 5, and asserts the spend is zero at both
tiers. If a future edit made one of those rows kind 0 or kind 1, the test fails immediately.

## Residual 2 — 포네그리프: (a)

Completion body, in full, from `:6060`:

```text
:6060 function Aao takes nothing returns nothing
:6061 local integer Nao=0
:6063 if Cj!=null and Npo(Cj) then
:6064 call PauseUnit(Cj,false)
:6065 set bj_lastPlayedSound=DGo("Sound\Interface\QuestCompleted.wav",null,$7f,1.,false,1.,1.)
:6066 call StartSound(bj_lastPlayedSound)
:6067 call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|cffF15F5F[시스템]|r "+GetUnitName(Cj)+"이(가) '포네그리프  해독'에 성공")
:6068 call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|c00c6fbfb포네그리프에 새겨진 비밀을 밝혀냈습니다.|r")
:6069 if not Pp then
:6070 call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|cffff8200보상|r : |cff00d9ff1 베리|r 획득!")
:6071 loop
:6072 exitwhen Nao>=4
:6073 if CO[Nao]then
:6074 set gE[Nao]=gE[Nao]+1
:6075 endif
:6076 set Nao=Nao+1
:6077 endloop
:6078 endif
```

### What `Aao` does that a berry function must not silently drop

1. `:6065-:6066` a completion sound (`Sound\Interface\QuestCompleted.wav`). No model value; recorded
   as `PONEGRYPH_SUCCESS_SOUND` so it is not lost.
2. `:6067-:6068` two chat lines. Presentation only.
3. `:6079-:6093` a treasure-locator sweep over `AE`/`pE`: if `vE==0` it prints an error, otherwise it
   adds a "Quest To Me" special effect at every listed treasure and announces that all treasure
   locations are shown. This is *not* berry logic and it does not move gold, lumber or the line. The
   port has no `AE`/`pE` treasure list (the same absence recorded for `xjF`/`Jp` in `env.rs`), so
   nothing is invented for it.
4. `:6094-6105` teardown of the death trigger `kj`, the timer dialog `Uj` and the timer `Sj`.
5. `:6106-6109` `Ej=false`, `Cj=null`, `nj=false`, **`jj=false`**. The unlock is spent.
6. `:6110-6131` the failure branch, reached when `Cj==null` or `Npo(Cj)` is false: it announces the
   failure, tears the same handles down, and clears `Ej`/`Cj`/`nj` but **not** `jj`.

### The `Pp` guard at `:6069`

`Pp` is a real map global with a known initial value and reachable writers:

```text
:585  boolean Pp=false
:11065 set Pp=true      (F0o, the round-timer body behind pH at :79518)
:62306 set Pp=true      (round 40, Lp==1 loss)
:62322 set Pp=true      (round 50, not gp loss)
:62339 set Pp=true      (round 65 clear)
```

So the `:6069` guard is reachable: it turns the payout off for the rest of the game once the game
has ended. The port models it as the `earn_disabled` argument of `ponegryph_payout`, with
`PP_START = false` recording the initial value. Both branches are tested.

### The death abort `vao`

```text
:73979 function vao takes nothing returns nothing
:73980 local unit pao=GetTriggerUnit()
:73981 if pao==Cj then
:73982 call DisplayTimedTextToForce(...해독 중 유닛이 사망하여 해독에 실패했습니다.)
:73983-:73994 destroy kj / Uj / Sj
:73995 set Ej=false
:73996 set Cj=null
:73997 set nj=false
```

`vao` pays nothing and does not touch `jj`. The payout contract covers it twice over: `Cj` is nulled,
so the `:6094`-branch of `Aao` cannot re-enter, and `ponegryph_payout` pays zero for a dead decoder
(`decoder_alive == false`), which is what `env::finish_glyph_channel` passes when the decoder is no
longer in the army. Pinned by the existing
`env::tests::the_glyph_channel_pays_one_berry_and_aborts_on_a_dead_decoder`.

### The channel

```text
:77111 if nj or(not jj) then
:77118 if GetUnitAbilityLevel(Iao,$41303830)>0 or ... $41383030)>0 then
:77124 elseif GetUnitAbilityLevel(Iao,$416c6f63)>0 then
:77130 if Ej then
:77140 call PauseUnit(Iao,true)
:77152 call TimerStart(Sj,50.,false,rV)
:77155 call TimerStart(Sj,150.,false,rV)
```

`600,50/150` durations: `ponegryph_duration(true) == 50.0` (`:77152`), `(false) == 150.0`
(`:77155`). Admission order (`jj`, `nj`, eight decode abilities, `Aloc`, `Ej`) is
`ponegryph_admit`, unchanged, and its refusal enum keeps the map's order.

### Pure functions added / pinned

| function | rule |
|---|---|
| `ponegryph_payout(decoder_alive, earn_disabled, connected) -> [i64; 4]` | `:6063` alive gate, `:6069` `Pp` gate, `:6071-:6077` one berry per `CO[Nao]` |
| `ponegryph_gain(decoder_alive, defeated) -> i64` | single-player view of the same rule |
| `ponegryph_unlocked_after(decoder_alive, before) -> bool` | `:6109` `jj=false` on success only |
| `PP_START` | `:585` `boolean Pp=false` |
| `PONEGRYPH_SUCCESS_SOUND` | `:6065` |
| `ponegryph_duration(has_decoder) -> f64` | `:77152` / `:77155` |

Tests: `the_ritual_pays_one_berry_per_connected_player`,
`the_ritual_channel_is_fifty_with_a_decoder_and_150_without`.

## Residual 3 — 원피스: (a), wired

`o9F` at the zero transition, line by line:

```text
:62562 elseif B5o>=96 and up[H5o]!=0 then
:62563 set up[H5o]=up[H5o]-1
:62564 if up[H5o]==0 then
:62565 set gE[H5o]=gE[H5o]+10
:62566 call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,GetPlayerName(Player(H5o))+"|r 님이 |cffff69b4원피스|r를 찾 았습니다!\n보상으로 |cff00d9ff10 베리|r를 획득했습니다!")
:62567 call DisplayTimedTextToPlayer(Player(H5o),0.,0.,10.,"|cffff8200★|r 기록지침에 |cffff69b4원피스|r 능력이 추가됩니다!")
:62568 call mkF(wW[H5o],$41304b56,true)
:62569 call UnitAddAbility(y[H5o],$41304b54)
:62570 call UnitAddAbility(y[H5o],$41304b55)
:62571 call UnitAddAbility(y[H5o],$41304b53)
:62572 call UnitAddAbility(y[H5o],$41304b52)
:62573 set lp[H5o]=lp[H5o]+10
:62574 set Iv[H5o]=Iv[H5o]+10
```

Line-by-line reconciliation against the port:

| map line | port |
|---|---|
| `:62562` gate `B5o>=96 and up[p]!=0` | `treasure_box_open(roll, maps_left)` → `TreasureMap`/`OnePiece`, gold fallthrough at zero |
| `:62563` decrement | `TreasureMap { maps_left: left }` / `treasure_maps[player] = 0` in `env::open_treasure_box` |
| `:62564` zero test | `one_piece_reward(maps_left_after)` and the `OnePiece` branch |
| `:62565` `+10` berries | `ONE_PIECE_BERRIES`, applied as `state.berries +=` |
| `:62566` announcement | text only, not modelled |
| `:62568` `A0KV` | `ONE_PIECE_RECORD_ABILITY`, inserted into `item_flags` |
| `:62569-:62572` four abilities | `ONE_PIECE_ABILITIES` = `A0KT`, `A0KU`, `A0KS`, `A0KR`; A0KU via `item_auras`, the other three via `apply_one_piece_auras` |
| `:62573` `lp += 10` | `ONE_PIECE_LP_BONUS`, `state.a11s_level += 10` (read by `damage_scale`) |
| `:62574` `Iv += 10` | `ONE_PIECE_IV_BONUS`, `state.iv[player] += 10` (tracked, unobserved) |

New in this lane: `ONE_PIECE_LP_BONUS`, `ONE_PIECE_IV_BONUS`, `OnePieceReward`,
`one_piece_reward`, and the test `the_one_piece_reward_is_the_whole_zero_transition`, which pins all
six payoffs at once and asserts the non-transition returns `None`.

`up[p]` starts at 5 (`:57281 set up[Aoo]=5`) and `o9F` (`:62563`) is its only writer.
`o9F` is registered as the `A0KQ` effect handler (`:83551 call Kdt(12,$41304b51,gWt)`); its only
carrier `h075` is created by the bounty roll (`:63858-:63860`), which the port models
(`episode::spawn_bounty_chest`), so the branch is reachable from a real run and is an (a).

## Residual 4 — save-code load / POINT boxes: (c)

Both paths consume a player-entered string.

Save-code load (`f5t`):
```text
:51336 function V1o takes integer l1o,integer a1o returns string
:51340 return LoadStr(yn,l1o,a1o)
:51342 function f5t takes nothing returns nothing
:51352 if V1o(w5t,0)=="202502131" then
:51357 set eE[w5t]=S2I(V1o(w5t,2))
:51359 set gE[w5t]=S2I(V1o(w5t,4))
```

(`eE`, the clear count, is slot 2 at `:51357`; `gE`, the berry counter, is slot 4 at `:51359`. A
brief written as "`:51359` `S2I(V1o(w5t,2))`" mixes the two; the berry slot is 4.)

The `yn` hashtable is filled from a sync payload, not from any game state:

```text
:51096 function f1o takes nothing returns nothing
:51098 local string q1o=BlzGetTriggerSyncData()
:51099 call SaveStr(yn,d1o,wn[d1o],q1o)
```

POINT boxes (`J5t` / `k5t`):

```text
:51266 if vS[0]=="CODY" then
:51268 elseif vS[0]=="POINT" then
:51269 set gE[n5t]=gE[n5t]+S2I(vS[1])
:51304 if vS[0]=="CODY" then
:51306 elseif vS[0]=="POINT" then
:51307 set gE[p5t]=gE[p5t]+S2I(vS[1])
```

with the splitter

```text
:28398 function Hbt takes string wbt,string Dbt returns nothing
:28407 if lbt==Dbt then
:28408 set pS=pS+1
:28411 set vS[pS]=vS[pS]+lbt
```

The strings `J5t` walks are an archive keyed by the player's account name
(`:51251 local string C5t=WO[GetPlayerId(Player(n5t))]`, written from `BlzGetTriggerSyncData` at
`:50496` / `:50552`) plus the `iO` archive the map ships, whose entries are themselves
`"CODY,<n>,<id>"` / `"POINT,<n>"` lines (`:31189-:31226`).

**Why this is (c).** `BlzSendSyncData` / `GetEventPlayerChatString` are player inputs. The port's
action space (`env::Action::from_token`) has no chat, no sync and no name-edit token; the only
`berry_shop:*` tokens are `berry_shop:title:<id>` and `berry_shop:skin:<raw>:<id>`, which route
through `claim_title` / `buy_skin`. Therefore `save_code_berries` and `point_box_berries` have no
reachable caller and their values are constants for every simulated episode. No engine behaviour is
involved, so this is not (b); nothing about the episode outcome changes, so it is (c), not (a).

The pin is `save_code_and_point_boxes_have_no_input_path`: it scans `crates/or-ordr-core/src/**/*.rs`
for a call-shaped occurrence of either symbol and asserts the hit list is empty. It ignores the
definition line and comment/string prose, so the audit census line in `audit.rs` does not satisfy it
and a real caller would.

## What the integration lane still needs in `env.rs`

Two (a) gaps remain in a file this lane does not own. Both are a single contiguous replacement of
three lines in `env::finish_glyph_channel`; nothing else changes.

Current code:

```rust
    let alive = state.army.units.iter().any(|unit| unit.raw == decoder);
    let gain = crate::berry::ponegryph_gain(alive, state.lost);
    if gain > 0 {
        state.berries += gain;
    }
```

Replacement:

```rust
    let alive = state.army.units.iter().any(|unit| unit.raw == decoder);
    // `Aao` :6071-:6077: one berry per connected player. The port runs player 0 only; `state.lost`
    // is the `Pp` gate at :6069.
    let payout = crate::berry::ponegryph_payout(alive, state.lost, [true, false, false, false]);
    state.berries += payout[0];
    // `Aao` :6109 `set jj=false`: a successful completion spends the unlock; the failure branch
    // (:6110-:6131) and `vao` (:73979-:73998) leave it set. This is independent of `Pp`: `:6109`
    // sits in the alive branch, outside `if not Pp then` (:6069-:6078).
    state.ponegryph_unlocked =
        crate::berry::ponegryph_unlocked_after(alive, state.ponegryph_unlocked);
```

After that, `berry::ponegryph_gain` is still exported as the single-player convenience wrapper and
keeps its current tests; nothing else in `env.rs` needs to move.

## Test inventory for this lane

| test | file | what it pins |
|---|---|---|
| `the_cet_tier_cannot_change_a_purchase` | `tests/scenarios/berry.rs` | residual 1 (c): five gated ids are kind 2, spend is 0 at tier 0 and tier 5 |
| `the_ritual_pays_one_berry_per_connected_player` | `tests/scenarios/berry.rs` | residual 2: per-player payout, `Pp` gate, dead-decoder gate, `jj` spend |
| `the_ritual_channel_is_fifty_with_a_decoder_and_150_without` | `tests/scenarios/berry.rs` | residual 2: `:77152` / `:77155` |
| `the_one_piece_reward_is_the_whole_zero_transition` | `tests/scenarios/berry.rs` | residual 3: all six `:62565-:62574` payoffs |
| `save_code_and_point_boxes_have_no_input_path` | `tests/scenarios/berry.rs` | residual 4 (c): no production caller |
| `the_ritual_payout_is_per_player_and_spends_the_unlock` | `src/berry.rs` | unit view of residual 2 |
| `the_one_piece_reward_is_the_whole_zero_transition` | `src/berry.rs` | unit view of residual 3 |
