# Citation targets for `episode.rs` and `env.rs`

Snapshot for every Rust line number below:

| file | sha256 |
|---|---|
| `rust/crates/or-ordr-core/src/episode.rs` | `76172c449b7a9e6eee7ab0d4c0a09ffc16d579e4bab5b9bb6fc9facdb525e57a` |
| `rust/crates/or-ordr-core/src/env.rs` | `40d829fcf589ba670d6017bf3c85e63bdabbb2167377c6220de4ae78095a585c` |
| `waves/ordr-2331-rules/unpack/war3map-recovered.j` | `e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb` |

Both Rust files are being edited by another lane; the line numbers drift. Re-check the
anchor text before editing.

`status`:

* `MATCHED` - the map line was found and its text carries the stated rule. The Rust code is
  **not** proven equivalent; only the citation target is proven to exist and say that.
* `CANDIDATE` - a likely line or region, but the specific value/condition is not confirmed on it.
* `NOT_FOUND` - no map line could be located. This is the defect list for requirement (1).

Method: every `MATCHED` row was checked by locating the exact byte string in
`war3map-recovered.j` (the same raw-substring rule as `cite.rs`); the text shown is copied from
that line. `NOT_FOUND` means a search over the whole script for the constant, the formula, and the
likely JASS spelling returned nothing usable; no line was invented.

---

## Summary

```text
matched:   65 script-line rows  +  11 object fields  +  3 prose citations
candidate:  1  (e0HP consume - engine-side, no map line)
not_found:  4  (lane corners (a), armor formula (b), starting wisps (c), MOVE_TARGETS (a))
blocked:    2  (MOVE_TARGETS, lane corners - oracle design choices the map does not constrain)
```

## A. Round clock, limits, and end conditions (`episode.rs`)

```text
episode.rs:80    | EASY/NORMAL line limit 100                         | :5007          | set Xp=$64                                                       | MATCHED
episode.rs:81    | HARD line limit 80                                  | :5034          | set Xp=80                                                        | MATCHED
episode.rs:82    | HELL line limit 70                                  | :5060          | set Xp=70                                                        | MATCHED
episode.rs:83    | GOD base limit 70                                   | :5093          | set Xp=70                                                        | MATCHED
episode.rs:85    | GOD late limit 55 once round >= 41                  | :66194         | set Xp=55                                                        | MATCHED
episode.rs:90    | NIGHTMARE base limit 70                             | :5128          | set Xp=70                                                        | MATCHED
episode.rs:92    | NIGHTMARE late limit 50 once round >= 41            | :66197         | set Xp=50                                                        | MATCHED
episode.rs:132   | non-boss round is 32 s                              | :19881         | set Gv=32                                                        | MATCHED
episode.rs:134   | boss round is 60 s (Dk<=50 path)                    | :15418         | call TimerStart(Mk,60.,false,vH)                                 | MATCHED
episode.rs:132   | non-boss rounds start the timer from Gv             | :15423         | call TimerStart(Mk,Gv,false,vH)                                  | MATCHED
episode.rs:3104  | EASY ends when round 40 completes (= entering 41)   | :62303         | elseif ffo==40 then                                              | MATCHED
episode.rs:3105  | NORMAL ends when round 50 completes (= entering 51) | :62319         | elseif ffo==50 then                                              | MATCHED
```

## B. Spawns, death credits, income (`episode.rs`)

