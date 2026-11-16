# The three open gate families, re-read against the code (2026-11-17)

Scope: `advance`, `story_portal`, `trait` — the three families `require_eval_ready` refuses at every
difficulty with 이세계 off (`audit::fidelity_gate_tests::EXPECTED_OFF_GAPS`). This pass is a
residual-by-residual re-read against the code and the map, plus the two pieces of number-carrying
work the re-read found the port getting wrong. **The gate still refuses on the same three
families**; what changed is what each family's residual now says, and two arithmetic defects that
were inside those residuals.

## 1. What this batch changed

| change | family | what it moves |
|---|---|---|
| `EpisodeState::make_unit` resolves an absent `ua1b`/`ua1r`/`ua1d`/`ua1s`/`ua1c` through the unit's `w3u` parent for the autonomous profile (`WeaponPolicy::ParentChain`), compat keeps the sentinels | `advance` | `h011` fights at 400 damage / 400 range (it could not hit anything at range 0 before); `h05P` 16 damage / 400 range; 173 rows that omit `ua1c` take the parent's `cool1` |
| a proc/rider reduces with the run's `DefenseArmor` constant (`proc_amount_with`), the map's 0.02 in a policy run, the stock 0.06 in compat | `advance` | every proc and rider on every lane/story hit: a 40-armour row takes `1-0.02*40/1.8 = 0.556` of the proc instead of `1-0.06*40/3.4 = 0.294` |
| `cO[gv[p]]` membership pinned to `xWo`'s own test instead of being listed as an approximation | `advance` | no numbers; the residual drops |
| the `GetHeroStatBJ` item re-read: it is a Blizzard.j function, not a missing native | `advance` | no numbers; the residual folds into the bodies the other two families count |
| the `trait` and `story_portal` censuses re-measured and the 59 stopping handlers grouped | `trait`, `story_portal` | no numbers; the wall is named |

## 2. `advance`

### 2.1 The weapon block (was "KNOWN w3u data defect")

`war3map.w3u` is a modification table, so an absent `ua1b`/`ua1r` means "not overridden". Step43
recorded the map's two offenders as sentinels because it believed the base SLK was unavailable:

* `h011` (parent `hrif`, recipe `A01P`): `ua1b` 400, `ua1c` 0.55, **no `ua1r`**;
* `h05P` (parent `hrif`): neither field.

`unit::BASE_WEAPON_ROWS` already holds the 16 base rows from the installed 3.0.1.24371 CASC
(`Units/UnitWeapons.slk`, base → `_Balance/Custom_V0` → `_Balance/Custom_V1`, later layer wins;
`hrif` = damage 16, `cool1` 1.5, dice 2, sides 4, `rangeN1` 400, acquire 600), and `UnitBuilder`
already resolves through them — but `MapData::make_attacker` hard-wired `PythonCompat`, so the live
simulator never used it. This batch adds `MapData::make_attacker_with(raw, policy)` and makes
`EpisodeState::make_unit` choose by profile.

Measured on the real table (`unit::tests::the_real_table_resolves_every_weapon_field_through_its_parent`):
1,408 `w3u` rows → 358 resolve both fields from the map, 197 from an armed parent, 853 have a
weaponless parent, **0 sentinels**. Under the parent chain 555 rows are armed and none has a 0
range (under the sentinels the 173 `ua1c`-less rows also read a 1.0 cooldown and every `ua1r`-less
row read 0).

`compat` is untouched: `episode::tests::the_unit_weapon_fields_follow_the_profile` pins both
readings for `h011`/`h05P` and `unit::tests::python_compat_reproduces_the_oracle_sentinels` pins the
compat sentinels.

### 2.2 The proc armour constant

`proc_amount` reduced with `episode::armor_multiplier` — the stock `k = 0.06` curve — while the
direct lane and story hits reduced with the map's `war3mapMisc.txt` `DefenseArmor` (0.02). The
armour rule is one rule whatever deals the damage, so a policy run now uses the map's constant
(`proc_amount_with`, `proc_combat_damage(..., k)`), and `compat` keeps 0.06 so the golden replay is
bit-identical. Pinned by `episode::tests::a_proc_reduces_with_the_profiles_armor_constant`.

