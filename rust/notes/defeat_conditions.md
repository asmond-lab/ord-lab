# Defeat conditions in ORDR 2.331, and what `or-ordr-core` implements

Source: `waves/ordr-2331-rules/unpack/war3map-recovered.j`
(3,127,135 bytes, SHA256 `e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb`).
Rust compared against `rust/crates/or-ordr-core/src/episode.rs`. Only the map text is treated as
truth; the goal of the comparison is to list where the port deviates.

## 1. Direction of the unit-count check: CONFIRMED, and it is "too many"

The defeat test is a lower-bound on the **live** lane-unit count, not an upper bound on a cleared
lane. `iv` is the count of hostile lane units currently alive (:634 declaration; incremented on every
spawn at :8596/:52239/:52266/:52279/:58296/:58318/:36705 and decremented on every death at :56067 —
see `rust/notes/unit_count_zero.md` §3).

```jass
29292: loop
29293: exitwhen v0o>=4
29294: if CO[v0o] and(not Pp) then
29295: if Dk<=40 then
29296: set O0o=15
29297: else
29298: set O0o=10
29299: endif
29300: if iv[v0o]>=Xp then
29301: set j0o=Bg
29302: if j0o!=0 then
29303: set Bg=qg[j0o]
29304: else
29305: set dg=dg+1
29306: set j0o=dg
29307: endif
29308: if j0o>$1ffe then
29309: set k0o=0
29310: else
29311: set qg[j0o]=-1
29312: set k0o=j0o
29313: endif
29314: set dP=k0o
29315: set qP[dP]=Player(v0o)
29316: set BP[dP]=wp[v0o]
29317: call Beo(dP)
29318: set wp[v0o]=wp[v0o]-1
29319: if wp[v0o]<=0 then
29320: call DisplayTextToForce(bj_FORCE_ALL_PLAYERS,GetPlayerName(Player(v0o))+"|r 님이 데스 카운트에 도달하여 |cffff0000패배|r하셨습니다.")
29321: call DisplayTimedTextToPlayer(Player(v0o),0.,0.,10.,"|cffa29091[패배]|r 자신의 라인 유닛이 |cff00ced1"+I2S(Xp)+"|r 에 도달하여 |cffff0000패배|r하셨습니다.")
29322: call Xlo(v0o)
29323: endif
```

Read literally:

- :29300 `if iv[v0o]>=Xp then` — **you lose a credit when the live lane count reaches the cap.**
- :29318 `set wp[v0o]=wp[v0o]-1` — one credit spent per evaluation while still over the cap.
- :29319 `if wp[v0o]<=0 then` — the elimination is at **zero credits**, not zero units.
- :29321 `자신의 라인 유닛이 ... Xp 에 도달하여 패배` — the player-facing text says the lane units
  *reached* the cap.

The rest of the script agrees that more alive lane units is worse, never better:

- :29340 `set Gm[rm]=Xp-iv[v0o]` is the "remaining" figure printed by :19623 as
  `남은 유닛 카운트` ("remaining unit count").
- :9992 `set C0o=(Xp-iv[S0o])*10` is the round score; :62333 `set ffo=(Xp-qp[t0o])*50` is the final
  score. Both **fall** as `iv` rises.

So: **`iv >= Xp` is a danger counter (too many alive), never `iv <= 0`.** Any loss test written as
`line == 0` or `line <= 0` would be a direction inversion.

## 2. Rust's loss condition: direction matches

`rust/crates/or-ordr-core/src/episode.rs:3588-3596`:

```rust
3588        if t + 1e-9 >= self.cap_t {
3589            self.cap_t += SPAWN_TICK;
3590            if state.line.len() as u32 >= difficulty.line_limit(r) {
3591                self.deaths -= 1;
3592                if self.deaths <= 0 {
3593                    self.lost = true;
3594                    return true;
3595                }
3596            }
3597        }
```

- Quantity: `state.line.len()` — the live lane rows, the same quantity as `iv`.
- Comparison: `>=` against `line_limit(r)` — the same direction as :29300.
- Credit: `self.deaths = 20` at `episode.rs:2769`, matching `set wp[Aoo]=20` (:57267).
- Loss at zero credits: `self.deaths <= 0` — matches :29319.
- The check runs every `SPAWN_TICK` (0.5 s, `episode.rs:3349`). The map runs `n0o` at every round
  start (:29347-:29350, a `bk` condition :84036) and at the end of every spawn tick (:52306 and
  :58329 `call TriggerEvaluate(WQ)`, with `WQ` carrying `jH=n0o` at :84039), plus a 0.5 s `Rk`
  trigger (:16550-:16553) that runs only after the wave budget is spent (:52221/:58282 →
  `nQ` → `s0o` :69245-:69246) and is disabled at each round start (:29349). Effective cadence:
  0.5 s in both.