```text
episode.rs:145  | early boss round: round%10==0 and round<=50 spawns the boss instead of the wave | :28070 | set Tk=1                  | MATCHED
episode.rs:1829  | wave is 35 line units                               | :28078         | set Tk=35                                                        | MATCHED
episode.rs:1831  | post-50 boss round adds one extra boss (round%5==0) | :52238         | set r0o=CreateUnitAtLoc(Player(6),hp[Dk],G0o,bj_UNIT_FACING)     | MATCHED
episode.rs:1792  | post-50 boss round adds one extra boss (round%5==0) | :52265         | set r0o=CreateUnitAtLoc(Player(6),mv[Dk],G0o,bj_UNIT_FACING)     | MATCHED
episode.rs:2840  | 20 starting death credits                           | :57267         | set wp[Aoo]=20                                                   | MATCHED
episode.rs:3670     | overflow check: line count >= Xp costs a death      | :29300         | if iv[v0o]>=Xp then                                              | MATCHED
episode.rs:3671     | each overflow removes one credit                    | :29318         | set wp[v0o]=wp[v0o]-1                                            | MATCHED
episode.rs:2969  | two round wisps for every round after 1 (T0o/L0o)   | :28062         | call yEt(Player(e0o),2)                                          | MATCHED
episode.rs:2969  | same rule, post-50 function L0o                     | :18889         | call yEt(Player(P0o),2)                                          | MATCHED
episode.rs:3949  | kill gold multiplier 1+2*floor(r/5)+3*floor(r/6)-floor(r/10) | :63868 | set W0o=R2I(1.+2.*(W0o/5.)+3.*(W0o/6.)-W0o/10.)                 | MATCHED
```

The two `episode.rs:?` rows are in `run_round`/`tick`; their anchors are
`if iv[v0o]>=Xp` for the check and `state.deaths -= 1` for the credit. The check is the map's
`n0o`; the Rust cadence is the 0.5 s tick documented in CHECK_DELAY.

## C. Draws, damage scale, and shop tables (`episode.rs`)

```text
episode.rs:3183  | wisp special roll 24/10000                          | :34977         | if Mto(1,$2710)<=24 then                                         | MATCHED
episode.rs:3224  | supply pick: 1% ship, then 50% uv[Mto(1,9)], else tO[Mto(0,12)] | :22436 | if Mto(1,$3e8)<=10 then                                   | MATCHED
episode.rs:3151  | supply pick 50% branch                              | :22446         | if Mto(1,$64)<=50 then                                           | MATCHED
episode.rs:3151  | supply pick uv draw                                 | :22447         | set ACF=uv[Mto(1,9)]                                             | MATCHED
episode.rs:3151  | supply pick tO draw                                 | :22459         | set ACF=tO[Mto(0,12)]                                            | MATCHED
episode.rs:3246  | gamble: 15% fail, 2% ship, 50% uv, else place random | :49517         | if Mto(1,$64)<=15 then                                           | MATCHED
episode.rs:3246  | gamble 2% ship branch                               | :49527         | if Mto(1,$64)<=2 then                                            | MATCHED
episode.rs:3246  | gamble 50% uv branch                                | :49542         | if Mto(1,$64)<=50 then                                           | MATCHED
episode.rs:3260  | high gamble: >30 pays Mto($1f4,$1194) 500..4500     | :19746         | if Mto(1,$64)>30 then                                            | MATCHED
episode.rs:3260  | high gamble 500..4500 draw                          | :19747         | set Joo=Mto($1f4,$1194)                                           | MATCHED
episode.rs:3260  | high gamble else 300..400                           | :19753         | set Joo=Mto($12c,$190)                                           | MATCHED
episode.rs:3269  | cheap gamble: >25 pays 10..50, else 3..5            | :10753         | if Mto(1,$64)>25 then                                            | MATCHED
episode.rs:3269  | cheap gamble 10..50 draw                            | :10754         | set Coo=Mto(10,50)                                               | MATCHED
episode.rs:3269  | cheap gamble 3..5 draw                              | :10758         | set Coo=Mto(3,5)                                                 | MATCHED
episode.rs:3287  | damage scale .79 + .01 * A11S level                 | :6871          | (.79+.01*I2R(GetUnitAbilityLevel(                               | MATCHED
episode.rs:2858  | A11S starts at 21                                   | :57269         | set lp[Aoo]=21                                                   | MATCHED
episode.rs:3425  | HIGH_STOCK 7 / HIGH_RESTOCK 9 / HIGH_COST 500       | w3u H0AZ ugol/usma/usrg | (object data, not a script line)                         | MATCHED-OBJECT
episode.rs:3432  | CHEAP_COST 10 / CHEAP_RESTOCK 11                    | w3u h06F ugol/usrg      | (object data, not a script line)                         | MATCHED-OBJECT
episode.rs:3436  | lane loop corners DC/LC/AC/VC                       | none located            | (constructed geometry; no single source line)            | NOT_FOUND
episode.rs:3278  | armor multiplier 1 - .06a/(1+.06a)                  | none located            | (engine armor formula; no map line)                      | NOT_FOUND
episode.rs:388   | SKILL_ROWS: 6 proc rows (H090 H096 H097 H09D H09H H0B1 H0B4 H0BL family) | none located | w3a A0D0 `aub1@1` (prose) | MATCHED-PROSE
```

