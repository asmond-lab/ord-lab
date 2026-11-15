# unit-count-0 in ORDR 2.331: what the map actually defines

Source: `waves/ordr-2331-rules/unpack/war3map-recovered.j`

- 3,127,135 bytes, 86,735 newlines (86,736 lines, last one empty), LF only.
- SHA256 `e0f193b1924d0f53e33bb4d2c1f64e76d1bb47fe23cd723d0eea7bb44a0cbbcb` (matches the `e0f193b1...` prefix in the brief).
- Every citation below was read back from the file; the appendix re-prints each cited line verbatim.

Only this script is used. No wiki, no other map version, no 2.322/2.323 code.

## 1. What the map calls a win

**The map never calls a Warcraft victory function.** `CustomVictoryDialogBJ`, `CustomVictoryBJ` and
`MeleeVictoryDialogBJ` have **zero** occurrences in the 86,736 lines. The only `Victory` tokens are
library code and one animation:

- :14581 `call SetUnitAnimation(LoadUnitHandle(KR,0,as*$1f4),"stand victory")`
- :86075 `set gg[GetHandleId(EVENT_GAME_VICTORY)]=OdF`, :86248 the same with
  `EVENT_PLAYER_VICTORY`, and :86290/:86463/:86528/:86701 the same pattern with `Zg`/`Xg` — the
  bundled blizzard.j condition-table helpers, not map win calls.

The map's clear is its own ending function `uBt` (:71640). It is bound as a **condition** of trigger
`FQ` and runs when `FQ` is evaluated:

```jass
78758: set FQ=CreateTrigger()
```

```jass
80800: set Jpt=function uBt
```

```jass
83976: call TriggerAddCondition(FQ,Condition(Jpt))
```

```jass
83990: call TriggerAddCondition(FQ,Condition(Zpt))
```

(`Zpt` is `k9o`, the save + clear-reward routine: :80812 `set Zpt=function k9o`, :56367.)

### 1.1 The win paths (three, one per difficulty band)

`o0o` (:62223) is the round-*end* phase. Its local `ffo` is the round that just finished:
:62224 `local integer ffo=Dk`. It runs from trigger `yk` (:80831 `set tvt=function o0o`, :84034
`call TriggerAddCondition(yk,Condition(tvt))`), which the 0.5 s round driver `H0o` evaluates on its
round-end branch (:14334 `call TriggerEvaluate(yk)`; `H0o` = `tw`, :79253, registered on a 0.5 s
repeating timer at :36587-:36588).

| difficulty | Lp | clear | lines |
|---|---|---|---|
| easy `쉬움` (:5006) | 1 | end of round 40, returns | :62303-:62309 |
| normal `보통` (:5018) | 2 | end of round 50, `not gp`, returns | :62319-:62325 |
| `어려움`/`지옥`/`신`/`악몽` (:5032/:5058/:5091/:5126) | 3-6 | end of round 65, 0.5 s timer `pH` | :62327-:62341 |

Easy:

```jass
62303: elseif ffo==40 then
62304: if Lp==1 then
62305: set lk=lk+1
62306: set Pp=true
62307: call TriggerEvaluate(FQ)
62308: return
62309: endif
```

Normal (`gp` is set true only for Lp>=3: :5033, :5059, :5092, :5127; Lp==1 already returned above,
so this branch is the Lp==2 clear):

```jass
62319: elseif ffo==50 then
62320: if not gp then
62321: set lk=lk+1
62322: set Pp=true
62323: call TriggerEvaluate(FQ)
62324: return
62325: endif
```

Lp>=3, including nightmare (`악몽`, :5126):