**Verdict: the direction is correct; no inversion in `or-ordr-core`.** The defects are elsewhere
(§5): the credit counter is never reset the way the map resets it, and two map-elimination paths are
not losses in the port.

## 3. The `Xp` / line-limit table

`integer Xp=$270f` (:591) is the default before difficulty selection; difficulty and round then set:

| difficulty | Lp | `Xp` lines 1-40 | `Xp` lines 41+ | map lines | Rust `line_limit` | match |
|---|---|---|---|---|---|---|
| easy 쉬움 | 1 | 100 | 100 | :5007 `set Xp=$64` | 100 at every round | yes |
| normal 보통 | 2 | 100 | 100 | :5019 `set Xp=$64` | 100 at every round | yes |
| hard 어려움 | 3 | 80 | 80 | :5034 `set Xp=80` | 80 at every round | yes |
| hell 지옥 | 4 | 70 | 70 | :5060 `set Xp=70` | 70 at every round | yes |
| god 신 | 5 | 70 | 55 | :5093 `set Xp=70`, :66194 `set Xp=55` | 70, then 55 at round >= 41 | yes |
| nightmare 악몽 | 6 | 70 | 50 | :5128 `set Xp=70`, :66197 `set Xp=50` | 70, then 50 at round >= 41 | yes |

The round-41 change is at round **entry**, which is what Rust's `round >= 41` models: the branch sits
in `qfo` (:66133), a `bk` (round-start) condition (:84033), with `Hfo=Dk` (:66134):

```jass
66191: elseif Hfo==41 then
66192: if Lp==5 then
66193: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,5.,"|cff04ffc4[알림]|r 41라운드가 되어 유닛 카운트가 |cffff00ff55|r (으)로 줄어듭니다. 유닛 카운트 경고 알림이 45부터 활성화됩니다.")
66194: set Xp=55
66195: elseif Lp==6 then
66196: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,5.,"|cff04ffc4[알림]|r 41라운드가 되어 유닛 카운트가 |cffff00ff50|r (으)로 줄어듭니다. 유닛 카운트 경고 알림이 40부터 활성화됩니다.")
66197: set Xp=50
66198: endif
66199: call MultiboardSetTitleText(No[Qp],"|cffffb0ff유닛 카운트 제한 : |cff00FF00"+(I2S(Xp)+" |cffffb0ff도달시 패배"))
```

Rust's table is `episode.rs:76-98` (`Difficulty::line_limit`), and the scenario test
`rust/crates/or-ordr-core/tests/scenarios/clock.rs:90-113` pins all twelve (difficulty, round)
points against these same five literals.

**Verdict: `line_limit(round, difficulty)` matches the map for all six difficulties and both round
bands.**

## 4. Every defeat path in the script

"Defeat" here means the map eliminates a player: the only code that does that is `Xlo`
(:29277-:29286, the sole writer of `CO[player]=false` at :29283). Its call sites are the complete
list: :29322, :31511, :33778, :62261, :62273, :62285, :62297, :76606.

### 4.1 Line overflow burns a death credit; zero credits eliminates (Lp 1-6)

| item | value | lines |
|---|---|---|
| count | `iv` (live lane units) | :634, :8596, :56067 |
| limit | `Xp` | :591, §3 table |
| credits | `wp` (`integer array wp`) | :602 |
| start | 20 per player | :57267 `set wp[Aoo]=20` |
| reset | **0 at round 50 for Lp>=3** | :19847-:19859 |
| decrement | one per over-cap evaluation | :29318 |
| elimination | `wp<=0` → `Xlo` | :29319-:29322 |

```jass
29300: if iv[v0o]>=Xp then
29301: set j0o=Bg
29302: if j0o!=0 then
29303: set Bg=qg[j0o]
29304: else
29305: set dg=dg+1
29306: set j0o=dg
29307: endif
29308: if j0o>$1ffe then
29309: set k0o=0
29310: else
29311: set qg[j0o]=-1
29312: set k0o=j0o
29313: endif
29314: set dP=k0o
29315: set qP[dP]=Player(v0o)
29316: set BP[dP]=wp[v0o]
29317: call Beo(dP)
29318: set wp[v0o]=wp[v0o]-1
29319: if wp[v0o]<=0 then
29320: call DisplayTextToForce(bj_FORCE_ALL_PLAYERS,GetPlayerName(Player(v0o))+"|r 님이 데스 카운트에 도달하여 |cffff0000패배|r하셨습니다.")
29321: call DisplayTimedTextToPlayer(Player(v0o),0.,0.,10.,"|cffa29091[패배]|r 자신의 라인 유닛이 |cff00ced1"+I2S(Xp)+"|r 에 도달하여 |cffff0000패배|r하셨습니다.")
29322: call Xlo(v0o)
29323: endif
```