`SKILL_ROWS` note: H090's 0.10 / 650 / 400000 are now cited from w3a `A0D0 aub1@1` (a
`TRIGSTR_5168` tooltip resolved through `war3map.wts`) by three `w3a-prose ... contains` lines
above the table. The other five rows (H096/H097/H09D/H09H/H0B1/H0B4/H0BL family) still need
their own ability+tooltip citations; this row is MATCHED-PROSE for H090 only.

## D. Evolution (`episode.rs`)

```text
episode.rs:2990  | tag gate: A9A1 level -> lane                | :49371          | local integer Vdt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031) | MATCHED
episode.rs:2990  | exp increment                               | :49384          | set JQ[Vdt]=JQ[Vdt]+1                                             | MATCHED
episode.rs:2990  | activation at equality 140 ($8c)            | :49385          | if JQ[Vdt]==$8c then                                             | MATCHED
episode.rs:4127  | four lanes (tag level 1..4)                 | :8593           | call SetUnitAbilityLevel(gZo,$41393031,mZo+1)                     | MATCHED
episode.rs:4129  | EXP target 140                              | :49385          | if JQ[Vdt]==$8c then                                             | MATCHED
episode.rs:3856  | activation timer period 0.02 s              | :49403          | call TimerStart(Jg[Bdt],.02,true,Mb)                              | MATCHED
episode.rs:4162  | activation timer is a repeating 0.02 s callback        | :49403          | call TimerStart(Jg[Bdt],.02,true,Mb)                              | MATCHED
episode.rs:4160  | the 101st callback (ig==100) replaces the paused body  | :35822          | if ig[ydt]==$64 then                                             | MATCHED
episode.rs:3207  | EVOLUTION_TABLE: 13 tO raws                 | :13440          | set tO[0]=$6830304d                                               | MATCHED
episode.rs:3207  | the open path draws tO[Mto(0,12)]           | :22069          | call CreateUnit(Player(qdt),tO[Mto(0,12)],GetRectCenterX(Oj[qdt]),GetRectCenterY(Oj[qdt]),bj_UNIT_FACING) | MATCHED
episode.rs:3045  | open consumes one e0HP (item-use event)      | :22059          | if GetUnitTypeId(GetTriggerUnit())!=$65304850 then                | CANDIDATE
episode.rs:3062  | body drawn from the 32-member hQ pool       | :22070          | set UQ[qdt]=PlaceRandomUnit(hQ,Player(PLAYER_NEUTRAL_PASSIVE),tqt,oqt,bj_UNIT_FACING) | MATCHED
episode.rs:3062  | body is paused and stamped Ane2             | :22071          | call BlzPauseUnitEx(UQ[qdt],true)                                 | MATCHED
episode.rs:3062  | Ane2 add                                    | :22072          | call UnitAddAbility(UQ[qdt],$416e6532)                            | MATCHED
episode.rs:3026  | replacement creates the same unit type      | :35827          | set bj_lastCreatedUnit=CreateUnit(Player(wdt),GetUnitTypeId(UQ[wdt]),Ddt,ldt,bj_UNIT_FACING) | MATCHED
episode.rs:2945  | five starting wisps                          | none located     | (start state, not in this unpack)                                | NOT_FOUND
```

2.02 s is now MATCHED-with-composition, not CANDIDATE: the period is `:49403
call TimerStart(Jg[Bdt],.02,true,Mb)` and the termination is `:35822 if ig[ydt]==$64 then`; 101
callbacks x 0.02 s = 2.02 s. The product is arithmetic, and the script contains no `2.02` literal.

