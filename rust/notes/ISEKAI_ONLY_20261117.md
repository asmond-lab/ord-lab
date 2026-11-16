# The 이세계·악몽 (`isekai_only`) residuals, re-read against the code (2026-11-17)

Scope: the four families whose only block was an `isekai-only` residual — `buy_h0aw`, `fuse`,
`navi:PPo:1`, `navi:PPo:2` (`audit.rs` `ISEKAI_ONLY_GAPS` before this pass). Each residual was
re-read against `waves/ordr-2331-rules/unpack/` and against the port. Three families moved to
`Full` and one to `EngineApprox`; the gate still refuses the three real walls (`advance`,
`story_portal`, `trait`) and the compat-scoped `navi:UPo:1`, so this batch does **not** open
악몽(이세계) training and does not claim to.

## 1. What moved

| family | was | is | what changed |
|---|---|---|---|
| `buy_h0aw` | Partial, residual = the `A0YZ` cast handler | **Full** | the handler is `RCF` :25858-:25895 and it is modelled as `isekai_reroll:<uid>` (in the `reroll` family) |
| `fuse` | Partial, residuals = `RDUN x14`, `PICK x6` | **EngineApprox** | `PICK` is modelled on `A800`; the 14 `RDUN` rows can never be evaluated, so they are not a gap; only the engine cast timeline `fuse_recipe` carries is left |
| `navi:PPo:1` | Partial, residual = `dx Hx/IUt/wnF` | **Full** | `Hx = 2Hx + iE` is modelled without a false saturation, and `IUt`'s 카지노 `+1` is modelled at all eight sites |
| `navi:PPo:2` | Partial, residual = `RCF` token waiver + `wnF` Bx | **Full** | the waiver is inside the modelled `RCF`; `Bx` was already `isekai_bx` |

`reroll` (already `EngineApprox`) now names both 리롤 casts: `A0YE` (희귀) and `A0YZ` (이세계).

## 2. `buy_h0aw` — the `A0YZ` reroll

The residual said `Kdt(12,$4130595a,TWt) :83557` was unmodelled. `:83557` binds `A0YZ` to `TWt`,
and `:80715` (`set TWt=function RCF`) makes `RCF` :25858-:25895 the handler. Its body, in order:

1. `if pv[hCF]!=2 then set GCF=true` (:25869-:25871) — 리스크헷지 waives the 행운의 토큰:
   `n.e.`, the same waiver `navi:PPo:2` carried.
2. `GroupEnumUnitsOfPlayer(cO[JCF],Player(hCF),Filter(Zd))` + `Pbo` (:25873-:25875) — the token
   count is the player's living `h06G` (`ZCF` :34127-:34134 tests the raw and `GetWidgetLife>.405`).
   Zero is the error branch (`필요 개수 : 1개`, `stop` :25877-:25880).
3. `tso(ebo(JCF))` + `D6F(JCF)` (:25881-:25882) — one random token is killed (`tso` :5239 is
   `ShowUnit(false)`+`KillUnit`).
4. the caster itself is consumed (:25884-:25886).
5. `loop set JCF=Mto(0,13) exitwhen wv[JCF]!=PCF` (:25887-:25890) then `CreateUnit` +
   `holdposition` (:25891-:25893). The result gets **no** `A0YZ`, so one grant is one reroll.

`A0YZ` reaches a unit from exactly two places, both modelled: `wnF` success (:75155,
`env::isekai_gamble`) and the 환전소 draw `sco` :69848 (`env::exchange`, which also pays the token
these rerolls spend). The port is `env::isekai_reroll` behind `isekai_reroll:<uid>`, offered in the
mask while a carrier is owned and `pv==2` or a token exists.

The purchase half needed no code: `war3map.w3u H0AW` is `ugol=3500`, `ulum=5`, `ureq=R00P`,
`usma=16`, `usrg=3600`. The 3600 s replenish is out of reach of a run by the same arithmetic the
`h0AX` row records (41 rounds x 30 s), and 16 is the replenish ceiling.

## 3. `navi:PPo:1` / `navi:PPo:2` — the ticket counter