The round-50 reset is the one that bites a long run:

```jass
19844: function M0o takes nothing returns nothing
19845: local integer u0o
19846: local player Y0o
19847: if Dk!=50 then
19848: set Y0o=null
19849: return
19850: endif
19851: if not gp then
19852: set Y0o=null
19853: return
19854: endif
19855: set lk=lk+1
19856: set u0o=0
19857: loop
19858: exitwhen u0o>=4
19859: set wp[u0o]=0
```

`M0o` runs only for `Dk==50` and `gp` (which is true only for Lp>=3: :5033, :5059, :5092, :5127),
and it sets every player's credits to **0** at the "신세계" transition. After that, the first overflow
eliminates. Nothing in the script ever restores `wp` to 20.

### 4.2 Boss-round timeout eliminates (Lp 1-6)

`Ct` counts bosses spawned and not yet killed: +1 at :52235 / :58292, -1 in the boss death handler
:74252 (registered on `rF`, the Player(6) unit-death trigger, :84032 and :85458). At every round end,
`Vfo` is a condition of `yk` (:84031):

```jass
31503: function Vfo takes nothing returns nothing
31504: local integer afo
31505: if (ModuloInteger(Dk,10)==0 and Dk>0)or(ModuloInteger(Dk,5)==0 and Dk>50) then
31506: set afo=0
31507: loop
31508: exitwhen afo>=4
31509: if Ct[afo]!=0 then
31510: call DisplayTimedTextToPlayer(Player(afo),0.,0.,10.,"|cffa29091[패배]|r 보스를 시간내에 잡지 못해 |cffff0000패배|r하셨습니다.")
31511: call Xlo(afo)
31512: endif
31513: set afo=afo+1
31514: endloop
31515: endif
31516: endfunction
```

Test: a boss round (`Dk%10==0 and Dk>0`, or `Dk%5==0 and Dk>50`) that ends with `Ct[player]!=0` —
i.e. **the boss spawned and is still alive at round end** — eliminates that player. The round timer is
60 s on boss rounds up to 50 (`TimerStart(Mk,60.,false,vH)` :15418); `vH` is `Q0o`, whose whole body
is `set lk=lk-1` (:24882-:24883), so expiry just releases the round and the check above decides.

### 4.3 Round-35 story deadline eliminates everyone (Lp 3-6 only)

A branch of the round-end phase `o0o` at `ffo==35` (`ffo=Dk`, :62224). Easy and normal have no
branch; the four higher difficulties each require a story counter `rv` above a threshold:

```jass
62253: elseif ffo==35 then
62254: if Lp==3 then
62255: if rv<=9 then
62256: set lk=lk+1
62257: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,99999.,"|cffa29091[패배]|r |cffff000035라운드|r까지 [|cffff00ff어인섬|r] 을(를) 파괴하지 못하셨습니다.")
62258: set t0o=0
62259: loop
62260: exitwhen t0o>=4
62261: call Xlo(GetPlayerId(Player(t0o)))
62262: set t0o=t0o+1
62263: endloop
62264: return
62265: endif
```

```jass
62266: elseif Lp==4 then
62267: if rv<=11 then
62268: set lk=lk+1
62269: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,99999.,"|cffa29091[패배]|r |cffff000035라운드|r까지 [|cffff00ff드레스로자|r] 을(를) 파괴하지 못하셨습니다.")
62270: set t0o=0
62271: loop
62272: exitwhen t0o>=4
62273: call Xlo(GetPlayerId(Player(t0o)))
62274: set t0o=t0o+1
62275: endloop
62276: return
62277: endif
```

```jass
62278: elseif Lp==5 then
62279: if rv<=12 then
62280: set lk=lk+1
62281: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,99999.,"|cffa29091[패배]|r |cffff000035라운드|r까지 [|cffff00ff홀케이크섬|r] 을(를) 파괴하지 못하셨습니다.")
62282: set t0o=0
62283: loop
62284: exitwhen t0o>=4
62285: call Xlo(GetPlayerId(Player(t0o)))
62286: set t0o=t0o+1
62287: endloop
62288: return
62289: endif
```