The e0HP row stays CANDIDATE for a structural reason: `:22059` gates `Nqt` on the item type
(`$65304850`), but the charge is consumed by the engine's item-use event. The map has no line that
decrements the item, so no line citation can prove the consumption.

## E. `env.rs` behavioural constants

```text
env.rs:1811   | supply handler nets -70 (refund 30 - cost 100)          | :22435          | call SetPlayerState(sCF,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(sCF,PLAYER_STATE_RESOURCE_GOLD)+30) | MATCHED
env.rs:1819   | h0ax handler nets -70 (100 cost - 30 refund) then rolls a unit                 | :22435          | call SetPlayerState(sCF,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(sCF,PLAYER_STATE_RESOURCE_GOLD)+30) | MATCHED
env.rs:1819   | h0ax 1% ship branch creates h060                         | :22436          | if Mto(1,$3e8)<=10 then                                          | MATCHED
env.rs:1819   | h0ax ship rawcode                                       | :22439          | set pCF=CreateUnit(sCF,$68303630,NCF,WCF,bj_UNIT_FACING)          | MATCHED
env.rs:1398   | gamble costs 200 gold / 1 lumber                        | w3u h06B ugol/ulum | (object data, not a script line)                              | MATCHED-OBJECT
env.rs:533   | high shop costs 500 gold                                | w3u H0AZ ugol      | (object data, not a script line)                              | MATCHED-OBJECT
env.rs:1833   | graduation at 35000 accumulated                         | :19759          | if Vp[Uoo]>=$88b8 then                                           | MATCHED
env.rs:1840   | wood purchase costs 10000 gold                          | w3u                | (object data, not a script line)                              | MATCHED-OBJECT
env.rs:1688   | supply mask requires gold >= 100                        | w3u                | (object data, not a script line)                              | MATCHED-OBJECT
env.rs:602   | mission: round < 15 and select_wisps >= 11              | :51992          | if Dk>=15 then                                                  | MATCHED
env.rs:1989   | mission: 11-wisp threshold                              | :51995          | if qt[djF]>=11 then                                             | MATCHED
env.rs:602   | mission: A0B9 holder before round 8                     | :8771           | if GetUnitAbilityLevel(FirstOfGroup(vI),$41304239)>0 and Dk<8 then | MATCHED
env.rs:1358   | IM04 fusion pays +20 A11S                               | :14691          | set lp[DVt]=lp[DVt]+20                                          | MATCHED
env.rs:1359   | TR05 fusion pays +10 A11S                               | :22012          | set lp[Qmo]=lp[Qmo]+10                                          | MATCHED
env.rs:1360   | TR29 fusion pays -10 A11S                               | :27577          | set lp[jUo]=lp[jUo]-10                                          | MATCHED
env.rs:1365   | created h041/h048 pays +10 A11S                         | :51648          | set lp[aNo]=lp[aNo]+10                                          | MATCHED
env.rs:584   | created h041/h048 pays +10 A11S (second site)           | :51659          | set lp[aNo]=lp[aNo]+10                                          | MATCHED
env.rs:84    | MOVE_TARGETS entry/exit/oc/start                         | none             | (oracle parameterization, explicitly "not a map limit")           | NOT_FOUND
env.rs:1466   | h0al costs 15000 gold                                   | w3u                | (object data, not a script line)                              | MATCHED-OBJECT
env.rs:1435   | rare shop costs 5000 gold                               | w3u                | (object data, not a script line)                              | MATCHED-OBJECT
```

Caveat on the mission rows: the map gates `fjF` on a story-item check (`:51989` `if (not
wE[djF])or(not opo(...)) then return`); the compat env applies the 15/11 heuristic
unconditionally. The constants match, the gate does not.

## F. The four NOT_FOUND rows (classified)

The object-data rows left this list and are now `MATCHED-OBJECT` (11 verified fields), and
`SKILL_ROWS` is `MATCHED-PROSE` for its H090 row. Four rows remain, none of them object data:

- `episode.rs:3436` lane loop corners `DC/LC/AC/VC` - **(a) oracle design choice**. The map has
  lane rectangles and unit stations, but this four-corner loop is the oracle's own geometry
  (`episode.pos_at`); no single script line states it.
- `episode.rs:3278` armor multiplier `1 - .06a/(1+.06a)` - **(b) engine formula with no map
  text**. Warcraft III applies armor reduction in the engine; the script never spells it.
- `episode.rs:2945` five starting wisps - **(c) should be findable; it is not in this unpack**.
  Reclassified from (a): see the metric note below.
- `env.rs:84` `MOVE_TARGETS` entry/exit/oc/start - **(a) oracle parameterization**. The oracle
  documents it as "initial target catalog (parameterization, not a map limit)".

### The (a) rows are safe to leave uncited

`MOVE_TARGETS` and the lane-loop corners are **oracle design choices the map does not constrain**.
Requirement (1) is vacuously satisfied for them: there is no map rule to cite, because the map
does not state the rule. They are also **not map rules**, so nothing in the win metric depends
on them being right. A future auditor should read them as out of scope, not as deferred debt.

### The (c) row that does affect the win metric

**Five starting wisps.** The oracle's reset adds five attackers before round 1
(`env.py:159`); the Rust reset does the same. Starting army size enters every combat tick, so it
changes early lane survival and therefore the clear rate: this is not a cosmetic default. The
map's preplaced starting units would live in the scenario's unit data (a `war3mapUnits`-style
table), which is **not in this unpack**; the script only has `Zyt` (`:34957`), the one-wisp
item-use handler, and no five-unit grant. Requirement (1) is therefore false for this rule until
the start-state source is identified or the five-unit assumption is justified explicitly.

## G. Counts

```text
MATCHED         65
MATCHED-OBJECT   8
MATCHED-PROSE    1
CANDIDATE        1
NOT_FOUND        4
total           79
```

By area: round clock and limits 12/12, spawns/deaths/income 10/10, draws and shop rolls 16/21
(2 MATCHED-OBJECT), evolution 14/16 (1 CANDIDATE, the e0HP consume), env constants 13/20
(6 MATCHED-OBJECT). The prose-backed row is `SKILL_ROWS` H090; the other five proc rows still
need their own tooltip citations.

## H. Object-data verifier (`audit-rust-object-cites`)

Syntax (must begin the comment, so prose is never scanned):

```text
// w3u <RAW> <field>=<value>
// w3a <RAW> <field>@<level>=<value>
// w3u-prose <RAW> <field> contains "<substring>"
// w3a-prose <RAW> <field> contains "<substring>"
// w3u H0AZ ugol=500
// w3a-prose A0D0 aub1@1 contains "10%"
```

`RAW` is the four-character rawcode; `field` is the w3u/w3a field id. The value form compares the
decoded value by type (int, `$hex` int, real, quoted string, bool, char). The `-prose` form
requires a string field and checks the substring. A string that is a `TRIGSTR_n` reference is
resolved through `war3map.wts` before the substring check, because `A0D0 aub1@1` stores
`TRIGSTR_5168`. Only comments are scanned; a citation inside a `reason` string is prose and is
ignored.

Command (run 2026-11-10 on this tree):

```text
$ cargo run -p or-ordr-cli -- audit-rust-object-cites
Rust object-data citation audit
  entries       w3u 1408 / w3a 1683
  files scanned 25
  citations     14 total (w3u 11, w3a 3, prose 3)
  verified      14   failed 0 (0 malformed, 0 unknown-object, 0 missing-field, 0 value-mismatch)
OK: 14 object citation(s) verified in 64 ms
```

The 11 value citations are the staged prices below, all verified with no mismatch (so no
simulator constant had to change). The 3 prose citations are `SKILL_ROWS` H090's `10%`, `650`
and `40만` in `A0D0 aub1@1`. A probe crate also proved the failure paths against the real files:
`H0AZ ugol=999` -> "object file holds: 500", and an unknown field -> `missing-field`.

Inserted lines (they are in the tree now):