`Hx` is written in four places: `IUt` (:4649), the 카지노 branch (:5594), the purchase (:75132) and
the shop refresh (:19765). `IUt` is the grant helper, and its first statement is the 카지노 bonus:

```text
function IUt takes integer FUt,integer QUt returns nothing
if pv[FUt]==1 then
set QUt=QUt+1
endif
set Hx[FUt]=Hx[FUt]+QUt
call AddUnitToStock(Vs[FUt],$48304157,Hx[FUt],16)
endfunction
```

The port had `IUt` at all eight call sites (six story bodies `I4F`/`gtQ`/`Z4F`/`W2F`/`EoQ`/`r8F`,
two hidden rewards `C5o` :7718 / `fwt` :52191) but **not** the `+1`, so a 카지노 run was short one
ticket per grant. That is what `EpisodeState::grant_h0aw_tickets` fixes; the story table, `creep3`
and `seaking` now all route through it.

The saturation is the second half. `AddUnitToStock`'s third argument is `currentStock`, and the
registered reading of the native (see the Step47 record in `docs/engine-external-evidence.md`) is
that the argument is applied as given; the 16 is `stockMax`, which `war3map.w3u H0AW usma=16` states
independently. So `Hx` is not clamped: a 카지노 double, or a grant that lands while `Hx` is above 16,
keeps counting. The earlier code saturated at 16 in three places (`story.pay_story_reward`,
`creep3`, `seaking`, and `PPo:1`), and the old scenario test pinned that reading — both are
corrected, with `story_rewards::the_h0aw_ticket_counter_is_the_shop_stock_not_a_saturated_one` and
`episode::tests::every_isekai_ticket_grant_carries_the_casino_bonus` pinning the new one.

`navi:PPo:2`'s two items needed no new code: the waiver lives inside `RCF`, and `Bx` is
`EpisodeState::isekai_bx` (`wnF` :75134-:75136 raises the threshold, :75147-:75148 adds 15, and the
`h06D` failure arm pays the extra token under `pv==2`).

## 4. `fuse` — PICK is modelled, RDUN cannot run

`PICK` (6 recipes) is `Zxo` :34938-:34948, and every one of the six rows carries
`sk=$41383030` = `A800`, whose `war3map.w3a` `acat` reads "이세계 도박시 |cffff000015% 확률|r로
획득" — the tag of an 이세계 draw unit. `A801` is the 희귀위습 tag and belongs to the nine `SPEC`
rows, so the two must not be swapped. The port enforces the check
(`env::pick_recipes_refuse_without_an_owned_a800_target`) and the six abilities ride on six of the
14 `A800` carriers (`h06T`, `h073`, `h071`, `h06X`, `h09K`, `h06U`).

`RDUN` (14 recipes, `IS01`..`IS14`) is not a modelling gap at all. A recipe is evaluated only by
`l0t` :4332-:4355, which calls `OBo`/`SBo`/`iBo` on the key it reads from `pI`; `pI` is written at
112 sites — 30 `GetSpellAbilityId()` and 82 literals — and `IS01`..`IS14` are neither a `w3a`
ability nor a literal. The map also registers no `tk` trigger for `RDUN`, so even a direct call would
pass its check for free (`TriggerEvaluate(null)`), and its only other appearance is the recipe-board
tooltip at :63699. Their results are exactly the 14 `A800` units the `PICK` rows consume, which is
what made them look reachable. `fusion::rdun_recipes_are_board_rows_nothing_can_evaluate` pins the
whole argument, so `usable()` excludes them because they cannot be cast, not because the port gave
up on them.

## 5. Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 378 passed, 0 failed, 19 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 297 passed, 0 failed |
| `cargo test -p or-ordr-core --test citation_parity` / `--test berserk_spawn_pins` | 4 / 4 passed |
| `cargo test -p or-ordr-learn` | 155 + 9 + 26 + 14 passed, 1 ignored |
| `cargo check --workspace` | clean (one pre-existing `proc_amount` dead-code warning) |

The gate after this batch: `Mode::Off` gaps are unchanged (`advance`, `story_portal`, `trait`), and
`Mode::Isekai` adds only `navi:UPo:1` (compat-scoped). The census moves from 35/10/18/2 to
38/6/19/2 (Full/Partial/EngineApprox/Alias).