```jass
62290: elseif Lp==6 then
62291: if rv<=13 then
62292: set lk=lk+1
62293: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,99999.,"|cffa29091[패배]|r |cffff000035라운드|r까지 [|cffff00ff와노쿠니|r] 을(를) 파괴하지 못하셨습니다.")
62294: set t0o=0
62295: loop
62296: exitwhen t0o>=4
62297: call Xlo(GetPlayerId(Player(t0o)))
62298: set t0o=t0o+1
62299: endloop
62300: return
62301: endif
62302: endif
```

Thresholds: hard `rv<=9`, hell `rv<=11`, god `rv<=12`, nightmare `rv<=13` — defeat if the count is
at or below, i.e. the required island was not destroyed by the end of round 35. The defeat is global:
every player is `Xlo`-ed inside the loop, `lk` is bumped first (:62256 etc.) and the function
`return`s, so the run ends there. `rv` is `integer rv=0` (:640), incremented at 14 story-destruction
sites (:4178, :7518, :28094, :29454, :31776, :31807, :33487, :34059, :34075, :49825, :51212, :55377,
:61322, :74390).

### 4.4 Egghead (n009) 240 s deadline eliminates everyone (Lp 5-6 only)

`d2F` spawns story unit `n009` and, for `Lp>=5`, starts a 240 s timer `uY`:

```jass
38658: function d2F takes nothing returns nothing
38659: local unit V2F=CreateUnit(Player(5),$6e303039,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)
38660: local code H2F
38661: local trigger B2F
38662: call UnitAddAbility(V2F,$41393034)
38663: call SetUnitAbilityLevel(V2F,$41303451,Rv)
38664: set H2F=gCt
38665: set B2F=CreateTrigger()
38666: call TriggerRegisterUnitEvent(B2F,V2F,EVENT_UNIT_DAMAGED)
38667: call TriggerAddCondition(B2F,Condition(H2F))
38668: set ZY=KMo(0)
38669: call TimerStart(ZY,1.,true,ZCt)
38670: call StartSound(DGo("Sound\\Interface\\QuestNew.wav",null,$7f,1.,false,0.,0.))
38671: if Lp>=5 then
38672: set uY=KMo(0)
38673: set YY=CreateTimerDialog(uY)
38674: call TimerDialogSetTitle(YY,"|cffFF0000에그헤드|r 제한시간")
38675: call TimerDialogDisplay(YY,true)
38676: call TimerStart(uY,240.,false,uCt)
38677: endif
```

`uCt` is `x7F` (:81119), which on expiry eliminates all four players and prints the defeat:

```jass
76598: function x7F takes nothing returns nothing
76599: local integer s7F=0
76600: call PauseTimer(uY)
76601: call DestroyTimerDialog(YY)
76602: call Uqo(uY)
76603: set lk=lk+1
76604: loop
76605: exitwhen s7F>=4
76606: call Xlo(s7F)
76607: set s7F=s7F+1
76608: endloop
76609: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"|cffa29091[패배]|r 제한시간 내에 "+GetObjectName($6e303039)+" 격파에 실패했습니다")
76610: endfunction
```

The timer is paused and destroyed when `n009` dies (:65134-:65136), so this only fires if the story
boss is not killed in time.

### 4.5 Player leaves the game

```jass
33776: function Ylo takes nothing returns nothing
33777: call DisplayTextToForce(bj_FORCE_ALL_PLAYERS,GetPlayerName(GetTriggerPlayer())+" |cff00c8ff님이 게임을 나가셨습니다.|r")
33778: call Xlo(GetPlayerId(GetTriggerPlayer()))
33779: endfunction
```

An elimination of the leaving player, not of the others. Irrelevant to a single-seat simulator.

### 4.6 Lookalikes that are NOT defeats

| line | what it actually is |
|---|---|
| :29324 | warning only (`iv >= Xp-15` / `Xp-10`), a UI message |
| :54088 | warning for the same credit system; `BP[dP]` is a copy of `wp` (:29316) |
| :78441 | Davy Back Fight mini-game loss: steals a companion unit, no elimination |
| :24882-:24883 | the round timer expiring only decrements `lk` |
| :71644 | the clear message (a win) |
| :22357 | a pre-spawn warning about `n009`; the defeat itself is §4.4 |

## 5. Gap list (before the map-fidelity repair; kept as the audit record)