This is a *number* change on every proc/rider hit in a policy run — the opposite direction of the
weapon block: procs hit harder than the port said (less armour cut). Both were the port's own
reading, not the map's.

### 2.3 Items that closed

* **`cO[gv[p]]` membership.** `xWo` (:77014-:77022) adds a unit when
  `GetUnitAbilityLevel(u,$4130374f)>0 and IsUnitType(u,UNIT_TYPE_HERO)` — `A07O` **and** a hero —
  and the only other writes to `cO` in the 86,735-line script are four re-create `GroupAddUnit`s
  (:13153, :37955, :53973, :76880). `EpisodeState::hero_xp_group` applies exactly that. Pinned by
  `episode::tests::the_hero_group_is_xwos_a07o_hero_rule_plus_the_recreate_adds` (an `A07O` hero is
  in; a hero without `A07O` is out; a re-create add brings one back in; a non-hero with `A07O` is
  out). The hero test inside `xWo` is the CASC-verified `upro` proxy the `navi:gPo:1` entry records.
* **The `GetHeroStatBJ` formulas.** `GetHeroStatBJ` is not a native the port lacks: it is a
  Blizzard.j function (`vendor/Blizzard.j` :6931-:6941) over `GetHeroStr/Agi/Int`, which the layer
  answers. 43 script functions read it at 60 sites (6 are the re-create copies the port models).
  The other sites are outside the dispatch set only because their bodies are, so the item was
  double-counting the `trait`/`story_portal` wall and is folded into it.

### 2.4 What still blocks `advance`

1. XP sources the port does not run: `QhF` :25281-:25336 (`WJ[p]+2`, which raises `h0o` :53501's
   per-kill group XP from 1 to 3), `Mgo` :20712-:20723 (`ForGroup(cO,dl)`, +250), the `Teo` copy
   :28832-:28835, `Cqt` :8764-:8785 (`AA+1`, which scales `CQF`'s `270*AA` payout).
2. Proc/rider damage carries no attack-type × defence-type factor even where its call site names
   one; a proc row whose call site states no damage type keeps the fail-closed armour reduction;
   the hidden-target raid still uses the stock 0.06 curve and no typing; and the raid's air DPS
   comes from `episode::unit_dps`, which still reads the compat sentinel for a row that leaves
   `ua1b`/`ua1r` to its parent (the lane bodies the same unit would attack with now read the parent
   chain, so a raid projection and a lane hit can disagree on such a unit - the next batch should
   thread the policy through `unit_dps`).
3. 46 of the 70 `H`-rows carry no `ustr`/`uagi`/`uint` over a non-hero parent (`hrif`/`hfoo`), so
   they start at 0/0/0 with no primary: that is what the base row's `-` hero columns say, but no
   registered source states it for a non-hero parent.
4. The two acquisition residuals (engine runtime, already registered as engine-approximate
   evidence; they only stop blocking once no map-data residual is left).

## 3. `story_portal`

The Def5 residual is unchanged in kind: an `Aegr` `Def5` multiplier on the stage is only exercised
by a *spell*-typed source, and the only such sources today are the on-attack handlers that dispatch
(55 → 213 of 272 over checkpoints 18-40, `spell::SAMPLED_CLEAN`) plus `attacker_skill`'s proc. The
army bodies' own engine damage abilities (bases `Apxf`, `Aroc`, `AHbh`, `Aspo`, `Aliq`, `AIfb`,
`Atdg`, `ACbz`, `ACfb`, `AEfk`, `AHtc`, `AHtb`, `AOws`, `AOeq`, `ANcs`, `Afod`) are the other half
and none is modelled.

The engine-pathfinding residual is unchanged and is engine runtime: it can move to the registered
`war3map.wpm` evidence only once the family has no map-data residual left.