```jass
62327: if ffo==65 then
62328: set t0o=0
62329: loop
62330: exitwhen t0o>=4
62331: if CO[t0o]then
62332: set qp[t0o]=iv[t0o]
62333: set ffo=(Xp-qp[t0o])*50
62334: call DisplayTimedTextToPlayer(Player(t0o),0.,0.,10.,"|cffdc143c[클리어점수]|r 마지막 라운드 유닛 점수 : |cffffd700"+I2S(ffo)+"점|r")
62335: call MEt(t0o,ffo)
62336: endif
62337: set t0o=t0o+1
62338: endloop
62339: set Pp=true
62340: call TimerStart(KMo(0),.5,false,pH)
62341: endif
```

`pH` is `F0o`, and `F0o` is what evaluates `FQ` (i.e. prints the clear and pays the clear rewards):

```jass
11063: function F0o takes nothing returns nothing
11064: set lk=lk+1
11065: set Pp=true
11066: call TriggerEvaluate(FQ)
11067: endfunction
```

```jass
79518: set pH=function F0o
```

So **the win is purely round-count**: end of round 40 (easy), end of round 50 (normal), end of round 65
(Lp>=3). Nothing about lane units, bosses or line state gates it.

### 1.2 There is no boss-kill win condition

The round-35 checks are **defeat** gates, e.g. nightmare (:62290-:62301):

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
```

Killing the story boss early only avoids that defeat; it is not itself a win. The only wins are the
three round-count paths above.

### 1.3 Defeat is the opposite of unit count 0

```jass
29300: if iv[v0o]>=Xp then
```

```jass
29319: if wp[v0o]<=0 then
29320: call DisplayTextToForce(bj_FORCE_ALL_PLAYERS,GetPlayerName(Player(v0o))+"|r 님이 데스 카운트에 도달하여 |cffff0000패배|r하셨습니다.")
29321: call DisplayTimedTextToPlayer(Player(v0o),0.,0.,10.,"|cffa29091[패배]|r 자신의 라인 유닛이 |cff00ced1"+I2S(Xp)+"|r 에 도달하여 |cffff0000패배|r하셨습니다.")
```

`Xp` is the unit-count **limit** (`integer Xp=$270f` :591; set to 100/100/80/70/70/70 at
:5007/:5019/:5034/:5060/:5093/:5128; lowered to 55 (:66194, Lp5) and 50 (:66197, Lp6) at round 41).
Losing a life happens when the lane count **reaches** `Xp`; the multiboard says so:
:30551 `"|cffffb0ff유닛 카운트 제한 : "+(I2S(Xp)+" |cffffb0ff도달시 패배")`.

## 2. `qp`: declaration, every write, every read

```jass
610: integer array qp
```

The whole file contains only six `\bqp\b` tokens. Five are listed here; the sixth is the declaration.

| line | role | verbatim |
|---|---|---|
| :610 | declaration | `integer array qp` |
| :62332 | **the only write** | `set qp[t0o]=iv[t0o]` |
| :62333 | read: final score | `set ffo=(Xp-qp[t0o])*50` |
| :56385 | read: nightmare clear reward | `if Lp==6 and qp[O9o]==0 then` |
| :71648 | read: ending congratulation | `if CO[ZBt] and qp[ZBt]==0 and GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING and GetPlayerController(Player(ZBt))==MAP_CONTROL_USER then` |
| :72518 | read: end-of-game stats | `call DisplayTimedTextToPlayer(Player(x5o),0.,0.,15.,"◎ 최종 유닛 카운트 : \|cffFAED7D"+I2S(qp[x5o])+"\|r")` |

**The earlier lane's three hints are all correct**, with one correction of emphasis:

- :62327 `if ffo==65 then` — correct; it is the *guard* around the write.
- :62332 `set qp[t0o]=iv[t0o]` — correct; verified as the file's only `set qp[` (1 occurrence).
- :71648 — correct; it is the congratulation test, and :71649 is the congratulation message
  (`... 유닛 카운트 0 ... 을 달성하셨습니다!`).

**What it holds:** a per-player snapshot of `iv` — the number of live lane units — taken once, at the
end of round 65, and only for players still active (`CO[t0o]`). The map itself names it
`최종 유닛 카운트` ("final unit count") at :72518.

**When is it zero?** Only "accidentally" for anyone who did not pass through the :62327 block. It is
never explicitly set to 0; an integer array defaults to 0, and both easy (:62308) and normal (:62324)
`return` from `o0o` before reaching :62327. Therefore:

- easy and normal: `qp[player] == 0` for **every** player who ever finishes, no matter how many lane
  units were alive. The check at :71648 cannot distinguish anything there.
- Lp>=3: `qp == iv` at the end of round 65, so `qp == 0` really does mean "no lane unit alive at that
  moment".
- A player who died (Xlo :29277-:29285 sets `CO=false`) also keeps `qp == 0`, but :71648 excludes
  them with `CO[ZBt]`.

Note that the bonus berry is gated on nightmare only:

```jass
56385: if Lp==6 and qp[O9o]==0 then
56386: set gE[O9o]=gE[O9o]+1
56387: call DisplayTimedTextToPlayer(Player(O9o),0.,0.,10.,"|cff04ffc4[클리어 보상]|r 최종 유닛 카운트 0을 달성하여 |cff00d9ff1 베리|r 추가 획득!")
56388: endif
```

## 3. The map's line-unit counter (the simulator's `line_count`)

```jass
634: integer array iv
```

(`integer array Iv` at :616 is a *different*, case-sensitive variable — unit-upgrade levels, e.g.
:5062 `set Iv[0]=21`. Do not confuse them.)

### 3.1 Writes (all 8, exhaustive over `\biv\b`)

| line | write | meaning |
|---|---|---|
| :8596 | `set iv[mZo]=iv[mZo]+1` | named boss spawned via `YZo` (:8561), tagged :8593 |
| :52239 | `set iv[m0o]=iv[m0o]+1` | post-50 every-5th-round boss wave (:52230) |
| :52266 | `set iv[m0o]=iv[m0o]+1` | post-50 normal wave |
| :52279 | `set iv[m0o]=iv[m0o]+1` | post-50 enraged monster |
| :58296 | `set iv[K0o]=iv[K0o]+1` | pre-50 boss round (:58287) |
| :58318 | `set iv[K0o]=iv[K0o]+1` | pre-50 normal round |
| :36705 | `set iv[ZUt]=iv[ZUt]+uUt` | bulk add via `YUt` |
| :56067 | `set iv[Olt]=iv[Olt]+-1` | **a lane unit died** |

The death side identifies the owner through a hidden ability: every spawned lane unit gets
`$41393031` at level `playerId+1` (e.g. :52242 `call SetUnitAbilityLevel(r0o,$41393031,m0o+1)`);
the death handler reads it back:

```jass
56055: function jlt takes nothing returns nothing
56056: local integer Olt=GetUnitAbilityLevel(GetTriggerUnit(),$41393031)
56057: if IsUnitInGroup(GetTriggerUnit(),cp) then
56058: return
56059: endif
56060: if Olt==0 then
56061: return
56062: endif
56063: set Olt=Olt-1
56064: if not CO[Olt]then
56065: return
56066: endif
56067: set iv[Olt]=iv[Olt]+-1
56068: call TriggerEvaluate(xQ)
56069: endfunction
```

So `iv[player]` = **number of live hostile lane units on that player's lane**. It is not a spawn
counter: the spawn budget is a different variable — `Tk` for rounds 1-50 (:28070 `set Tk=1` on boss
rounds, :28078 `set Tk=35` otherwise, decremented at :58286, round released at :58279-:58281) and `uk`
for rounds 51+ (:18899 `set uk=35`, decremented at :52229, round released at :52218-:52220). **A round
ends when its spawn budget is spent, not when the lane is empty** — which is exactly why a clear can
happen with lane units still alive.

### 3.2 Reads

| line | use |
|---|---|
| :29300 | defeat: `if iv[v0o]>=Xp then` |
| :29324 | warning: `elseif iv[v0o]>=Xp-O0o then` |
| :29340 | `set Gm[rm]=Xp-iv[v0o]` — the "remaining unit count" |
| :9992 | `set C0o=(Xp-iv[S0o])*10` — the round unit score |
| :62332 | `set qp[t0o]=iv[t0o]` — the final snapshot |

The map's own vocabulary confirms the direction of the scale: `Xp - iv` is printed as
`남은 유닛 카운트` ("remaining unit count", :19623), and `iv` is printed as `최종 유닛 카운트`
("final unit count", :72518). The score is `(Xp - iv) * 10` per round (:9992) and `(Xp - qp) * 50`
for the last round (:62333): **fewer live lane units scores higher, and 0 is the maximum**.

### 3.3 Is there a map-defined "line count 0" distinct from "won"?

**Yes, and it is not a win condition.** The map uses `iv == 0` (as `qp == 0`) as an achievement,
a score input and a nightmare-only bonus berry (:71648-:71649, :56387, :72518), never as something the
clear requires. Section 1 shows the clear is decided by `ffo` (the round number) alone.

## 4. The decisive comparison

| situation | map's own outcome | strict `win && line==0` | literal `win && qp==0` |
|---|---|---|---|
| reached the clear round with line units alive | **WIN.** Easy: :62303-:62308 clears and returns with `iv` untouched. Lp>=3: :62339-:62340 sets `Pp=true` and starts `pH` unconditionally, then :71644 prints the clear. The unit-count-0 line at :71648 is skipped because `qp==iv>0`. | false | **true on easy/normal** (`qp` never written, still 0: :62308/:62324 return first) — a false positive; false on Lp>=3 (`qp=iv>0`) |
| killed the final boss with line units alive | **WIN.** There is no boss-kill win condition at all; the round-35 island check is a defeat gate only (:62290-:62301). The clear is the round count (:62327-:62341). | false | false on Lp>=3; **true on easy/normal** for the same vacuity |
| cleared the lane entirely (`iv==0` at the clear) | **WIN + achievement.** :71649 congratulates "유닛 카운트 0"; :56385-:56387 pays +1 berry on nightmare; :62333 pays the maximum score. | true | true on Lp>=3; on easy/normal also true, but only vacuously |
| lost (unit count at 0) | **Not a loss — 0 is the best value.** Loss is `iv>=Xp` (:29300, :29321) or the lives counter hitting 0 (:29319); a lost player leaves the game (:29277-:29285) and never gets the clear text. | false | false |

The discriminating row is the first one: **the map grants victory with lane units still alive**, so
`line_count == 0` is *not* part of winning. It is the separate achievement the phrase
"유닛 카운트 0" names — which is exactly what the requirement clause says "unit-count-0 means".

## 5. Verdict

**Strict is correct. Literal-`qp` is not a definition of the phrase; it reproduces a sampling bug.
Live is equivalent to strict.**

Evidence, in the map's own words:

```jass
71640: function uBt takes nothing returns nothing
71641: local integer ZBt=0
71642: call TimerDialogSetTitle(ek,"|cffFF0000 엔딩 : 게임 종료|r")
71643: call TimerDialogDisplay(ek,true)
71644: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"\n|cff6B66FF원피스랜덤디펜스|r를 클리어하셨습니다.\n플레이 해주셔서 감사합니다.\n공식 커뮤니티 : ORDR.PE.KR\n")
71645: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|cffff5a5a♪|cfff75a5e |cfff25462O|cffec4f67U|cffe54b6bT|cffdf4970R|cffd84474O |cffd24078:|cffcb3e7d: |cffc53a81T|cffbe3686o |cffb8338aT|cffb12f8dh|cffab2c93e |cffa42898G|cff9e249cr|cff971fa1a|cff911ba5n|cff8a17dad |cff8413del|cff7d0fb3i|cff770bb7n|cff7007bce|r")
71646: loop
71647: exitwhen ZBt>=4
71648: if CO[ZBt] and qp[ZBt]==0 and GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING and GetPlayerController(Player(ZBt))==MAP_CONTROL_USER then
71649: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"|cffff8200★|r |cff04ffc4축하합니다.|r "+GetPlayerName(Player(ZBt))+" |cff04ffc4님이|r |cffff0000유닛 카운트 0|r |cff04ffc4을 달성하셨습니다!|r\n")
```

```jass
72518: call DisplayTimedTextToPlayer(Player(x5o),0.,0.,15.,"◎ 최종 유닛 카운트 : |cffFAED7D"+I2S(qp[x5o])+"|r")
```

```jass
56385: if Lp==6 and qp[O9o]==0 then
56386: set gE[O9o]=gE[O9o]+1
56387: call DisplayTimedTextToPlayer(Player(O9o),0.,0.,10.,"|cff04ffc4[클리어 보상]|r 최종 유닛 카운트 0을 달성하여 |cff00d9ff1 베리|r 추가 획득!")
```

```jass
62327: if ffo==65 then
62328: set t0o=0
62329: loop
62330: exitwhen t0o>=4
62331: if CO[t0o]then
62332: set qp[t0o]=iv[t0o]
62333: set ffo=(Xp-qp[t0o])*50
```

What these say, taken together:

1. The win is granted by round count (:62303, :62319, :62327-:62340) and printed by `uBt` (:71644).
   No lane-unit condition appears anywhere on that path.
2. "유닛 카운트 0" (`:71649`, `:56387`, `:72518`) is what the map calls a clear with the
   **final unit count** — `iv`, live lane units — equal to 0. The map's own realisation of that value
   is `qp = iv` (:62332), i.e. exactly `win && line_count == 0`.
3. `qp` is only sampled on the Lp>=3 path, at the end of round 65. Easy and normal return from
   `o0o` at :62308 / :62324 before the snapshot, so their `qp` is the array default 0 for every
   winner. Any rule of the shape `win && qp == 0` therefore degenerates to the plain clear rate on
   easy and normal, and cannot be what the requirement measures there. The map's own reward code
   agrees that the achievement is a nightmare phenomenon: `:56385 if Lp==6 and qp[O9o]==0 then`.
4. `live` (`!lost && r >= end_round && line == 0`) is not a third reading: the map's win *is*
   "reached the clear round", and the repository defines `win` as `(not lost) and r >= end_round`
   (`ordr/env.py:2542`), so `live` and `strict` are the same predicate. Keep `win && len(line)==0`
   as the single definition and let the caller pass the round-based `win`.

**The function the code should use (unchanged from strict):**

```rust
pub fn unit_count_zero(win: bool, line_count: usize) -> bool {
    win && line_count == 0
}
```

Keep `unit_count_zero_map` only as a documented bug reproduction: it is true for *every* easy and
normal winner, so it must never feed the gate or the eval log's `unit_count_zero` column.

## 6. UNKNOWN

1. **Whether the map's author intended "unit count 0" to be checkable on easy/normal.** The script
   cannot say: the achievement test exists (:71648) but the snapshot that feeds it is unreachable there
   (:62308, :62324 return first). What would settle it: a designer note, or a version of this map whose
   snapshot round tracks each difficulty's clear round. Out of scope here.
2. **The 0.5 s gap between the snapshot and the clear.** :62340 starts `pH` with a 0.5 s one-shot
   timer, so `qp` is the count at the end of round 65 while the clear text fires 0.5 s later (:11063-
   :11067). A lane unit dying inside that window makes the map's own check one unit stale. Whether the
   map author cared is UNKNOWN; strict measures at the clear instead, which is the cleaner reading.
3. **Whether `TriggerEvaluate(FQ)` executes `uBt`'s body.** `FQ`'s "conditions" are void functions
   used for their side effects (:80800, :80812, :83976, :83990), a pattern this script uses everywhere
   (e.g. :8597 `call TriggerEvaluate(xQ)` right after `iv` changes). The script does not encode the
   engine's void-condition semantics, so this cannot be proven from the text alone. It does not change
   the verdict: the same evaluation path is what prints the clear message and pays the clear rewards.
4. **`rv`'s exact meaning** (the counter compared at :62255, :62267, :62279, :62291). It is a story
   destruction counter incremented at 14 sites (:4178, :7518, :28094, :29454, :31776, :31807, :33487,
   :34059, :34075, :49825, :51212, :55377, :61322, :74390), but the script never names it. It only
   gates defeat, never the win, so it does not change the verdict. Settling it needs the object/quest
   data for the story zones.

## Appendix: cited lines, re-read verbatim

```text
591: integer Xp=$270f
610: integer array qp
616: integer array Iv
4178: set rv=rv+1
5006: set mp="|cff00bfff쉬움|r"
5007: set Xp=$64
5018: set mp="|cffee82ee보통|r"
5019: set Xp=$64
5032: set mp="|cffff0000어려움|r"
5033: set gp=true
5034: set Xp=80
5058: set mp="|cff9400d3지옥|r"
5059: set gp=true
5060: set Xp=70
5062: set Iv[0]=21
5091: set mp="|cffffd700신|r"
5092: set gp=true
5093: set Xp=70
5126: set mp="|c00cc3337악몽|r"
5127: set gp=true
5128: set Xp=70
7518: set rv=rv+1
8593: call SetUnitAbilityLevel(gZo,$41393031,mZo+1)
8596: set iv[mZo]=iv[mZo]+1
8597: call TriggerEvaluate(xQ)
9992: set C0o=(Xp-iv[S0o])*10
11063: function F0o takes nothing returns nothing
11067: endfunction
14334: call TriggerEvaluate(yk)
14581: call SetUnitAnimation(LoadUnitHandle(KR,0,as*$1f4),"stand victory")
18899: set uk=35
19623: call DisplayTimedTextToPlayer(Player(ciF),0.,0.,3.,"|cffffd700(!)|r |cffff0000유닛 카운트가 위험합니다!|r 남은 유닛 카운트 : |cffff0000"+I2S(Gm[iiF])+"|r")
28070: set Tk=1
28078: set Tk=35
28094: set rv=rv+1
29277: function Xlo takes integer Rlo returns nothing
29278: if not CO[Rlo]then
29279: return
29280: else
29281: call VUF(Rlo)
29282: call BUF(Rlo)
29283: set CO[Rlo]=false
29284: endif
29285: call qeo(Player(Rlo))
29300: if iv[v0o]>=Xp then
29319: if wp[v0o]<=0 then
29321: call DisplayTimedTextToPlayer(Player(v0o),0.,0.,10.,"|cffa29091[패배]|r 자신의 라인 유닛이 |cff00ced1"+I2S(Xp)+"|r 에 도달하여 |cffff0000패배|r하셨습니다.")
29324: elseif iv[v0o]>=Xp-O0o then
29340: set Gm[rm]=Xp-iv[v0o]
29454: set rv=rv+1
30551: call MultiboardSetTitleText(No[Qp],"|cffffb0ff유닛 카운트 제한 : |cff00FF00"+(I2S(Xp)+" |cffffb0ff도달시 패배"))
31776: set rv=rv+1
31807: set rv=rv+1
33487: set rv=rv+1
34059: set rv=rv+1
34075: set rv=rv+1
36587: call TriggerAddAction(e9o,tw)
36588: call TriggerRegisterTimerEvent(e9o,.5,true)
36705: set iv[ZUt]=iv[ZUt]+uUt
49825: set rv=rv+1
51212: set rv=rv+1
52218: if uk==0 then
52219: call PauseTimer(Yk)
52220: set lk=lk-1
52229: set uk=uk-1
52239: set iv[m0o]=iv[m0o]+1
52242: call SetUnitAbilityLevel(r0o,$41393031,m0o+1)
52266: set iv[m0o]=iv[m0o]+1
52279: set iv[m0o]=iv[m0o]+1
55377: set rv=rv+1
56067: set iv[Olt]=iv[Olt]+-1
56367: function k9o takes nothing returns nothing
56385: if Lp==6 and qp[O9o]==0 then
56386: set gE[O9o]=gE[O9o]+1
56387: call DisplayTimedTextToPlayer(Player(O9o),0.,0.,10.,"|cff04ffc4[클리어 보상]|r 최종 유닛 카운트 0을 달성하여 |cff00d9ff1 베리|r 추가 획득!")
58279: if Tk==0 then
58280: call PauseTimer(Kk)
58281: set lk=lk-1
58286: set Tk=Tk-1
58296: set iv[K0o]=iv[K0o]+1
58318: set iv[K0o]=iv[K0o]+1
61322: set rv=rv+1
62223: function o0o takes nothing returns nothing
62224: local integer ffo=Dk
62255: if rv<=9 then
62267: if rv<=11 then
62279: if rv<=12 then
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
62303: elseif ffo==40 then
62304: if Lp==1 then
62305: set lk=lk+1
62306: set Pp=true
62307: call TriggerEvaluate(FQ)
62308: return
62309: endif
62319: elseif ffo==50 then
62320: if not gp then
62321: set lk=lk+1
62322: set Pp=true
62323: call TriggerEvaluate(FQ)
62324: return
62325: endif
62327: if ffo==65 then
62328: set t0o=0
62329: loop
62330: exitwhen t0o>=4
62331: if CO[t0o]then
62332: set qp[t0o]=iv[t0o]
62333: set ffo=(Xp-qp[t0o])*50
62334: call DisplayTimedTextToPlayer(Player(t0o),0.,0.,10.,"|cffdc143c[클리어점수]|r 마지막 라운드 유닛 점수 : |cffffd700"+I2S(ffo)+"점|r")
62335: call MEt(t0o,ffo)
62336: endif
62337: set t0o=t0o+1
62338: endloop
62339: set Pp=true
62340: call TimerStart(KMo(0),.5,false,pH)
62341: endif
66194: set Xp=55
66197: set Xp=50
71640: function uBt takes nothing returns nothing
71644: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"\n|cff6B66FF원피스랜덤디펜스|r를 클리어하셨습니다.\n플레이 해주셔서 감사합니다.\n공식 커뮤니티 : ORDR.PE.KR\n")
71648: if CO[ZBt] and qp[ZBt]==0 and GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING and GetPlayerController(Player(ZBt))==MAP_CONTROL_USER then
71649: call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,9999.,"|cffff8200★|r |cff04ffc4축하합니다.|r "+GetPlayerName(Player(ZBt))+" |cff04ffc4님이|r |cffff0000유닛 카운트 0|r |cff04ffc4을 달성하셨습니다!|r\n")
72518: call DisplayTimedTextToPlayer(Player(x5o),0.,0.,15.,"◎ 최종 유닛 카운트 : |cffFAED7D"+I2S(qp[x5o])+"|r")
74390: set rv=rv+1
79253: set tw=function H0o
80800: set Jpt=function uBt
80812: set Zpt=function k9o
80831: set tvt=function o0o
83976: call TriggerAddCondition(FQ,Condition(Jpt))
83990: call TriggerAddCondition(FQ,Condition(Zpt))
84034: call TriggerAddCondition(yk,Condition(tvt))
86075: set gg[GetHandleId(EVENT_GAME_VICTORY)]=OdF
86248: set gg[GetHandleId(EVENT_PLAYER_VICTORY)]=OdF
86290: set Zg[GetHandleId(EVENT_GAME_VICTORY)]=kdF
86463: set Zg[GetHandleId(EVENT_PLAYER_VICTORY)]=kdF
86528: set Xg[GetHandleId(EVENT_GAME_VICTORY)]=pdF
86701: set Xg[GetHandleId(EVENT_PLAYER_VICTORY)]=pdF
```