| map path | map test | Rust status | evidence |
|---|---|---|---|
| 4.1 line overflow | `iv>=Xp` per 0.5 s, credits 20 → 0 | **implemented** | `episode.rs:3588-3596`, `:2769` |
| 4.1b credit reset at round 50 (Lp>=3) | `set wp[u0o]=0` | **missing** | no `deaths = 0` anywhere in `or-ordr-core`; `deaths_suffered()` still hardcodes `20 - deaths` (`episode.rs:3019-3021`) |
| 4.2 boss timeout | boss round ends with `Ct!=0` → `Xlo` | **not a loss**: `finish()` sets the `boss_timeout` flag (`episode.rs:3926-3934`) but leaves `lost` false, and `terminated()` is `lost \|\| round >= end_round` (`episode.rs:3024-3026`) | map :31503-:31515 |
| 4.3 round-35 story deadline | `rv<=9/11/12/13` at Lp 3/4/5/6 | **missing entirely** | no `STORY_DEADLINE`, `deadline_due` or `rv` in `or-ordr-core`; the Python oracle has it (`ordr/episode.py:269`, `:2035-2036`, `:2474-2477`) and the Rust port did not carry it |
| 4.4 Egghead 240 s | Lp>=5, `uY` expiry → all `Xlo` | **missing** | no 240 s mission timer in `or-ordr-core`; the whole story system is off (`story_track: "off"`, `episode.rs:2355/2378`) |
| 4.5 player leaves | `Xlo` on leave | not applicable | single-seat simulator |

The boss-timeout gap is inherited from the oracle, and the oracle makes it explicit: `BOSS_TIMEOUT_DEFEAT = False` (`ordr/episode.py:279`), with the map's defeat text cited nowhere near it. Whatever the reason, the map path is still a defeat and the port does not apply it.

**Rust defeat paths the map does not have: none.** The only Rust-only "terminal-ish" signal is the
`boss_timeout` result flag, and it is not a defeat in either direction (the map's corresponding moment
*is* a defeat, so this is a missing path, not an extra one).

Consequences worth stating plainly:

1. **A boss surviving its round costs nothing in the port.** The map eliminates every player who lets
   a boss live to the end of the round (:31509-:31511). In `or-ordr-core` the episode continues and
   can still win, because `terminated()` ignores the flag.
2. **The round-35 deadline does not exist in the port.** On hard..nightmare the map ends the run at
   the end of round 35 unless the island is destroyed; `or-ordr-core` runs on to round 66 regardless.
   (The Python oracle models it only when the story track is enabled, `ordr/episode.py:2035-2036`.)
3. **Credits are permanent.** The map zeroes `wp` at round 50 on Lp>=3 (:19859); the port keeps the
   original 20 credits for the whole run, and `deaths_suffered()` hardcodes 20.
4. **The Egghead deadline does not exist**, on god/nightmare.

## 6. UNKNOWN and a side finding

1. **Intent of `set wp[u0o]=0` (:19859).** The code makes the next overflow fatal; it could also be a
   deliberate "new world resets the death counter" where 0 means "disabled". The decrement/compare
   pair (:29318-:29319) only supports "fatal". Settling it needs a designer note or a playtest; nothing
   in the script re-initialises `wp`.
2. **Whether `Ct` can be non-zero at a non-boss round.** It is written only at boss spawn (:52235,
   :58292) and boss death (:74252), and a boss that survives its own round eliminates the player at
   that round end, so carry-over cannot be observed in a surviving run. Settled by the code; only a
   simultaneous boss-spawn/death race could change it, and that is UNKNOWN from text alone.
3. **`rv`'s per-stage meaning.** It is a story-destruction counter; the thresholds are explicit, but
   which story stage maps to which increment is not named in the script (the object names are). The
   Python oracle's `STORY_DEADLINE` comments (:262-266 in `ordr/episode.py`) map them, and those
   comments are not map text, so they are not used as evidence here.
4. **Side finding, out of the requested scope but same class (wrong timing): the round length.**
   The map's non-boss round timer is `Gv`, and `integer Gv=35` (:639) is only lowered to 32 at the
   round-50 transition (:19881, Lp>=3 only). So rounds 1-49 last **35 s** on every difficulty (32 s only
   from round 50, and only on Lp>=3), while `round_seconds` in `or-ordr-core` (`episode.rs:122-128`)
   returns 32 s for every non-boss round. That is a 3 s shortfall in the post-spawn window for rounds
   1-49 and affects when the round ends (hence how long the cap can drain credits). Settling it needs
   a decision on whether the port intends `Gv=35`; the map line is unambiguous.

## 7. Implementation status after the repair

Everything below is in `rust/crates/or-ordr-core/src/episode.rs` unless stated otherwise.