## 4. `trait`

The A04M wall is now named: the writers are reached from `hft` :6134-:6137 —
`GroupEnumUnitsInRangeOfLoc(cO[lane], loc, radius, filter)` + `ForGroup(cO[lane], code)` over the
player's **hero group**, and `cO` inside the VM is the script's own group, filled only by `xWo`
(a unit-enters-region event the port does not dispatch) and the four re-create adds. So even where
a handler dispatches, a mass `A04M` write is not modelled: the group it walks is empty in the port.
The writer bodies' handlers are among the 59 that stop (e.g. `h05B` `CTt` :8403 at
`UnitAddAbility A0CA on a dummy`, `h0AI` `pSo` :64252 at `IssueTargetOrder acidbomb`).

**The `cO` seeding is the next tractable piece for this family**: the episode knows which army
bodies are heroes, so the host can present them as the members of `cO[lane]` before a dispatch and
the `hft` walk becomes real. That is a world-snapshot change (handle per body, membership by the
`xWo` rule), and it has to come with the A04M level landing on those bodies — a checkpoint of its
own.

## 5. The 59 stopping handlers (census, 2026-11-17)

`cargo test -p or-ordr-core --lib spell_cp40_report -- --ignored --nocapture` with
`CP40_SHORT_ONLY=1`: 59 handlers, 213 clean, nothing dropped.

| group | handlers | keys |
|---|---:|---|
| a dummy whose payload is its own auto-attack | 19 | 22 types: `h076`-`h079`, `h056`, `h05D`, `h05J`, `h06N`, `h06O`, `h07F`, `h07G`, `h085`, `h086`, `h088`, `h08H`, `h0A9`, `h0BH`, `h0CD`, `h0CG`, `h0CP`, `h04O`, `e01C` |
| `UnitAddAbility A0xx on a dummy` | 10 | `A0CA`, `A0QD`, `A0SL`, `A086`, `A08O`, `A03O`, `A0SG`, `A10X` |
| an order whose payload is unmodelled | 24 | `purge` 5, `fanofknives` 3, `blizzard` 3, `stampede` 3, `clusterrockets` 2, `howlofterror` 2, `acidbomb` 2, `chainlightning` 1, `faeriefire` 1, `roar` 1, `silence` 1 |
| a script unit's death or move | 7 | `KillUnit` of a world unit 3, `IssueTargetOrder attack` to a world unit 1, `SetUnitX` on a lane body 2, `IssuePointOrderLoc move` to a dummy 1 |
| `dreadlordinferno out of range` | 3 | the engine walking the caster into range |
| a body stat the port does not hold | 2 | `BlzGetUnitArmor` 1, `SetUnitAbilityLevel AIsr` 1 |

A handler can appear in more than one group, so the counts do not add to 59.

The armed-`hrif` group is the largest and the one CP40 called the next wall: those dummies' payload
is their own auto-attack (`ua1b` 30,000-250,000, `ua1c` 0.17-1.85 s, `uacq` 400-900), and the port
has no auto-attack model for a *script* unit. The weapon block this batch landed is the half of
that model the map data supplies (damage, dice, sides, cooldown, range through the parent chain);
what is still missing is the engine's acquisition/attack loop for a body the script creates, which
is what the lane already models for an army body.

## 6. Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 373 passed, 0 failed, 19 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 295 passed, 0 failed |
| `cargo test -p or-ordr-learn` | 155 + 9 + 26 + 14 passed, 0 failed |
| `cargo test -p or-ordr-core --lib sampled_dispatch_is_clean_for_exactly_these_handlers` | not run in this environment (needs > 300 s and the local box kills long test processes); the spell layer is untouched by this batch |

The one pinned test that moved with the truth is
`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`: `h07G` used to be the
single handler that never reached its dispatch on that lane (its `ua1r` was the sentinel 0), and
with the parent chain every one of the 213 dispatches. The timer and buff pins are unchanged, so
the assertion now reads "every handler dispatches" rather than "exactly `h07G` does not".