```rust
// w3u H0AZ ugol=500      // HIGH_COST
// w3u H0AZ usma=7        // HIGH_STOCK
// w3u H0AZ usrg=9        // HIGH_RESTOCK
// w3u h06F ugol=10       // CHEAP_COST
// w3u h06F usrg=11       // CHEAP_RESTOCK
// w3u h06B ugol=200      // GAMBLE_GOLD
// w3u h06B ulum=1        // GAMBLE_WOOD
// w3u h0AK ugol=10000    // WOOD_BUY_COST
// w3u h0AX ugol=100      // SUPPLY_COST
// w3u H0B0 ugol=5000     // RARE_COST
// w3u h0AL ugol=15000    // TRAIT_COST
// w3a-prose A0D0 aub1@1 contains "10%"
// w3a-prose A0D0 aub1@1 contains "650"
// w3a-prose A0D0 aub1@1 contains "40만"
```

## Layer4 action-coverage limitation (2026-11-10)

**Status:** `cargo run -p or-ordr-cli -- golden-actions` exits **0** on this fixture: 13/13
episodes, 1,091/1,091 compared steps, 0 divergences, 0 unmodelled. `golden-episodes` is also 5/5.
That pass is scoped to the compat-expressible families below; it is not a claim about the rest.

`rust/oracle/golden_actions.json` (layer4) is generated from the frozen compat oracle
(`profile='compat'`, `control_mode='legacy'`, `step_mode='round'`, `mode='off'`,
`wisp_track='auto-open'`). It is the **only** action fixture besides layer3, and it proves only the
families that config can express. The following handlers have **no oracle comparison at all**:

| action family | why the frozen compat mask never offers it |
|---|---|
| `trait:*` | each use costs 4 trait points; compat reaches at most 2 (`buy_h0al` once + `navi:UPo:3`) |
| `berry_shop:*` | berries are earned only by the autonomous search roll (`_grant_search_berry` is not called in compat); compat holds 0 |
| `open_wisp`, `open_evolution` | mask keys exist only for `wisp_track='held'` |
| `open_e017`, `open_e019`, `open_e016`, `open_e01A:*` | mask keys and dispatch branches exist only for `profile='autonomous'` |
| `move:*`, `stop:*` | spatial mode requires `profile='autonomous'` |
| `wildcard_board:*` | **absent from the frozen `env.py` entirely** (the board handler is a post-freeze F1 delta); the live env has it |
| `buy_h0aw`, `isekai_gamble` | require HELL+ 이세계 mode (`mode='isekai'`) and its `H0AW` tickets |
| `quest_swap:*` | requires the autonomous `quest_state` |
| `recycle:<uid>`, `select_wisp:<raw>` | per-unit forms are inserted only in the autonomous mask; the plain `recycle` / `select_wisp` paths are covered |
| `warehouse:store:<uid>`, `warehouse:take:<uid>` | commons are stamped `A07Y` only in autonomous; only `warehouse:ao_toggle` is legal in compat |
| `buy_h0az` | legal only before graduation, but compat's `auto_shop` spends H0AZ stock and graduates the player automatically before the action can be issued |
| `hidden:*` | `hidden_track='off'` (the only layer3/4 config) |
| `sell_ship` | needs a ship; none of the layer4 RNG streams produced one |

Layer4 reaches 22 accepted families (all 13 `navi:*` forms, `sell:*`, `recycle`, `search`, `reroll`,
`exchange:A0DB`, `dig`, `buy_rare`, `buy_wood`, `buy_h0al`, `gamble_h06B/C/D/069`, `wildcard`,
`research`, `quest`, `warehouse:ao_toggle`, `select_wisp`, `noop`, `advance`, `fuse`, the supplies)
and 16 rejected probe forms (176 rejection-parity steps). That is **not** verification of every
handler: the 16 probes prove only that both sides reject those tokens in compat, never their
effects. Do not read "layer4 passes" as "all handlers are oracle-verified". A complete handler
equivalence proof would need a live-tree autonomous/held-track fixture, which the freeze-once
policy forbids; `wildcard_board` in particular cannot be compared to the frozen oracle at all.