| map path | status | where | test |
|---|---|---|---|
| 4.1 line overflow | implemented (unchanged) | `RoundCombat::tick` `>= line_limit` | existing |
| 4.1b round-50 credit reset | **implemented** | `advance_end`: `round == 50 && Lp>=3 -> deaths = 0` | `round_50_zeroes_the_credits_on_hard_and_up` |
| 4.2 boss timeout | **implemented as a loss** | `RoundCombat::finish`: boss row still in the line -> `lost = true` (and `boss_timeout` stays set) | `boss_surviving_its_round_ends_the_run` |
| 4.3 round-35 deadline | **implemented, gated on the story track** | `story_deadline` + `advance_end`; `story_rv` is the `rv` counter | `round_35_deadline_eliminates_hard_and_up_only` |
| 4.4 Egghead 240 s | **not implemented** | needs the story/stage subsystem (`n009` is story stage 14, `d2F` :38658) | none |
| 4.5 player leaves | not applicable | single-seat simulator | none |

Notes on 4.3: the 14 `rv` increment sites are story-kill handlers (`Z7F` :34047 spawns stage 0 and
`set rv=rv+1` :34059; the rest are the later stages). No story track exists in `or-ordr-core`
(`story_track` is `"off"` everywhere), so `story_rv` is only fed by a caller that models the story.
The deadline is gated on `story_track != "off"` for the same reason the oracle gates it: with the
story off nothing can be cleared and the check would be an unconditional round-35 loss.

`deaths_suffered()` now returns a separate `deaths_lost` counter (incremented on every credit spent
at the cap check), so the round-50 reset does not read as 20 deaths. `deaths` remains the remaining
credits and stays the golden-visible field.

### 7.1 Round clock: the deliberate divergence from the oracle

| rule | map | Rust | oracle |
|---|---|---|---|
| non-boss rounds 1-49 | **35 s** (`integer Gv=35` :639, `TimerStart(Mk,Gv,false,vH)` :15423) | 35 | 32 |
| boss rounds <= 50 | 60 s (:15418) | 60 | 60 |
| rounds 50+ (non-boss) | 32 s (`set Gv=32` :19881, Lp>=3 only; easy/normal never play one) | 32 | 32 |

`EpisodeConfig::oracle_compat` is the explicit record of the divergence: the golden layer-3 replay
sets it (the fixture was generated by the oracle) and every other path leaves it false. The flag also
keeps the oracle's boss-timeout behaviour (`BOSS_TIMEOUT_DEFEAT = False`), because seed 503 of layer 3
really does time out on a boss (`golden.json` layer3 seed 503: `boss_timeout: true`).

Measured layer-3 diff with the **map** clock active (`oracle_compat = false`, all four repairs on):

| seed | actions got/want | round snapshots got/want |
|---|---|---|
| 500 | 51 / 55 | 25 / 27 |
| 501 | 73 / 75 | 36 / 37 |
| 502 | 59 / 51 | 29 / 25 |
| 503 | 55 / 63 | 27 / 31 |
| 504 | 59 / 55 | 29 / 27 |

Every seed diverges from snapshot 0 (round 2): the first extra 3 s already changes the round's kills,
gold and army, and from there the RNG stream itself moves. All five golden easy runs end by credit
exhaustion (`deaths_left: 0`) at rounds 28/38/26/32/28, so a small timing shift moves the losing round
in both directions. Seed 503 is the boss case: the golden lets a surviving boss through
(`boss_timeout: true`) and plays on to round 32; the map ends the run at that boss round.

A per-field expected-divergence list is not maintainable here (every field of every snapshot moves),
and regenerating `golden.json` from Rust would destroy the oracle record. The chosen record is the
config flag plus this table: layer 3 keeps its full field-level parity under the oracle clock, and the
map clock is pinned by `round_seconds_follow_the_map_timer_not_the_oracle` and
`oracle_compat_keeps_the_oracles_32_second_clock`.

### 7.2 `oracle_compat` containment

Every `EpisodeConfig` construction in the tree, and the flag it produces:

| construction | site | `oracle_compat` | used by |
|---|---|---|---|
| `impl Default for EpisodeConfig` | `episode.rs:2389-2411` | false | every `..Default::default()` literal |
| `EpisodeConfig::golden` | `episode.rs:2417-2437` | **true** | the layer-3 replay harness and core golden tests |
| `order_config` struct literal | `or-ordr-cli/src/main.rs:1291-1299` | false | `train`, `eval` and `episode` (the whole production funnel) |
| learn test literal | `or-ordr-learn/src/backend.rs:245-251` | false | tests |
| `lane::resolve_round` | `lane.rs:118-121` | golden, then forced **false** | legacy helper; borrows only golden's other settings |

The flag is `#[serde(skip)]`, so no serialised config, state snapshot or checkpoint can carry it
into a run: deserialising anything yields the map rules. Guards:

* `or-ordr-cli/src/main.rs:1926-1948` `production_paths_never_inherit_the_oracle_compat_rules`
  asserts `!order_config(d, 500).oracle_compat` and `round_seconds(1) == 35` for all six
  difficulties;
* `or-ordr-cli/src/main.rs:1950-1955` `the_golden_replay_keeps_the_oracle_rules` asserts the replay
  path keeps `oracle_compat` and 32 s;
* `episode.rs:4517` `oracle_compat_keeps_the_oracles_32_second_clock` pins the same split in core.

### 7.3 Post-repair 100-episode measurement (easy)

Command:

```
cargo run -p or-ordr-cli -- eval --difficulty easy --seed-start 500 --episodes 100 \
  --policy ../scratch/policy_bandit_easy.json --backend ordr \
  --out ../logs/eval_smoke_bandit_100_postrepair.jsonl
```

Policy provenance: trained with the CLI on the bandit backend (200 seeds x 3 passes, seeds
1000-1199). **The pre-repair run's checkpoint is not on disk**: the only v28 checkpoint in the tree
(`scratch/rust_policy.json`, 4 non-zero weights) does not reproduce `eval_smoke_bandit_100.jsonl`
under the oracle clock (rounds 3-6 instead of 13-26), so that run's policy is lost. The comparable
measurement is the same-policy A/B below.

| metric | post-repair (map clock) | same policy, oracle clock | stale pre-repair log |
|---|---|---|---|
| clears | 0/100 | 0/100 | 0/100 |
| mean rounds | 8.06 | 5.85 | 16.25 |
| mode `rounds_reached` | 6 (26 episodes) | 6 (34) | 13 (40) |
| episodes reaching round 20 | 0 | 0 | 17 |
| median `line_count` at death | 110 | 109 | 107 |
| episodes ending at a boss round | 0 | 0 | 1 (round 20, overflow) |

Post-repair `rounds_reached`: 3:2, 4:3, 5:14, 6:26, 7:16, 8:12, 9:5, 11:1, 12:3, 13:1, 14:9,
15:7, 18:1. `line_count` at death: min 100, q25 104, median 110, q75 115, max 119, mean 109.6.

Same-policy, same-seed comparison (100 seeds): the map clock survives **longer** in 65 episodes, the
oracle clock in 21, and 14 tie; mean rounds +2.21. The 3 extra seconds are a longer kill window after
the 17.5 s spawn budget, so more of each 35-unit wave dies before the next wave pushes the line into
the 100 cap. **The map clock is not the harsher rule in this simulator**; the boss-timeout loss is
harsher in principle but did not fire in 100 episodes (no episode ended at 10/20/30/40, and the one
episode that reached round 11 killed its round-10 boss). C and D do not apply to easy.

**0 boss-round deaths is not evidence that the rule does not work.** The boss rule is a *latent
hazard*: it only fires when an episode reaches a boss round with the boss still alive, and this
policy dies by round 6 and cannot build an army that survives to round 10 without killing the boss.
The rule is pinned end-to-end by `boss_surviving_its_round_ends_the_run` (a boss row still in the
line at round end -> `lost`; an empty line -> alive). Any future "0 boss deaths" in an eval log should
be read against the policy's reach, not as a dead code path.

**The durable fix for `oracle_compat` is `#[serde(skip)]`, not the assertion.** The flag cannot be
serialised, so no checkpoint, snapshot or future resume can carry it into a run; the CLI guard test
(`production_paths_never_inherit_the_oracle_compat_rules`) is the regression guard on top. A test can
be deleted by accident; a field that never round-trips cannot propagate.

## Appendix: cited map lines, re-read verbatim

```text
591: integer Xp=$270f
602: integer array wp
634: integer array iv
639: integer Gv=35
640: integer rv=0
4178: set rv=rv+1
5007: set Xp=$64
5019: set Xp=$64
5034: set Xp=80
5060: set Xp=70
5093: set Xp=70
5128: set Xp=70
66133: function qfo takes nothing returns nothing
66134: local integer Hfo=Dk
66191: elseif Hfo==41 then
66194: set Xp=55
66197: set Xp=50
66199: call MultiboardSetTitleText(No[Qp],"|cffffb0ff유닛 카운트 제한 : |cff00FF00"+(I2S(Xp)+" |cffffb0ff도달시 패배"))
84033: call TriggerAddCondition(bk,Condition(fpt))
19844: function M0o takes nothing returns nothing
19847: if Dk!=50 then
19851: if not gp then
19855: set lk=lk+1
19859: set wp[u0o]=0
24882: function Q0o takes nothing returns nothing
24883: set lk=lk-1
29277: function Xlo takes integer Rlo returns nothing
29283: set CO[Rlo]=false
29293: exitwhen v0o>=4
29300: if iv[v0o]>=Xp then
29316: set BP[dP]=wp[v0o]
29318: set wp[v0o]=wp[v0o]-1
29319: if wp[v0o]<=0 then
29320: call DisplayTextToForce(bj_FORCE_ALL_PLAYERS,GetPlayerName(Player(v0o))+"|r 님이 데스 카운트에 도달하여 |cffff0000패배|r하셨습니다.")
29321: call DisplayTimedTextToPlayer(Player(v0o),0.,0.,10.,"|cffa29091[패배]|r 자신의 라인 유닛이 |cff00ced1"+I2S(Xp)+"|r 에 도달하여 |cffff0000패배|r하셨습니다.")
29322: call Xlo(v0o)
29324: elseif iv[v0o]>=Xp-O0o then
29340: set Gm[rm]=Xp-iv[v0o]
29347: function U0o takes nothing returns nothing
29348: call n0o()
29349: call DisableTrigger(Rk)
31503: function Vfo takes nothing returns nothing
31505: if (ModuloInteger(Dk,10)==0 and Dk>0)or(ModuloInteger(Dk,5)==0 and Dk>50) then
31509: if Ct[afo]!=0 then
31510: call DisplayTimedTextToPlayer(Player(afo),0.,0.,10.,"|cffa29091[패배]|r 보스를 시간내에 잡지 못해 |cffff0000패배|r하셨습니다.")
31511: call Xlo(afo)
33776: function Ylo takes nothing returns nothing
33778: call Xlo(GetPlayerId(GetTriggerPlayer()))
38658: function d2F takes nothing returns nothing
38671: if Lp>=5 then
38676: call TimerStart(uY,240.,false,uCt)
52235: set Ct[m0o]=Ct[m0o]+1
58292: set Ct[K0o]=Ct[K0o]+1
74252: set Ct[plt]=Ct[plt]-1
85458: call TriggerRegisterPlayerUnitEvent(rF,Player(6),EVENT_PLAYER_UNIT_DEATH,null)
76598: function x7F takes nothing returns nothing
76603: set lk=lk+1
76606: call Xlo(s7F)
76609: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"|cffa29091[패배]|r 제한시간 내에 "+GetObjectName($6e303039)+" 격파에 실패했습니다")
81119: set uCt=function x7F
84031: call TriggerAddCondition(yk,Condition(dpt))
84032: call TriggerAddCondition(rF,Condition(qpt))
84036: call TriggerAddCondition(bk,Condition(Fvt))
84039: call TriggerAddCondition(WQ,Condition(jH))
16550: function J0o takes nothing returns nothing
16551: call TriggerAddAction(Rk,jH)
16553: call TriggerRegisterTimerEvent(Rk,.5,true)
52306: call TriggerEvaluate(WQ)
58329: call TriggerEvaluate(WQ)
69245: function s0o takes nothing returns nothing
69246: call EnableTrigger(Rk)
62253: elseif ffo==35 then
62254: if Lp==3 then
62255: if rv<=9 then
62266: elseif Lp==4 then
62267: if rv<=11 then
62278: elseif Lp==5 then
62279: if rv<=12 then
62290: elseif Lp==6 then
62291: if rv<=13 then
62293: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,99999.,"|cffa29091[패배]|r |cffff000035라운드|r까지 [|cffff00ff와노쿠니|r] 을(를) 파괴하지 못하셨습니다.")
22357: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"|cff04ffc4[알림]|r "+GetObjectName($6e303039)+" 가 등장했습니다. 제한시간 내에 격파하지 않으면 패배합니다.")
54088: call DisplayTimedTextToPlayer(Player(UiF),0.,0.,3.,"|cffffd700(!)|r |cffff0000데스 카운트에 도달합니다! "+I2S(BP[EiF])+"회 남음! 0이 될 경우 패배합니다!|r")
78441: call DisplayTimedTextToPlayer(GetOwningPlayer(LoadUnitHandle(KR,0,as*$1f4)),0.,0.,5.,"|cffff0000[알림]|r 데비백파이트에서 패배하여 동료를 빼앗깁니다.")
15418: call TimerStart(Mk,60.,false,vH)
15423: call TimerStart(Mk,Gv,false,vH)
19881: set Gv=32
19623: call DisplayTimedTextToPlayer(Player(ciF),0.,0.,3.,"|cffffd700(!)|r |cffff0000유닛 카운트가 위험합니다!|r 남은 유닛 카운트 : |cffff0000"+I2S(Gm[iiF])+"|r")
9992: set C0o=(Xp-iv[S0o])*10
62333: set ffo=(Xp-qp[t0o])*50
57267: set wp[Aoo]=20
```
