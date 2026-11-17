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

**Answered on 2026-11-17 by the `advance` batch (§14); the list is kept as it was written so the
record shows what changed.** Items 1 and 3 are closed, item 2 is closed except for the 72 generic
proc rows, and item 4 is now measured instead of guessed.

1. ~~XP sources the port does not run~~: `QhF` :25281-:25336 (`WJ[p]+2`), `Mgo` :20712-:20723
   (`ForGroup(cO,dl)`, +250), the `Teo` copy :28832-:28835 and `Cqt` :8764-:8785 are all read now -
   three wired to the episode model, `Cqt` proven unreachable (§14.1).
2. Proc/rider damage carries no attack-type × defence-type factor even where its call site names
   one; a proc row whose call site states no damage type keeps the fail-closed armour reduction;
   the hidden-target raid still uses the stock 0.06 curve and no typing; and the raid's air DPS
   comes from `episode::unit_dps`, which still reads the compat sentinel for a row that leaves
   `ua1b`/`ua1r` to its parent (the lane bodies the same unit would attack with now read the parent
   chain, so a raid projection and a lane hit can disagree on such a unit - the next batch should
   thread the policy through `unit_dps`). **Answered except the last clause of the first sentence:**
   the raid is typed and reads the map's 0.02 constant, `unit_dps_with` threads the policy, and the
   rider and royal proc sites carry their call site's attack type; the 72 `SKILL_ROWS` rows still
   carry only their damage type (§14.2).
3. ~~46 of the 70 `H`-rows~~ - **60** of them: 50 `hrif` children (48 write only the gains) and 10
   `hfoo` children carry no `ustr`/`uagi`/`uint`, and the base rows they inherit state `-` in all six
   attribute columns and `_` as primary in CASC `UnitBalance.slk`. `unit::BASE_HERO_ROWS` now writes
   all 16 parents row by row instead of leaving the reading to a fallback (§14.3).
4. The two acquisition residuals (engine runtime, already registered as engine-approximate
   evidence; they only stop blocking once no map-data residual is left). **Measured:** 134 of the
   1,408 `w3u` rows have `uacq > ua1r` (87 of the 435 armed player-pool rows) and the map's own
   line units write both to 420; the walk has no term to land in because the lane model has no
   per-attacker position (§14.4).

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

## 7. Checkpoint 44 (2026-11-17): the hero group, and a script dummy's own auto-attack

Two pieces of §4 are now settled, and one of its sentences was wrong.

### 7.1 The `hft` group is not empty; the hero group was

§4 said "the group `hft` walks is empty in the port". That is the pooled group `cO[Cft]`, and it is
filled by `GroupEnumUnitsInRangeOfLoc` from the presented bodies on every call. The script's own
`hft` (`:6134-:6137`) run against the sample world lands its `LEt` callback's `A04M` stack on every
body inside the radius (`spell::tests::hft_walks_the_presented_bodies_and_its_a04m_write_lands_on_them`);
no handler reaches it, because the writers stop upstream (`CTt` at `UnitAddAbility A0CA`, `pSo` at
`acidbomb`). What *was* empty is `cO[gv[0]]`, the player's **hero** group: `xWo` (`:77018-:77025`)
fills it on a unit-enters-region event the port does not dispatch. Checkpoint 44 presents it
(`Caps::hero_group`: `SpellLayer::seed_hero_group`, at the slot the map's own allocator `K6F` hands
out, cleared and refilled from the presented bodies by the `A07O` + `hero` rule, journaled like
every other write), and `ForGroup(cO[gv[0]], body)` now walks it
(`spell::tests::for_group_over_the_seeded_hero_group_writes_a04m_on_every_member`). All six
`ForGroup(cO[gv[p]], …)` bodies are `AddHeroXP` calls (`S5o`, `dUt`, `ego`, `h0o`, `m2F`, `N7F`), and
the port answers hero XP with the episode's own rule rather than through the VM, so the presentation
changes no number yet; it is the group the VM now holds, stated exactly.

### 7.2 An armed dummy's own auto-attack (`Caps::dummy_attack`)

The 19 handlers §5 counted on 22 armed dummy types split into the weapon (which the port could not
price) and the rows beside it (which for most types are payloads the port does not model either).
The model:

* `MapData::spell_armed_dummies` admits **43** types - `uaen` on, a weapon resolved through the
  `w3u` parent chain (`ua1b`/`ua1d`/`ua1s`/`ua1c`/`ua1r`), and every `uabi` row in one settled class:
  a marker (`Aloc`/`Avul`/`Amrf`), a stat-free `AId1`, an `AIsx` row's `Isx1` attack-speed fraction, an
  `AHad`/`AOae` row the port already models as a dummy aura, or an `ORDER_ONLY_BASES` row (inert until
  ordered, and every such order is refused). Nine of the census's 22 qualify: `h076`, `h077`, `h078`,
  `h05D`, `h06N`, `h06O`, `h07G`, `h088`, `h08H`. The other 13 carry `AHbh` arrows, `AHpx`, `Aimp`,
  `Asds`, `Apiv`, `Apxf`, `AIcb` or an undefined `Agho`, and keep refusing.
* `IssueTargetOrder(d,"attack",body)` on such a dummy becomes `Effect::ScriptAttack`; the episode keeps
  it as a `ScriptAttacker` and `RoundCombat::run_script_attackers` charges one swing per
  `ua1c / (1 + Σ Isx1)` from the order's time to the dummy's timed life, on the lane row it names (or
  the stage), for `ua1b` + `ua1d` rolls of `ua1s` at the row's armour (map `DefenseArmor`, its `A04M`
  ladder and any armour aura), times the attack-type × defence-type table for the dummy's own `ua1t`
  (`hrif`'s base is `pierce`) and the row's `A11S` scale. Pinned end to end by
  `episode::tests::a_script_dummy_swings_on_the_lane_at_its_weapon_interval` (h077: 4 swings of
  50,626.25 over a 3 s timed life).
* Fail-closed: an armed dummy the script never orders would be fighting on the engine's own
  acquisition, whose *choice* no registered source states, so the dispatch rolls back
  (`WorldHost::check_armed`); no chase is modelled (a swing only lands while the target is inside
  `ua1r` of the point the dummy stands at); the first swing is charged at the order, not after the
  weapon's damage point (`UnitWeapons.slk` `dmgpt1` is not in the port's base rows - the same
  abstraction the lane's army attack takes); a dummy with no timed life runs to the episode's horizon
  (the reading checkpoint 39 took for an aura carrier).

**Measured** (`spell_cp44_report`, 400 dispatches per handler, `Caps::CP44` next to `Caps::CP40`):
213 -> **215** clean, added `H09F` (`uGF` :71686) and `H0BT` (`TGF` :28454), dropped none. The armed
group's remaining 8 handlers stop on their second wall: `h02N`/`h05A` on an un-ordered dummy,
`h049`/`h08M`/`h0C2`/`h0CC`/`h039` on `AHpx`/`AHbh`/`AIcb`/`A051`, `h067`/`h0AF` on `h04O`'s `Apiv`
plus an `h088` never ordered. Depth moves without finishes: `h05A` 312 -> 348, `h04D` 364 -> 364 now
on `holdposition of a dummy` instead of the acquire-range read, `h027` 360 -> 360 now on the
`selfdestruct` order the `h06O` kit names.

### 7.3 What is left for the two families

* `trait`: the `A04M` writers need their own bodies (`acidbomb` on the paper doll, `UnitAddAbility
  A0CA`/`A0QD`/`A0SL`/`A086`/`A08O`/`A03O`/`A0SG`/`A10X`, `fanofknives`/`howlofterror`/`purge`), and
  the group mechanism under them now works.
* `advance`: unchanged by this batch (its residuals are the XP sources, the typing of proc damage and
  the `H`-row attributes).

## 8. Checkpoint 45 (2026-11-17): six order payloads

`Caps::CP45` adds one field, `order_payloads`, and with it six cast payloads the census had listed as
"an order whose payload is unmodelled". Each one is priced from its own `war3map.w3a` row and a
source `docs/engine-external-evidence.md` now records (`engine-external:fan-of-knives`,
`:chain-lightning`, `:acid-bomb`, `:faerie-fire`, `:roar-family`, and the extended
`:ability-damage-type`).

| payload | row → what lands | source |
|---|---|---|
| `fanofknives` (`AEfk`) | `Efk1` on every body `atar` allows inside `aare`, at most `Efk3`, a cast over `Efk2` refused; typed `Enhanced` | Hive 316271 + the JASS hints' `Efk1`/`Efk2`/`Efk3` |
| `chainlightning` (`AOcl`) | `Ocl1` on the ordered body, then `Ocl2 - 1` jumps inside `aare` each x `1 - Ocl3` (the map's `-0.1` makes every jump 1.1x), a random candidate each time; typed `Lightning` | Warsmash `CAbilityChainLightning` |
| `acidbomb` (`ANab`) | `Nab4` at the cast, `Nab3` armour for `adur`/`ahdu`, `Nab5` every `Nab6` for the same duration as a tick channel; typed `Shadow Strike` | CASC `AbilityData.slk` + the hints |
| `faeriefire` (`Afae`) | `Fae1` armour for `adur`/`ahdu`, no damage | the same |
| `howlofterror`/`roar` (`Acht`/`Aroa`) | `Roa1` as a damage-dealt fraction on the bodies `atar` names, for `adur`/`ahdu` | the same |

Two `BuffKind` variants carry the new numbers (`Armor { delta }`, `Damage { fraction }`) and are read
where the port prices a body: the armour one at every site that computes a lane row's armour (the
lane hit, the script dummy's swing, the `A11Y` blast, a spell effect's damage), the damage one where
the army's own attack is computed. The acid cast's ticks are one more channel on the combat clock
(`Effect::Dot` → `EpisodeState::spell_dots` → `RoundCombat::run_spell_dots`), the shape checkpoint 44
gave the armed dummy's swings.

**What it moved** (`spell_cp45_report`, 400 dispatches per handler, `Caps::CP45` next to
`Caps::CP44`): 215 -> **224** clean. Added: `h00T` (`xRo` :76961), `h022` (`vRo` :73846), `h08O`
(`cro` :38429) on their `fanofknives`; `h01R` (`IEo` :15868) on `chainlightning`; `h0AH` (`DCo`
:9042) and `h0AI` (`pSo` :64254) on `acidbomb`; `h06X` (`ipo` :55413) on `faeriefire`; `h03E`
(`XEo` :32831) on `howlofterror`; `h036` (`b9F` :36351) on `roar`. Dropped: none - checked over the
whole 272-handler table at a shorter sample (`n=8`: `clean_prev=225 clean_now=233 dropped=[]`) and
over the 57 handlers the checkpoint-44 set did not hold at the pinned `n=100`.

The census's remaining 48: 8 on an armed dummy, 10 on eight `UnitAddAbility` rows, 15 on six order
payloads (`purge` 5, `blizzard` 3, `stampede` 3, `clusterrockets` 2, `selfdestruct` 1, `silence` 1),
7 on a script unit's death or move, 3 on `dreadlordinferno out of range` and 2 body stats (a handler
can appear in more than one group). Each refused payload is named with what it is missing in the
evidence doc's closing section: purge's slow is the base buff's number, blizzard's targets are `_` in
the base row and no map row writes `atar`, stampede/clusterrockets/silence/selfdestruct carry field
sets no registered source decodes, and the eight ability rows need a payload the port has no channel
for. `base_abilities.json` is still absent from the tree, so a row whose payload needs a base number
the map does not write is refused rather than filled in.

**Pinned tests that moved with the truth**:

* `spell::SAMPLED_CLEAN` 215 -> 224 (the nine above, in order).
* `spell::tests::a_unit_whose_kit_is_one_aura_row_is_a_dummy_the_port_places`,
  `spell::tests::a_dummy_carrying_an_order_only_active_is_placed_but_its_cast_is_refused` and
  `spell::tests::every_admitted_active_row_names_the_order_its_script_write_uses`: six kits leave the
  order-only table for the cast-kit one, because the row they carry is now a priced cast - `e05N`
  (`A05V`, a howl), `e05P`/`e05Q` (`A05X`, an acid row), `e08B` (`A0S7`, the paper doll's acid row),
  `e0LE` (`A10I`, faerie fire) and `e050` (`A075`, a roar).
* `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`: `h08O` and `h0AI` join
  the handlers that start a timer on that lane (122 of 224), `h036`/`h06X`/`h08O`/`h0AH`/`h0AI` join
  the ones that land a buff (104 of 224), and `h01R` joins the rollback pin at 86 ticks with
  `chainlightning out of range` - the same presentation gap the two `carrionswarm` entries record (a
  body stands at its own lane station while the row it attacks is drawn at `pos_at`).
* `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses`: `LAYER_CAPS == Caps::CP45`.

**Tests added**: `spell::tests::a_fan_of_knives_casts_its_row_damage_on_the_enemies_inside_its_radius`,
`a_chain_lightning_jumps_through_the_bodies_its_row_names`,
`an_acid_cast_lands_its_impact_its_armour_cut_and_a_tick_channel`,
`a_faerie_fire_removes_the_rows_defense_for_its_duration`,
`a_howl_and_a_roar_land_their_damage_fraction_on_the_bodies_they_name` (with the
`Caps::CP44` refusal for `fanofknives` beside it) and
`episode::tests::an_acid_dot_charges_one_tick_per_interval_on_the_lane`.

**Verification**: `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` 390 passed,
0 failed, 21 ignored; `cargo test -p or-ordr-core --test scenarios` 304 passed.
`sampled_dispatch_is_clean_for_exactly_these_handlers` is the 272 x 400 x 2 run the local box cannot
finish inside its limit; CI runs it, and it is the pin that says nothing dropped.

## 9. Checkpoint 46 (2026-11-17): three script-unit answers, and the 48 named one by one

`Caps::CP46` adds three answers, all of them widenings of natives [`WORLD_NATIVES`] already lists
(no new native name). **None of the 48 remaining handlers finishes**: the sample is 224 -> 224, and
nothing dropped (`spell_cp46_report` over all 272 handlers at `n=25`:
`clean_prev=225 clean_now=225 added=[] dropped=[]`). What the batch bought is that four walls are
gone, two handlers reach twice as far, and every remaining handler's first wall is now written down
with the source that would have to move for it.

### 9.1 The three answers

| answer | what it is | evidence |
|---|---|---|
| `Caps::dummy_command_aura` | an `ACac` row on a script dummy is a **damage-dealt aura**: `Cac1` is `ABILITY_RLF_ATTACK_DAMAGE_INCREASE_CAC1` (vendor/common.j :8781), the number `episode::data::DataAura` already reads for the One Piece grants (`A0KR` +0.3). The carrier becomes an `AuraSource::damage`, read by `EpisodeState::spell_aura_damage` where the port prices an attack on the carrier's own side: an army body's own attack (`combat`, at the unit's station) and a script dummy's swing (`run_script_attackers`). | the map row `A0QD` (`Cac1` 0.2, `aare` 825, `atar` `air,invulnerable,organic,self,ground,vulnerable,friend`) and its site `gJo` :52700-:52712; the base sheet `ACac`'s `DataA1` 0.1 |
| `Caps::dummy_order_hold` | `IssueImmediateOrder(dummy,"holdposition")` - checkpoint 26's body rule (a held unit stands and still attacks what is in range; the port models no chase to cancel), kept on the VM's own unit, so `GetUnitCurrentOrder` answers it and no `Effect` is emitted (the episode holds no dummy) | `XVt` :33104-:33156 ends with `fPt(PVt,cVt,GetUnitCurrentOrder(iVt))`, and `fPt` (:5224-:5239) issues `holdposition` |
| `Caps::body_kill` | `KillUnit` of a **lane row** is the port's own lane death route: common.j :16810 kills the unit (life 0, no killer, no bounty) and `Effect::Life` 0 on a `Body::Lane` *is* that write - the caller's death handling picks the row up. An army body and the stage keep refusing (an army body's life is a presented number, and killing the stage is the story's own path) | the census's `KillUnit` group, now split by the kind of body it names |

Two of the three change a number, and both only under the `autonomous` profile (`armed` in `combat`),
so `compat` stays bit-identical:

* an `ACac` carrier inside 825 of the army body raises that body's hit by `1 + Cac1`; the map's
  `A0QD` site creates the carrier at `GetUnitLoc(attacker)`, so the army body is always inside it;
* a second `ACac` carrier with a negative `Cac1` subtracts (no map row of that shape is written by a
  handler, so the shape is tested and not exercised).

`collect_auras` refuses an `ACac` row under the checkpoint-45 caps and the `UnitAddAbility` arm
refuses the write, so the older column of the sample is measured where it was.

### 9.2 The 48 handlers, first wall each (checkpoint 46, `n=100`, `Caps::CP46`)

`cargo test -p or-ordr-core --lib spell_cp46_report -- --ignored --nocapture` with `CP46_SHORT_ONLY=1`
prints these lines. `prev -> now` is the clean count of 400 dispatches under `CP45` and `CP46`.

| handler | body | prev -> now | wall kind | first wall (count of 100 dispatches) |
|---|---|---|---|---|
| `H096`, `H0BN` | `gJo` :52664 | 168 -> **336** | attack | `IssueTargetOrder purge on an ability the port does not model` (64) |
| `h040` | `oJt` :62793 | 394 -> 394 | attack | `timer: dummy \0\0\0\0 carries abilities` (6) |
| `h04D` | `XVt` :33104 | 364 -> 364 | attack | `armed dummy h08H never ordered to attack` (36) |
| `h088`, `h06H` | `nUF` :61730, `rTt` :68504 | 200 -> 200 | attack | `timer: KillUnit of an army body` (200) |
| `H0CO` | `dEo` :38823 | 392 -> 392 | attack | `dummy h0CP carries abilities` (8) |
| `h039` | `eFF` :49921 | 386 -> 386 | attack | `dummy h07F carries abilities` (14) |
| `h042`, `h0A8` | `qFF` :65379 | 378 -> 378 | attack | `dummy h085`/`h0A9 carries abilities` (22) |
| `h049` | `cHo` :37738 | 327 -> 327 | attack | `dummy h056`/`h05J carries abilities` (37/34) |
| `h05A` | `put` :65051 | 364 -> 364 | attack | `armed dummy h076`/`h077 never ordered` (16/12), `dummy h079` (8) |
| `h067`, `h0AF` | `vUF` :73878 | 356/357 | attack | `timer: armed dummy h088 never ordered` (29), `timer: dummy h04O` (15) |
| `h08M` | `sct` :69863 | 360 -> 360 | attack | `timer: dummy h0CG carries abilities` (40) |
| `h0CC` | `VPF` :31097 | 0 -> 0 | attack | `dummy h0CD carries abilities` (400) |
| `h01Z` | `RGo` :25925 | 364 -> 364 | attack | `dummy e01C carries abilities` (36) |
| `h084` | `xsF` :77555 | 0 -> 0 | timer | `dummy h086 carries abilities` (52 + 348 on the timer) |
| `h02N` | `puo` :65014 | 0 -> 0 | attack | `armed dummy h05D never ordered to attack` (400) |
| `h04B` | `FFF` :11827 | 192 -> 192 | attack | `IssuePointOrderLoc move to a dummy` (200), `dummy h0BH` (8) |
| `h05B` | `CTt` :8386 | 360 -> 360 | attack | `UnitAddAbility A0CA on a dummy` (40) |
| `h083` | `n7o` :61326 | 200 -> 200 | attack | `UnitAddAbility A10X on a dummy` (200) |
| `H099`, `H0C9` | `gmo` :53242 | 384 -> 384 | attack | `UnitAddAbility A0SL on a dummy` (16) |
| `h00Q` | `Ldt` :19482 | 360 -> 360 | attack | `UnitAddAbility A086 on a dummy` (40) |
| `h024` | `ecF` :50706 | 348 -> 348 | attack | `UnitAddAbility A03O on a dummy` (52) |
| `h014` | `XMt` :33030 | 348 -> 348 | attack | `UnitAddAbility A08O on a dummy` (52) |
| `h0C2` | `nLF` :61694 | 0 -> 0 | timer | `UnitAddAbility A0SG` (36 + 364), `BlzGetUnitArmor` (112) |
| `h037` | `VNF` :31071 | 0 -> 0 | timer | `timer: UnitAddAbility A0CX on a dummy` (400) |
| `h021` | `upF` :72287 | 348 -> 348 | timer | `timer: SetUnitAbilityLevel AIsr on a world unit` (52) |
| `H090`, `h02U` | `xpF` :77495, `wAF` :74534 | 346 -> 346 | attack | `timer: SetUnitX on a lane body` (54) |
| `h02V`, `h03C`, `h04J` | `ysF` :78591, `xJo` :76732, `gfo` :53124 | 0/348/360 | attack | `IssueTargetOrder purge` (400/52/40) |
| `H08B`, `H08V`, `h01P` | `PYo` :24434, `uht` :72125 | 0/360 | attack | `IssuePointOrder(Loc) blizzard` (400/40) |
| `H08U`, `H0C1` | `RQF` :26319 | 384 -> 384 | attack | `timer: IssuePointOrder stampede` (16) |
| `h03G` | `EOo` :10262 | 0 -> 0 | attack | `IssuePointOrderLoc stampede` (400) |
| `H0AM`, `h04P` | `KJF` :18192, `AFo` :5378 | 200/0 | attack | `(timer:) IssuePointOrder(Loc) clusterrockets` |
| `h027` | `AWF` :5973 | 360 -> 360 | attack | `IssueTargetOrder selfdestruct` (40) |
| `h08R` | `gTo` :52999 | 200 -> 200 | attack | `timer: IssuePointOrderLoc silence` (200) |
| `h04A`, `h0AV`, `h06A` | `XHt` :32906, `ypF` :78547 | 200 -> 200 | attack | `dreadlordinferno out of range` |

A handler appears once per group it belongs to, so the table is longer than 48; the census counts
48 distinct handlers.

### 9.3 What the three answers actually moved

* **`H096`/`H0BN` (`gJo` :52664) 168 -> 336.** Every dispatch that used to roll back at
  `UnitAddAbility A0QD` now runs the aura, the timed life and the rest of the body, and stops where
  the handler's own `purge` (`ysF`) is. The count doubling is the measurement that the aura is on a
  real path and not only in a test.
* **`h040` (`oJt` :62793)**: its `KillUnit` is a **lane row**, so the kill now lands and the machine
  walks on to a `CreateUnitAtLoc` of rawcode 0 (`LoadInteger` of a missing key). The engine's answer
  for an unknown rawcode is not in any registered source, so that creation keeps refusing - the
  wall moved past the kill, which is what the checkpoint can honestly claim.
* **`h04D` (`XVt` :33104)**: `holdposition` lands and the handler stops at its `h08H` never ordered.
* **`h0CB`, `th088`-family (`nUF` :61730, `rTt` :68504)**: `KillUnit` of an **army body**, which has
  no death route in the port. The refusal message is now the sharper `KillUnit of an army body`, and
  the timers pin (`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`)
  records that name for `h0CB`.

### 9.4 Why the rest stay refused (the fields that are now read, and what is still missing)

The batch found the RLF name table the map's own `common.j` carries (`vendor/common.j`, the
`ConvertAbilityRealLevelField` constants) and it names several of the walls' fields:

| field | RLF constant | line | what that does **not** settle |
|---|---|---|---|
| `Usl1` | `ABILITY_RLF_STUN_DURATION_USL1` | :7841 | the map's sleep rows write `Usl1` **and** `adur` to the same value; a sleep is a stun that ends on damage, and the wake rule is in no registered source |
| `Hbh1`/`Hbh2`/`Hbh3` | `CHANCE_TO_BASH` (:8021), `DAMAGE_MULTIPLIER_HBH2` (:8026), `DAMAGE_BONUS_HBH3` (:8031) | | a bash is a **proc on the attacker's swing**: the port would have to roll it inside `run_script_attackers` for a dummy that carries the row, and the map's rows write `Hbh3` 172500 with `adur` 0 (`A07E`) and `Hbh1` 50 with `Hbh3` 0 (`A0CX`) - two different shapes of the same three fields |
| `Hbn1` | `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_HBN1` | :9401 | Banish's ethereal state (spell damage taken, no attack) is the ability's other half and has no term in the port |
| `pxf1`/`pxf2` | `INITIAL_DAMAGE_PXF1` (:9441), `DAMAGE_PER_SECOND_PXF2` (:9446) | | Phoenix Fire fires *by itself*: which body it fires at is the engine's acquisition, unregistered (the same wall `check_armed` records) |
| `Nbr1` | `ABILITY_RLF_DAMAGE_INCREASE` | :8606 | the base's `DataA1` is 10 for a creep ability that grants +10 damage, so the number cannot be a fraction - but no registered source says the engine adds it **flat**, and the port's only damage-increase channel is a fraction |
| `Cac1` | `ABILITY_RLF_ATTACK_DAMAGE_INCREASE_CAC1` | :8781 | **settled by this batch**: the port already reads it as the fraction `episode::data::DataAura` prices for the One Piece grants, so the dummy aura is the same number |

Still refused with no new source at all: `blizzard` (the base's `targs1` is `_` and no map row writes
`atar`), `stampede`/`clusterrockets`/`silence`/`selfdestruct` (`Nst*`/`Ncs*`/`Nsi*`/`Dda*` are in no
registered sheet), `purge` (the slow is the base buff `Bprg`'s), `AIsr` (the base row's `alev` is not
in the tree: the map ships the custom copy `A04R` with `alev` 26, and clamping a write to 1 would be
a level the script then reads back), `SetUnitX` of a lane row (its position is one number on the lane
track, and projecting a coordinate onto it would be the port's invention), `IssuePointOrderLoc move`
to a dummy (a dummy's walk needs a per-dummy march the port does not tick), the dummy types whose kit
carries `Agho` (rawcode the map's `w3a` does not define), and `BlzGetUnitArmor` (a world body's
armour is the lane model's sum, not a value the presentation carries).

### 9.5 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 394 passed, 0 failed, 24 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 304 passed, 0 failed |
| `spell_cp46_report`, all 272 handlers, `CP46_N=25` | `clean_prev=225 clean_now=225 added=[] dropped=[]` |
| `spell_cp46_report`, the 48, `CP46_N=100`, `CP46_SHORT_ONLY=1` | 48 measured, 0 finished (the table above) |
| `sampled_dispatch_is_clean_for_exactly_these_handlers` (272 x 400) | run **in slices** on the authoring box (`spell_cp46_pin_slice`, the same `sample_handler(.., 100)` the pin calls, 30 slices covering indices 0-272): every handler's 400-dispatch outcome matched its `SAMPLED_CLEAN` membership exactly, and no dispatch raised an error - so `SAMPLED_CLEAN` is unchanged at 224. The single-process run does not finish inside the box's 5-minute process limit (two handlers in the `h0-` block alone need ~2 minutes each), and on this pass GitHub Actions could not start the job at all (the account's Actions billing state: "The job was not started because recent account payments have failed or your spending limit needs to be increased"), so the sliced local run is the evidence the merge rests on |

## 10. Checkpoint 47 (2026-11-17): sleep, bash, banish, and the phoenix's own volley

`Caps::CP47` prices the four RLF names checkpoint 46 found in the map's own `common.j` (§9.4). Each
one is read from a public reimplementation of the engine's abilities and recorded, field by field, in
`docs/engine-external-evidence.md` (`engine-external:sleep`, `:bash`, `:banish`, `:phoenix-fire`).
**Three handlers finish**: 224 -> 227.

### 10.1 The four answers

| answer | what it is | evidence |
|---|---|---|
| `Caps::sleep` | an `AUsl` row on a script dummy, and the `sleep` order it answers: a **stun** of `Usl1` seconds (`ABILITY_RLF_STUN_DURATION_USL1`, vendor/common.j :7841) that **ends on the first damage the body takes**. The port keeps it as its own `BuffKind::Sleep`, read by every reader a stun is read by, and wakes it in `EpisodeState::note_hit` - the site every damage landing calls. | Warsmash `CUnitDefaultSleepListener` (`removeAllStateModBuffs(SLEEPING)` on any damage); the map's `A0CA`/`A10X` write `Usl1` and `adur`/`ahdu` to the same number |
| `Caps::bash` | an `AHbh` row written onto an **armed** script dummy: its swing rolls `Hbh1`% and, on a proc, scales by `1 + Hbh2`, adds `Hbh3` and stuns the body for `adur`/`ahdu`. Only the pure-stun shape (`Hbh2` = `Hbh3` = 0) is admitted as a write - the map's `A0CX` (`Hbh1` 50, `adur` 0.5). | Warsmash `generalPassives.json` entry 1 (`AHbh`/`AOcr`/`ANdb`): `randomBoundedFloat(100) < DataA`, `addDamageDealtMultiplier(DataB)`, `addBonusDamageDealt(DataC)`, `addStunBuff(attacked, firstBuff, getAbilityDuration)` |
| `Caps::banish` | an `AHbn` row on a script dummy and the `banish` order it answers: the engine's **ethereal** state for `adur`/`ahdu` - movement at `1 - Hbn1`, no attack, `1.66x` from spells and magic (`EtherealDamageBonus` index 3/5, the stock row the map's `war3mapMisc.txt` does not override) and nothing from a normal-damage-type physical hit. | Warsmash `CUnitDefaultEtherealDamageModListener` + `CGameplayConstants`; `Hbn1` = `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_HBN1` :9401; the map's `A0SG` (`Hbn1` 0.2, `adur` 3600) |
| `Caps::phoenix_fire` | an `Apxf` row on a script dummy fires **by itself**: once per `acdn`, at every body inside `aare` its `atar` allows, for `pxf1`. No order, so the port keeps the carrier's point and cadence on the episode's clock (`Effect::PhoenixFire` -> `spell_phoenix` -> `run_phoenix_fires`) and prices each hit as the carrier's own attack. | Warsmash `CAbilityPhoenixFire.onTick` (the launch is `getCurrentAttacks().get(0).launch(..., initialDamage, ...)`, and `pxf2` is never used); the map's `A08O` (`pxf1` 250, `aare` 800, `acdn` 0.2, timed life 1.2 s at `XMt` :33030) |

The two `Caps` gates that are not payloads are worth naming: the **write** of an `AUsl`/`AHbn` row is
admitted only under the row's own field (`castable`), so the checkpoint-46 column still refuses it; the
**map-data kit table** (`spell_dummy_kits`) is built from `CastKind` alone, so a dummy type whose kit
carries one of those rows is placed even under an older cap set - recorded rather than papered over.

### 10.2 What it moved (`spell_cp47_report`, n=100, `Caps::CP47` next to `Caps::CP46`)

| handler | body | prev -> now | what finished it |
|---|---|---|---|
| `h083` | `n7o` :61326 | 200 -> **400** | the `A10X` write on the per-player helper and the `sleep` order at the body the attack event presents |
| `h037` | `VNF` :31071 | 0 -> **400** | the `A0CX` write its timer's `QWF` :25135 makes, and the bash proc on the `h06N` dummy's swing |
| `h014` | `XMt` :33030 | 348 -> **400** | the `A08O` write and the self-fired volley the carrier now carries |

Nothing dropped: the whole-table scan at n=25 is `clean_prev=226 clean_now=228 added=[h014, h037]
dropped=[]`, and the n=100 measurements above are the three additions (the n=25 column reads the new
map-data tables, which is why `clean_prev` is 226 there and not 225).

### 10.3 The 48, after this batch (n=100, `CP47_SHORT_ONLY=1`)

The list is the same 45 handlers (the three above left it). What moved is the *first wall* of four of
them, and every remaining handler's wall is now named:

| handler(s) | wall before | wall now |
|---|---|---|
| `h05B` (`CTt` :8386) | `UnitAddAbility A0CA on a dummy` (40) | `timer: armed dummy h06H never ordered to attack` (40) - the `A0CA` write and the `sleep` order are modelled, and the timer's own `h06H` dummy is the fail-closed acquisition case checkpoint 44 recorded |
| `h0C2` (`nLF` :61694) | `UnitAddAbility A0SG` (36) + `BlzGetUnitArmor` (112 + 364 timer) | `timer: BlzGetUnitArmor` (528) - the write is admitted; a world body's armour is still the lane model's sum, not a value the presentation carries |
| `h014` (`XMt` :33030) | `UnitAddAbility A08O` (52) | finished |
| `h037` (`VNF` :31071) | `timer: UnitAddAbility A0CX` (400) | finished |
| `h083` (`n7o` :61326) | `UnitAddAbility A10X` (200) | finished |

Everything else is unchanged from §9.2: `purge` (5), `blizzard` (3), `stampede` (3),
`clusterrockets` (2), `silence` (1), `selfdestruct` (1), the eight `UnitAddAbility` rows that remain
(`A0SL`'s `Nbr1`, `A03O`/`A086`'s `ACfl`, `A0QD` behind its own purge), the armed dummies the script
never orders, the `KillUnit` of an army body, `SetUnitX` of a lane row, `IssuePointOrderLoc move` to a
dummy, `dreadlordinferno out of range`, `BlzGetUnitArmor` and `SetUnitAbilityLevel AIsr`.

### 10.4 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean ...` | 402 passed, 0 failed, 19 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 304 passed, 0 failed |
| `spell_cp47_report`, all 272 handlers, `CP47_N=25` | `clean_prev=226 clean_now=228 added=["h014", "h037"] dropped=[]` |
| `spell_cp47_report`, the remaining 45, `CP47_N=100`, `CP47_SHORT_ONLY=1` | 45 measured, 0 finished (the table above) |
| `sampled_dispatch_is_clean_for_exactly_these_handlers` (272 x 400) | the single-process run does not fit this box's process limit; the measured slices and their ranges are recorded in the merge report |

The pinned tests that moved with the truth are `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`
(two new timer starters, `h037` and `h083`, and `h083`'s own `Sleep` buff - 124 of 227 timers, 105 of
227 with a buff) and `spell::SAMPLED_CLEAN` (224 -> 227). Tests added:
`spell::tests::a_sleep_row_casts_a_stun_whose_duration_is_its_own_usl1`,
`a_bash_row_on_an_armed_dummy_rides_on_its_swing`,
`a_banish_row_lands_the_ethereal_state_and_its_damage_table`,
`a_phoenix_fire_row_on_a_dummy_becomes_a_self_fired_channel`,
`episode::tests::a_sleeping_row_stops_and_wakes_on_the_first_hit`,
`a_bash_proc_stuns_the_row_the_script_dummy_hits`,
`an_ethereal_body_moves_slower_and_takes_the_engine_damage_table` and
`a_phoenix_fire_carrier_fires_a_volley_per_cooldown_at_the_rows_around_it`.

## 11. Checkpoint 48 (2026-11-17): the engine's armour getter, and the sapper's own blast

`Caps::CP48` answers `BlzGetUnitArmor` and prices the `Asds` self-destruct. **Two handlers finish:
227 -> 229.**

### 11.1 One armour sum, and the getter that reads it

The batch's real work is a port defect, not a new payload. Six sites priced a lane row's armour and
each carried its own copy of part of the sum:

| site | its own terms |
|---|---|
| `spell_bridge`'s `Effect::Damage` on a lane row | row + `A04M` + `A04N` + `A04O` + `A04P` + armour buff + `AHad` aura |
| the army's lane hit (`combat`) | row + army-side auras + `A04M` + armour buff (no `A04N`/`A04O`/`A04P`, no dummy aura) |
| an armed dummy's swing | row + `A04M` + `AHad` aura + armour buff |
| the phoenix volley | the same three |
| the acid tick | row + `A04M` only |
| the `A11Y` blast | row + `A04M` + armour buff (no aura) |

So the same body could be hit at two different armours on one tick, and no site agreed with any
other. `EpisodeState::lane_armor(map, index, now)` is now the one sum (row `udef` number, the four
ladders, an `ANab`/`Afae` armour cut, a dummy's `AHad` aura) and every site above reads it; the
army's own item auras stay outside it because their radius is measured from the attacker's station,
not from the body. `EpisodeState::body_armor` gives the same number per `Body` (`lane_armor` for a
row, `story_armor` for the stage, `None` for an army body), the world snapshot carries it
(`WorldUnit::armor`), and the native answers it - which is what `common.j` :27000 says the getter is
("Returns TOTAL amount of armor a unit has, including bonus (green) armor from auras, buffs, agility
and items"). Pinned by
`episode::tests::one_armour_sum_is_what_the_spell_hit_and_the_armour_getter_share` (a row carrying
every ladder, an armour cut and an `AHad` carrier: the hit, `lane_armor`, `body_armor` and the
presented `armor` are one number, within `1e-9`/`1e-6`) and
`spell::tests::the_armour_getter_answers_the_lane_models_number_and_refuses_an_army_body` (the
native's answer, the army and script-unit refusals, and the bare-name refusal under `Caps::CP47`).

Two number changes follow, both only under the `autonomous` profile (`compat` keeps its own reading:
the row plus the army's aura extents at the stock 0.06, with no ladder, no buff and no dummy aura, so
its goldens are bit-identical - `cargo test -p or-ordr-core --test scenarios` 304 passed):

* a row carrying `A04N`/`A04O`/`A04P` now takes those ladders at **every** site (the acid tick, the
  `A11Y` blast, the phoenix volley and the army's own hit did not read them before);
* a row inside an `AHad` carrier's radius now takes that aura at the acid tick and the `A11Y` blast
  too, and an `ANab`/`Afae` armour cut now reaches the acid tick (it knew only `A04M`).

### 11.2 `Asds`, the self-destruct

`engine-external:self-destruct` is the record: Warsmash `CAbilityKaboom` names `DATA_A`..`DATA_F` as
full radius, full amount, partial radius, partial amount, building factor and explodes-on-death, and
`vendor/common.j` :8266-:8286 names the same six `Dda1`-`Dda4`/`Sds1`/`Sds6` in the same order. The
payload is the blast around the **caster** (`doEffect` kills it; `onDeath` explodes), typed
`CAttackType.SPELLS`/`CDamageType.DEMOLITION`, with buildings taking `Sds1` of it.

The map's `A03A` (`h06O`) writes `Dda1` 500 / `Dda2` 10000 / `Dda3`/`Dda4` 0 / `Sds1` 1, so every
enemy body within 500 of the carrier takes 10,000; `A07D` (`h06P`) writes 500 / 500000 with no
`Sds1`, so a building inside that blast refuses. Pinned by
`spell::tests::a_self_destruct_row_lands_its_full_damage_on_the_bodies_around_the_caster` (two lane
rows inside the radius take `10000` with `ATTACK_TYPE_SPELLS`/`DAMAGE_TYPE_DEMOLITION`, the allied
army body and the far stage do not, the caster dies, a carrier standing 4,000 units away lands
nothing, and `Caps::CP47` keeps the census's `does not model` string).

Residuals recorded rather than guessed: the engine's cast-range check on the order (the row carries
no `aran`, the base `Asds` row is not in this tree, and Warsmash adds a hardcoded 128 to it), the
`canReach` collision term of the blast (the port measures point distance), and a hit on an army body
(`dropped_army_hits`).

### 11.3 What it moved (`spell_cp48_report`, n=100, `Caps::CP48` next to `Caps::CP47`)

| handler | body | prev -> now | what finished it |
|---|---|---|---|
| `h0C2` | `nLF` :61694 | 0 -> **400** | the `BlzGetUnitArmor` read its `TJ` machine's timer makes, answered from the lane model's own sum |
| `h027` | `AWF` :5973 | 360 -> **400** | the `selfdestruct` order its `h06O` carrier is given |

Nothing dropped: the whole-table scan at n=25 is `clean_prev=228 clean_now=230 added=[h027, h0C2]
dropped=[]`, and the n=100 measurement above is the two additions (the n=25 column reads the new
map-data tables, which is why `clean_prev` is 228 there and not 227).

The pinned tests that moved with the truth are `spell::SAMPLED_CLEAN` (227 -> 229) and
`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` (`h0C2` joins the
handlers that start a timer on that lane - 125 of 229 - and the ones that land a buff,
`B07I`/`B08N` - 106 of 229). `spell::tests::a_dummy_carrying_an_order_only_active_is_placed_but_its_cast_is_refused`
moves `h06P` from the order-only table to the cast-kit one, because its `A07D` is an `Asds` row the
port now prices.

### 11.4 The 43 that remain, and the two rows that defeated a payload

Every remaining handler's wall is the one §9.2/§10.3 recorded, with two rows sharper than before:

* `A0SL` (`ANbr`): `Nbr1` is `ABILITY_RLF_DAMAGE_INCREASE` in `common.j` :8606, Warsmash's
  `nightElfUnitActives` entry reads `DataA` as an `ALLATKPCT` **fraction**, the stock value is 10 and
  this map's row writes **70000** - a fraction and a flat amount differ by five orders of magnitude
  here, and the engine's own base row is not in this tree. A second `ANbr` row (`A0J3`) writes
  `Nbr1` 0 and `Roa3` 50, so the map does not even use one field set for both. Refused.
* `silence` (`A0YU`): `Nsi1` 0 says attacks are **not** prevented, while Warsmash's silence behavior
  adds `DISABLE_MELEE_ATTACK`/`DISABLE_RANGED_ATTACK`/`DISABLE_SPECIAL_ATTACK`/`DISABLE_SPELLS`
  unconditionally. The field's name and the reimplementation's reading contradict each other, so
  neither is an answer the port can price.
* The rest are unchanged: `purge` (5), `blizzard` (3), `stampede` (3, `Nst3` 0 and beasts the port
  has no march for), `clusterrockets` (2, `Ncs1` 0 and a 500 mana cost), 8 armed dummies the script
  never orders, the six `UnitAddAbility` rows above, `KillUnit` of an army body (3), `SetUnitX` of a
  lane row (2), `IssuePointOrderLoc move` to a dummy (1), `dreadlordinferno out of range` (3) and
  `SetUnitAbilityLevel AIsr` (1).

### 11.5 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 405 passed, 0 failed, 28 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 304 passed, 0 failed |
| `cargo check --workspace --locked` | finished, 1 pre-existing `dead_code` warning |
| `spell_cp48_report`, all 272 handlers, `CP48_N=25` | `clean_prev=228 clean_now=230 added=["h027", "h0C2"] dropped=[]` |
| `spell_cp48_report`, the 43 remaining, `CP48_N=100`, `CP48_SHORT_ONLY=1` | 43 measured, 0 finished |
| `spell_cp48_pin_slice` (the 272 x 400 pin, run in slices on the authoring box) | 31 slices covering indices 0-272, 272 handlers measured, `order_ok=true` in every slice, no assertion failure - so `SAMPLED_CLEAN` (229) is exactly what the pin measures and nothing dropped |

## 12. Checkpoint 49 (2026-11-17): the four script-unit walls that had a source, and the gates re-read

`Caps::CP49` prices four of the walls §11.4 left: **seven handlers finish, 229 -> 236**. Each answer is
a widening of a native [`WORLD_NATIVES`] already lists, so no name is added, and each is registered in
`docs/engine-external-evidence.md`.

### 12.1 The four answers

| answer | what it is | evidence |
|---|---|---|
| `Caps::level_noop` | `SetUnitAbilityLevel` of a row the body **does not carry** is the engine's own no-op and answers 0. The map's one site is `SetUnitAbilityLevelSwapped($41497372 = AIsr, u, level+3)` (:33913), and no body of this map carries `AIsr`: the map's single `war3map.w3a` `AIsr` entry is the base of its copy `A04R` (`alev` 26), and `war3map.w3u` holds no `AIsr` at all (105 `A04R`). Under CP48 the write was the bare refusal, and the refusal's reason ("the base row's `alev` is not in the tree") was the wrong question - the level never mattered because the ability is not on the unit. | common.j :17788 ("cannot be used to add/learn or remove/unlearn"); CASC `AbilityData.slk` `AIsr` row `levels` 1, "Runed Bracers" (`scratch/cp31/AbilityData.slk`); `war3map.w3a`/`war3map.w3u` counts |
| `Caps::inferno_approach` | a `dreadlordinferno` point order **outside** the row's `aran`: the caster walks toward the point and casts when it is inside the range, so the port charges the walk as a straight line at the caster's own `umvs` and lands the row's stun at the arrival time (`Buff::from`). A caster whose resolved speed is 0 never arrives and the cast never happens - the engine leaves the order standing. All three handlers are that second shape: their `h04V` dummy (a `hhou` child, no `umvs`, so the base building's 0) is ordered at a point 10.6 units past the row's **9999** `aran`. | Warsmash `CAbstractRangedBehavior.isWithinRange` (`canReach(target, ability.getCastRange())`) and `CBehaviorMoveIntoRangeFor` (the behavior that moves the caster until the range holds) |
| `Caps::army_kill` | `KillUnit` of an **army body** is a death: the body's presented life becomes 0 and the episode drops it from the army before the next tick's attacks. The map's own handlers kill the attacker that fired them (`rTt` :68517 - the sacrifice mechanic - and `nUF` :61738 through `Ag`), which is why the census's 3 `KillUnit` handlers name an army body and not a lane row. `SetUnitState` still refuses a non-positive army life, so a 0 in this arm can only come from `KillUnit`. | common.j :16810 ("Kills the unit", one meaning for every unit); the port's own lane death route (`Effect::Life` 0) |
| `Caps::dummy_acquire` | an armed script dummy the handler never orders is no longer a rollback: the engine acquires the **first** candidate the world's own unit enumeration hands it that is not allied, not dead, not invulnerable, not sleeping and inside `uacq`, and attacks it. The port takes the same first-in-presentation-order candidate and opens the swing channel CP44 built. CP44's fail-closed rule was right that no *registered* source stated the choice; this one does. | Warsmash `CUnit.autoAcquireAttackTargets` + `AutoAttackTargetFinderEnum` (`CUnit.java` :2406-:2423, :3671-:3726): `enumUnitsInRect` over `acquisitionRange`, `hasAlliance(...,PASSIVE)`, `isDead`, `isInvulnerable`, `isUnitType(SLEEPING)`, `canReach(unit, acquisitionRange)`, then `beginBehavior(attack)` on the **first** match |

Two of the four move a number in a policy run only (`autonomous`): the army death shrinks the army, and
the acquisition charges swings that used to be a rollback. `compat` keeps its own reading (no caps), so
its goldens are bit-identical (`cargo test -p or-ordr-core --test scenarios` 304 passed).

### 12.2 What it moved (`spell_cp49_report`, n=100 over the 43 §11.4 left, `Caps::CP49` next to `CP48`)

| handler | body | prev -> now | what finished it |
|---|---|---|---|
| `h02N` | `puo` :65014 | 0 -> **400** | the `h05D` dummy it creates and never orders now acquires the lane row at its own point |
| `h04A`, `h0AV` | `XHt` :32906 | 200 -> **400** | the `h04V` caster cannot arrive, so its out-of-range inferno is the engine's own "order stands, cast never happens" instead of a rollback |
| `h04D` | `XVt` :33104 | 364 -> **400** | the `h08H` dummy its machine builds is acquired instead of refused |
| `h05B` | `CTt` :8386 | 360 -> **400** | the same, on the `h06H` dummy its timer's `QWF` builds |
| `h06A` | `ypF` :78547 | 200 -> **400** | the inferno answer, through its timer |
| `h088` | `nUF` :61730 | 200 -> **400** | `KillUnit` of the army body it names |

Nothing dropped: the whole-table scan at n=25 is `clean_prev=230 clean_now=238
added=[h02N, h04A, h04D, h05A, h05B, h06A, h088, h0AV] dropped=[]` (the n=25 column reads 230 rather
than 229 because `h05A` is clean at 25 dispatches and stops at 392 of 400 - it is the `h079` dummy its
machine also builds, a kit the port does not admit).

Depth moves without finishes, all of them a wall the next batch names:
`h05A` 364 -> 392 stops on `dummy h079 carries abilities` (a stat-free-by-omission type the kit table
does not take); `h021` 348 -> 374 moves from its `AIsr` write to the timer's own `SetUnitX on a lane
body`; `h067`/`h0AF` 356/357 -> 387/388 and `h04D`'s old wall on `h04O`'s `Apiv` remain.

### 12.3 The 36 that remain (n=100, `CP49_SHORT_ONLY=1`, `CP49_N=100`)

| wall | handlers | count |
|---|---|---:|
| `purge` (the base buff `Bprg`'s movement factor) | `H096`, `H0BN`, `h02V`, `h03C`, `h04J` | 5 |
| `blizzard` (base `targs1` `_`, no `atar` on any row) | `H08B`, `H08V`, `h01P` | 3 |
| `stampede` (`Nst*` in no registered sheet) | `H08U`, `H0C1`, `h03G` | 3 |
| `clusterrockets` (`Ncs*`) | `H0AM`, `h04P` | 2 |
| `silence` (`Nsi1` 0 vs Warsmash's four unconditional disables) | `h08R` | 1 |
| a dummy whose kit is a row the port does not price | `h040` (`\0\0\0\0`), `H0CO` (`h0CP`), `h039` (`h07F`), `h042`/`h0A8` (`h085`/`h0A9`), `h049` (`h056`/`h05J`), `h05A` (`h079`), `h067`/`h0AF` (`h04O`), `h08M` (`h0CG`), `h084` (`h086`), `h01Z` (`e01C`), `h0CC` (`h0CD`), `h04B` (`h0BH`) | 15 |
| `UnitAddAbility` (`A0SL` `Nbr1`, `A086` `ACfl`) | `H099`, `H0C9`, `h00Q` | 3 |
| `UnitAddAbility A03O` (`ACfl`) | `h024` | 1 |
| `SetUnitX` of a lane row | `H090`, `h02U`, `h021` | 3 |
| `IssuePointOrderLoc move` to a dummy | `h04B` | (same handler) |
| `IssueTargetOrder attack` to a world unit (the story's stage body) | `h06H` | 1 |

A handler can appear in more than one row (`h04B`), so the rows do not add to 36. The counts are the
distinct handlers the n=100 run leaves, `272 - 236 = 36`.

### 12.4 What still refuses, and what a next batch would need

* **`SetUnitX`/`SetUnitY` of a lane row** (3 handlers, and the wall `h021` now reaches). The CP46
  reading stands: a lane row's position is one number on the lane track, and projecting an arbitrary
  (x, y) onto it loses the perpendicular offset - the map's own writes are `PolarProjectionBJ(±115..300)`
  off a body's point, i.e. deliberately *off* the track. A model would need the row to carry a second
  coordinate (an across-track offset) and every site that measures a row's position to read the pair.
* **`IssuePointOrderLoc move` to a dummy** (`h04B`). A dummy's march needs a per-dummy tick the port
  does not have; note that CP49 priced the one walk a *cast* needs (into range) and not a free march,
  which is why the two answers are stated apart.
* **The acquisition's target list.** Warsmash also filters candidates by the attack's
  `getTargetsAllowed()`; the port's weapon rows do not carry `UnitWeapons.slk`'s `targs1`, so a body the
  weapon's own list would exclude can be acquired. This is the answer's recorded residual (it widens
  what the port admits, and the swing still has to pass `ua1r`). The minimum-attack-range term is *not*
  a residual: Warsmash reads `minRange` with a 0 default, the retail `Units/UnitData.slk` this tree
  ships has no `minRange` column, and no `war3map.w3u` row writes `uamn`.
* **`IssueTargetOrder(JTt,"attack",hTt)`** (`h06H`, `rTt` :68540). The order names the **stage** body,
  and the port's army has no per-unit attack order at all - the lane attack is the model's own
  (`advance`'s acquisition residual), and the story path is `EpisodeState`'s. Accepting the order as a
  no-op would state "this changes nothing" for a body the port's story model moves by its own rule, so
  it stays refused until the story path owns that answer.
* **`KillUnit` of the stage body** keeps refusing: killing the stage is the story's own completion
  path, not a unit death.

### 12.5 The three gate families, re-read on this tree (2026-11-17, after CP49)

This is the re-measure the batch was asked for: what each of `advance`, `story_portal` and `trait`
actually depends on now, and which piece lives **outside** the spell layer.

| family | what keeps it `Partial` | measured today | whose module |
|---|---|---|---|
| `advance` | (a) the hero model's three open items: the XP sources the port does not run (`QhF` :25281-:25336, `Mgo` :20712-:20723, the `Teo` copy :28832-:28835, `Cqt` :8764-:8785), proc/rider damage carrying no attack-type x defence-type factor with the hidden raid still on the stock 0.06 curve and `unit_dps` still reading the compat sentinel, and 46 of the 70 `H`-rows starting 0/0/0 over a non-hero parent; (b) the acquisition residual: the engine selects targets by `uacq` and walks a unit when `uacq > ua1r`, the env selects the nearest line unit within `ua1r` from its station. **Re-read 2026-11-17 by the `advance` batch (§14): (a) is closed - the four XP paths are wired or proven unreachable, the raid and the rider/royal procs are typed and read the map's 0.02 constant, the DPS reads the profile's weapon policy, and the 60 zero-attribute `H`-rows are the SLK's own answer; the only piece left in (a) is the 72 `SKILL_ROWS` rows' attack type. (b) stays, now measured: 134 of 1,408 rows are in the walk case and the lane model has no per-attacker position to walk from.** | the env's model is unchanged by this batch: the lane's own acquisition is still `ua1r`-nearest, and CP49's `dummy_acquire` answers a **script dummy's** acquisition (a spell-layer body the env never sees) - the two must not be read as one. The army's death route is new (`Caps::army_kill`) and *is* an `advance`-side model: a `KillUnit` on an army body now removes it. | **outside the spell layer**: (a) is `episode`/`hero`/`env` + map data, (b) is the env lane model. Neither is a spell-layer residual - no further handler can close `advance`. |
| `story_portal` | (a) `Def5` (the stage's magic-taken multiplier) has no **spell-typed** source at the stage: the modelled stage hits are `ua1t` attacks (piercing/other) and the one `attacker_skill` proc; the army's own engine damage abilities (bases `Apxf`, `Aroc`, `AHbh`, `Aspo`, `Aliq`, `AIfb`, `Atdg`, `ACbz`, `ACfb`, `AEfk`, `AHtc`, `AHtb`, `AOws`, `AOeq`, `ANcs`, `Afod`) are the missing half; (b) the engine pathfinding detail of the two walked story legs. | the spell layer's half is 236/272 handlers, 36 stopping; the stopping set's walls are the table above and none of them is a spell that reaches the stage - the handlers that do dispatch already send their `spells`-typed damage through `Def5` (`episode::tests::a_ported_map_handler_hits_the_player_five_stage_through_def5`). | split: (a) is **half spell layer** (the handlers' casts) and **half `episode`** (the army's engine damage abilities, which no handler owns); (b) is `story` (already on the grid; only the engine's search remains). |
| `trait` | the `A04M` writers (`lEt`/`hft`-driven) among the handlers that stop: the group mechanism is wired (CP44 presents `cO`), and `hft` walks the presented bodies (CP44's pin), so what is left is the writers' own bodies - `UnitAddAbility A0CA`, `fanofknives`/`purge`/`howlofterror`, `GetItemCharges`, `UnitCountBuffsEx`. | 236 of 272 handlers complete the 400-dispatch sample; 36 stop. Of the `A04M` writers the entry names, `h05B` (`CTt` :8386, the `A0CA` write and its sleep order) is clean as of this batch, and what still stops is the writer kit itself: `h067`/`h0AF` (`vUF` :73878, the `h04O` `Apiv` row), `h049` (`cHo` :37738, `h056`/`h05J`'s `AHpx`/`AHbh`), `h08M` (`sct` :69863, `h0CG`'s `AHpx`) and `h0CC` (`VPF` :31097, `h0CD`'s `AIcb`) - each one a dummy type the kit table does not admit. | **spell layer** (the writers' bodies), except the `A11Y` pulse, which is `episode`'s and modelled. The family cannot be closed by an `episode` change. |

**The one gate condition that is not the spell layer at all** is `advance`: its three residuals are the
env's hero arithmetic, the env's proc typing and the map's `H`-row attributes - the spell layer only
touches it through `SAMPLED_CLEAN`-counted handlers, and no handler can close it. `story_portal`'s
remaining engine-pathfinding item is `story`'s (already walked on `war3map.wpm`); its `Def5` item needs
**both** a spell-layer source and an `episode`-side army-ability model. `trait` is the only family whose
remaining work is entirely the spell layer.

### 12.6 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean ...` | 410 passed, 0 failed, 23 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 304 passed, 0 failed |
| `cargo check --workspace --locked` | finished |
| `spell_cp49_report`, all 272 handlers, `CP49_N=25` | `clean_prev=230 clean_now=238 added=[h02N, h04A, h04D, h05A, h05B, h06A, h088, h0AV] dropped=[]` |
| `spell_cp49_report`, the 43 §11.4 left, `CP49_N=100`, `CP49_SHORT_ONLY=1` | 43 measured, 7 finished, 36 remain |
| `spell_cp49_pin_slice` (the 272 x 400 pin, sliced) | every slice over indices 0-272 passed: 272 handlers measured, `order_ok=true`, no assertion failure - `SAMPLED_CLEAN` (236) is exactly what the pin measures and nothing dropped. Handlers 36 and 37 are the two whose machines need ~2 minutes each; they ran as one-handler slices. |

The pinned tests that moved with the truth are `spell::SAMPLED_CLEAN` (229 -> 236),
`spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` (`LAYER_CAPS == Caps::CP49`) and
`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` (six new timer starters -
`h02N`, `h04A`, `h04D`, `h06A`, `h088`, `h0AV` - for 131 of 236; six new buff landers, for 112 of 236;
and `h0CB`'s 290 `KillUnit of an army body` rollbacks gone from the residual map).

## 13. Checkpoint 50 (2026-11-17): the visibility booleans, the orb's armour penalty, the damage-carrying bash, and `summonphoenix`

`Caps::CP50` settles five dummy-kit classes and **eleven handlers finish: 236 -> 247**. Three of the
four `trait` family's `A04M` writers are among them, and the fourth (`h0CC`) is the fifth class.
Nothing dropped: the 272 x 400 pin was measured in slices over every index (34 slices, `order_ok=true`
in each, no dispatch raised an error), so `SAMPLED_CLEAN` (247) is exactly what the pin measures.

### 13.1 The five answers

| answer | what it is | evidence |
|---|---|---|
| `Caps::ghost_rows` (`MapData::spell_armed_dummies`) | the two visibility bases, `Agho` ("Ghost") and `Apiv` ("Permanent Invisibility"), are admitted as markers. The only field of them the port prices is `Gho1` (`ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS`, vendor/common.j :10340; `AbilityMetaData.slk` `data` 1, `type` bool, `useSpecific` exactly `Agho,Apiv`): a row writing 0 means the engine picks no target for the body, so `ArmedDummy::auto_acquire` is false and `acquire_unordered_dummies` leaves it standing. `Gho2`/`Gho3` are morph immunity and the building-block rule, and no body of this map reads either. | the sheet + common.j + the base rows; map half: `h04O`'s `A0DA` (`Gho1` 0), `h05J`/`h085`/`h0A9`/`h086`'s bare `Agho` |
| `Caps::bash_damage` | an `AHbh` row whose proc **carries damage** is admitted as a write and as a kit row; `EpisodeState::run_script_attackers` already prices `Hbh2` (multiplier) and `Hbh3` (flat bonus) beside the stun | `engine-external:bash` (Warsmash `generalPassives`) |
| the base-row reading of `spell_bashes` | the four numbers resolve **base-then-row** (base `AHbh`: chance 20, multiplier 0, bonus 25, stun 2/1), because a `war3map.w3a` entry stores only its modifications | `engine-external:ability-data-rows` (Step43's rule) + CASC `AHbh` |
| `ORDER_ONLY_BASES` + `("AHpx","summonphoenix")` | "Blood Mage - Phoenix" is an instant, no-target hero active whose whole payload is its cast (`UnitID1` `hphx`), so a unit carrying one does nothing until ordered | Hive 350361 (`summonphoenix` 852489 <-> `AHpx`), Hive 250801, Warsmash `CAbilitySummonPhoenix`; the map's 571 `Issue*Order` sites hold no `summonphoenix` |
| `Caps::orb_corruption` + `MapData::spell_orbs` | an `AIcb` ("Orb of Corruption") row: `Idic` ("damage") added to the swing and `Iarp` (`ABILITY_ILF_ARMOR_PENALTY_IARP`) as a `-Iarp` armour delta for `adur`/`ahdu`, on an **ordered** swing only | Tasyen's 1.31.1 field test (Hive pastebin b2769ab7), wc3-ts-declarations, the base row and its item tooltip, Hive 340840 for the non-stacking and the ordered-only rule |

Two more widenings came along: an `Apxf` row in a **kit** is placed (the volley is priced since
checkpoint 47) and a carrier with **no timed life** fires to the episode's horizon
(`Caps::phoenix_no_life`) - the reading checkpoint 44's `dummy_attack` and checkpoint 39's aura
carrier already take.

### 13.2 What it moved (`spell_cp50_report`, n=100, `Caps::CP50` next to `Caps::CP49`)

| handler | body | prev -> now | what finished it |
|---|---|---|---|
| `h067`, `h0AF` | `vUF` :73878 | 78/78 -> **400** | `h04O`'s `Apiv` row (`Gho1` 0) |
| `h049` | `cHo` :37738 | 66 -> **400** | `h056`'s `AHpx` (order-only) and `h05J`'s `Agho` + `A0J4` bash |
| `h08M` | `sct` :69863 | 72 -> **400** | `h0CG`'s `AHpx` |
| `h0CC` | `VPF` :31097 | 0 -> **400** | `h0CD`'s `AIcb` orb |
| `h039` | `eFF` :49921 | 386 -> **400** | `h07F`'s `A051` + `A07E` bash (base chance 20) |
| `h042`, `h0A8` | `qFF` :65379 | 378 -> **400** | `h085`/`h0A9`'s `Agho` |
| `h05A` | `put` :65051 | 392 -> **400** | `h079`'s `A0NM` (a multiplier-only bash) |
| `h084` | `xsF` :77555 | 0 -> **400** | `h086`'s `Agho` |
| `h01Z` | `RGo` :25925 | 364 -> **400** | `e01C`'s `A0FE` kit and the no-timed-life reading |

The whole-table short scan at n=100 is `clean_now=11 added=[h01Z, h0CC]` over the 36 the previous
checkpoint left; the eleven above are the additions (the column is the sample's own count, so the
first five show as depth moves there and as finishes at 400).

**The 25 that remain** (`n=100`, `CP50_SHORT_ONLY=1`):

| wall | handlers | count |
|---|---|---:|
| `purge` (the base buff `Bprg`'s movement factor) | `H096`, `H0BN`, `h02V`, `h03C`, `h04J` | 5 |
| `blizzard` (base `targs1` `_`, no `atar` on any row) | `H08B`, `H08V`, `h01P` | 3 |
| `stampede` (`Nst*` in no registered sheet) | `H08U`, `H0C1`, `h03G` | 3 |
| `clusterrockets` (`Ncs*`) | `H0AM`, `h04P` | 2 |
| `silence` (`Nsi1` 0 vs Warsmash's four unconditional disables) | `h08R` | 1 |
| `UnitAddAbility` (`A0SL` `Nbr1`, `A086`/`A03O` `ACfl`) | `H099`, `H0C9`, `h00Q`, `h024` | 4 |
| `SetUnitX` of a lane row | `H090`, `h021`, `h02U` | 3 |
| a dummy whose kit is a row the port does not price | `h040` (`\0\0\0\0`), `H0CO` (`h0CP`) | 2 |
| `IssuePointOrderLoc move` to a dummy | `h04B` | 1 |
| `IssueTargetOrder attack` to a world unit (the stage body) | `h06H` | 1 |

### 13.3 The `trait` family, re-read

`h067`/`h0AF`, `h049`, `h08M` and `h0CC` were the four `A04M` writers checkpoint 49 §12.5 named as
the family's whole remaining spell-layer work, and all four dispatch all 400 times now. What is left
in the family is **not** the spell layer, and it was already recorded:

* the engine's own group order inside `GroupEnumUnitsInRangeOfLoc` (the blast takes its targets in
  line order), and the blast's HP change landing at the next combat tick;
* `Hive`-scale residuals the `trait` entry of `audit.rs` lists (the buff strip, the `A04M`-scaled
  damage formulas beside the writers, and the `UseTrait` book's own rows).

So the family's spell-layer blocker list is empty; the gate itself still refuses on the residuals
above, which is why `EXPECTED_OFF_GAPS` is unchanged. **Closing the gate is not this batch's claim.**

### 13.4 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 414 passed, 0 failed, 30 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 304 passed, 0 failed (compat untouched: the new numbers are policy-only) |
| `cargo check --workspace --locked` | finished |
| `spell_cp50_report`, the 36 checkpoint-49 left, `CP50_N=100`, `CP50_SHORT_ONLY=1` | 36 measured, 11 finished, 25 remain |
| `spell_cp50_pin_slice` (the 272 x 400 pin in slices) | **34 slices covering indices 0-272**: 272 handlers measured, `order_ok=true` in every slice, no assertion failure, no dispatch error. Index 36 and 37 ran as one-handler slices (they are the two machines that need ~2 minutes each) |

## 14. The `advance` batch (2026-11-17, `feat/advance-gate-hero-and-combat`)

This batch ran on a clean checkout beside the CP50 spell lane (which merged to `main` while this batch ran, and moved `SAMPLED_CLEAN`
236 -> 247) and touched only the `advance` family's
own modules: `episode`'s hero/proc/raid arithmetic, `env`'s fusion and mission bodies, `unit`'s base
rows, and `hidden`'s target rawcodes. No handler and no cap moved: `spell::SAMPLED_CLEAN` stays at what CP50 left it (247).

### 14.1 The four XP paths

| path | what it does | port |
|---|---|---|
| `QhF` :25281-:25336 | Vegapunk summon: `WJ[p]+2` (`:25335`), `AJ[p]+1` (`:25337`); `h0o` (`:53501`) pays `1+WJ[p]` per lane death | `EpisodeState::hero_vegapunk_summon` (`hero_wj`/`hero_aj`), read by the p0o branch. `env::handler_tests::the_vegapunk_tail_raises_the_per_kill_group_xp` pins 1 -> 3 per death |
| `Mgo` :20712-:20723 | 모리아 ticket: gold/wood/`hUt`, then `ForGroup(cO[gv[Ygo]],dl)` (`:20722`); `dl` is `ego` (`:79403`) = `AddHeroXP(GetEnumUnit(),$fa,true)` (`:50826`) = 250 XP | `Mission::group_xp` 250 paid by `pay_mission_reward`, 모리아's row only (`env::handler_tests::the_moria_ticket_pays_the_group_two_hundred_and_fifty`) |
| `Teo` :28743-:28751, :28832-:28835 | 니카 `ET02` body: once, capture the first `H099`/`H0B2`/`H0B3` hero's `GetHeroXP` and `GetHeroStatBJ(...,false)`; after the recipe, `SetHeroXP(Zeo,Xeo,false)` + three `ModifyHeroStat ... SET` on the created unit | `EpisodeState::teo_capture`/`teo_restore_into`, run by `fuse_recipe` before `fuse_one` (capture) and by `on_fusion` (restore), policy profile only (`env::handler_tests::the_nika_fusion_restores_the_captured_hero_snapshot`). Residual: the engine's `GroupEnumUnitsOfPlayer` order is unregistered, so "the first such hero" is army order here |
| `Cqt` :8764-:8785 | 패스트 유니크: `GetUnitAbilityLevel(FirstOfGroup(vI),$41304239)>0 and Dk<8` (`:8771`) pays one `e018` and `AA+1` | **unreachable, not modelled.** `A0423` occurs in no object row (0 in `w3u`/`w3a`/`w3t`/`w3h`/`wts`) and no `UnitAddAbility` site writes it; the five script sites are four reads plus the sell registration `call Kdt(12,$41304239,mWt)` (`:83546`). The condition cannot hold, so the `AA+1` it would bank (`CQF`'s `270*AA`) never runs |

`EpisodeState::fast_unique_done` remains a declared, never-written field because of that; it is left in
place rather than removed, so no serialised fingerprint moves.

### 14.2 The raid, the procs and the weapon policy

* `episode::unit_dps_with(map, raw, levels, policy)`; `unit_dps` keeps `PythonCompat`.
  `EpisodeState::weapon_policy()` is the one place the profile picks a policy, and `make_unit` reads it
  too, so one unit cannot fight at two weapon readings in one state. `env::hidden` and `env::story_attack`
  both use it.
* `hidden::HIDDEN_RAWS` gives each hidden target's object-data rawcode (`n00E`/`n00F`/`n00G`/`o02N`/
  `n002`/`n00C`/`o02Q`, destructables `B004`/`B005`/`B008`), so `MapData::type_multiplier` can read the
  raider's `ua1t` against the target's `udty`. `MapData::type_multiplier_kind` takes the attack type
  directly, for a call site that names one.
* The raid reduces with `misc::armor_multiplier_with(armor, map.misc.defense_armor())` (0.02) under a
  policy run and with the stock 0.06 under `compat`; `compat` also keeps the sentinel DPS and no typing,
  so the golden replay is bit-identical.
* `proc_amount_typed(amount, armor, damage_type, k, type_factor)` is `proc_amount_with` plus the attack x
  defence row. Typed sites: the `A0II` rider (`CPF` :8190, NORMAL/UNIVERSAL) and the royal `A0IW` proc
  (`sPo` :69689, CHAOS/UNIVERSAL). Both are autonomous-only branches.
* Still open: the 72 `SKILL_ROWS` proc rows record only their `DAMAGE_TYPE_*`; a value+radius walk over
  the script does not resolve their `ATTACK_TYPE_*` (the damage is often an expression such as
  `I2R(LoadInteger(RR,0,...))*550000.`, and where a literal matches, several call sites disagree), so
  they keep the 1.0 factor instead of a guessed type. A destructable target keeps 1.0 as well: its
  armour type lives in `war3map.w3b`, which the port does not read.

### 14.3 The `H`-rows

`war3map.w3u` has 70 upper-case rawcodes: 50 `hrif`, 10 `hfoo`, 10 `Hvwd`. Ten rows write
`ustr`/`uagi`/`uint` (all of them `Hvwd` children); 48 `hrif` children write only `ustp`/`uagp`/`uinp`
(one 0.85, two 0.21) with the map's `upra`; 2 `hrif` children and all 10 `hfoo` children write neither.
The base rows they inherit carry `-` in all six attribute columns and `Primary` `_` in CASC
3.0.1.24371 `Units/UnitBalance.slk`, and `unit::BASE_HERO_ROWS` now states all 16 parents row by row
(`Hvwd` 18/19/15 +1.9/1.5/2.6 AGI, the other 15 as 0/0/0 with no primary) instead of relying on an
absent-row fallback. `episode::tests::the_hero_rows_split_into_the_attr_carrying_and_the_parent_zeros`
pins the split, the gains, the primary and the base rows.

### 14.4 `uacq`: the review

The engine acquires at the unit's `uacq` and walks it when `uacq > ua1r` (`engine-external:jassdoc-acquire-range`,
`engine-external:helper-uniteditor`). Measured on this map (`war3map.w3u` + the 16 base rows):

| rows | `uacq` vs `ua1r` |
|---|---|
| 853 of 1,408 | no weapon at all (`rangeN1` `-` through the parent) - nothing to acquire |
| 318 | equal |
| 134 | `uacq > ua1r` (the walk case) |
| 103 | `uacq < ua1r` |

The player pool's 435 armed rows split 318 / 87 / 30 the same way, and the map's own line units
`h001`-`h009` write both to 420, so the wave lane's own bodies never exercise the walk. It is not
modelled: the lane model attacks from a station and has no per-attacker position, so the walk has no
term to land in (`Caps::dummy_acquire` answers only a script dummy's acquisition, which is a different
body). The residual therefore stays recorded, now with its size.

### 14.5 Verification (this batch)

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 420 passed, 0 failed, 31 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 304 passed, 0 failed |
| `cargo check --workspace --locked` | finished (one pre-existing `proc_amount` dead-code warning) |

Two existing tests were re-based on the new truth rather than worked around:
`env::handler_tests::hidden_raids_charge_cited_travel_only_under_autonomous` now pins the travel clock
(the carried remainder is `travel - round`) instead of comparing cross-profile damage, which is no longer
comparable now that typing and the armour constant differ too;
`env::handler_tests::story_attack_deals_one_step_of_damage_not_one_round` computes its expected step
with `unit_dps_with(..., weapon_policy())`, the same reading the action now uses.

## 15. Checkpoint 51 (2026-11-17): the army body's own engine damage abilities

This is the `episode` half §12.5 named for `story_portal`: "the army's own engine damage abilities (bases
`Apxf`, `Aroc`, `AHbh`, `Aspo`, `Aliq`, `AIfb`, `Atdg`, `ACbz`, `ACfb`, `AEfk`, `AHtc`, `AHtb`, `AOws`,
`AOeq`, `ANcs`, `Afod`) are the missing half" of the `Def5` residual. The batch asked for all sixteen to be
walked and for every one the map data and the registered engine evidence price **honestly** to be put on
the episode's swing path.

### 15.1 The sixteen, one by one

Counts are from `war3map.w3a` (1,683 rows) and `war3map.w3u` (1,408 types). **Carriers** is the number of
unit rows whose own `uabi` names a row of that base; **army** is the same count restricted to the map's
army shape (a `hrif` child, the base every player body is built on).

| base | AbilityData name | rows | carriers | army | what fires it | decision |
|---|---|---:|---:|---:|---|---|
| `Aliq` | Liquid Fire | 4 | 3 | 3 | on attack, no order (no `acdn`/`amcs`/`acas` on any row) | **priced** (channel) |
| `Aspo` | Slow Poison | 5 | 6 | 6 | on attack, no order | **priced** (channel) |
| `AHbh` | Bash | 132 | 140 | 139 | on attack (`Hbh1` % chance), a pre-damage listener | already on the swing (`map.hits`, `DATA_SKILLS`) |
| `Aroc` | Rocket Attack | 12 | 12 | 12 | on attack: the map's rows write `Efk1`/`Efk2`/`Efk3`, i.e. the multi-target fields | already on the swing (`map.multis`, `data_multi`) |
| `Apxf` | Phoenix Fire | 6 | 4 | 2 | self-fired volley every `acdn` inside `aare` | refused: a **point** channel, see 15.4 |
| `AIfb` | Orb of Fire | 1 | 1 | 1 | on attack (orb) | refused: flat attack bonus + splash, see 15.4 |
| `Atdg` | Tornado Damage | 2 | 2 | 2 | periodic area damage | refused: no per-body area tick for an army carrier |
| `ACbz` | Blizzard | 1 | 1 | 0 | an order (`acdn`/`amcs`/`acas` written) | refused: an order the episode never issues |
| `ACfb` | Fire Bolt | 5 | 3 | 3 | an order | refused: same |
| `AEfk` | Fan of Knives | 8 | 5 | 4 | an order | refused: same |
| `AHtc` | Thunder Clap | 6 | 5 | 4 | an order | refused: same |
| `AHtb` | Thunder Bolt | 17 | 11 | 3 | an order | refused: same |
| `AOws` | War Stomp | 4 | 3 | 3 | an order | refused: same |
| `AOeq` | Earthquake | 1 | 1 | 0 | an order | refused: same |
| `ANcs` | Cluster Rockets | 5 | 2 | 0 | an order | refused: same |
| `Afod` | Finger of Death | 2 | 1 | 1 | an order | refused: same |

The split is a property of the rows, not a judgement call: the nine actives are exactly the bases whose
map rows write `acdn` **and** `amcs` (`ANcs` writes the mana cost on all five), i.e. abilities with a
cooldown and a mana price, which the engine only runs from an order. The seven that write neither fire
themselves. `Apxf` is the one that writes `acdn` without `amcs`: a self-fired volley with its own cadence,
which §11/CP47 already models for a **script dummy** carrier (`Caps::phoenix_fire`).

### 15.2 What the two priced bases are, number by number

Both are **per-second channels on the body the carrier struck**, and both numbers are named twice over:

| base | number | common.j | the map's own row | the base row (`engine-external:ability-data-rows` mirror) |
|---|---|---|---|---|
| `Aliq` | `liq1` | `ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_LIQ2` (:9211) / `..._ATTACK_SPEED_REDUCTION_LIQ3` (:9216) name the *slows*, so `liq1` is the damage | `A0EG` `liq1` 150 - tooltip "공격시 매초마다 150 마법데미지 / 지속시간 3초" | `Aliq` DataA1 8, **Dur1 3**, Cast1 0, Cool1 0, Cost1 0, BuffID1 `Bliq` |
| `Aspo` | `Spo1` | `ABILITY_RLF_DAMAGE_PER_SECOND_SPO1` (:8661) spells it out; `SPO2`/`SPO3` are the two slows | `A0FF` `Spo1` 2,500 with `adur` 4 - tooltip "4초간 초당 2500 마법데미지" | `Aspo` DataA1 4, **Dur1 5**, Cast1 0, Cool1 0, Cost1 0, BuffID1 `Bspo,Bssd` |

The damage **type** is Hive 316271's tested table (`engine-external:ability-damage-type`): `Liquid Fire` is
*Fire* and `Slow Poison` has a damage-type row of its own, both "Same as … bypasses Armor". So the port lands
each tick as ability damage - `ATTACK_TYPE_NORMAL` (`spell::ATTACK_TYPE_SPELLS`, "Spell-damage is
`ATTACK_TYPE_NORMAL`", common.j :27294) with `DAMAGE_TYPE_FIRE` (8) or `DAMAGE_TYPE_SLOW_POISON` (23,
common.j :2353) - and `episode::spell_damage` prices it with the attack x defence table and **no** armour,
exactly the way every scripted cast's damage is priced.

The map writes no `adur` on any of its four `Aliq` rows and on two of its five `Aspo` rows (`A0GI`,
`A15I`), so those take the base row's `Dur1` (3 s and 5 s) - the base-then-row reading
`spell_bashes`/`spell_orbs` already take. The map's own tooltips agree on both: `A0EG`'s "지속시간 3초" and
`A15I`'s "5초 동안 … 초당 85만 마법데미지". Nothing else is filled in: a row that does not write its damage
field is dropped, not given the base's 8/s or 4/s.

### 15.3 Where it lands

| what | how |
|---|---|
| the table | `episode::build_army_abilities` (`MapData::army_abilities`), the sibling of `build_data_skills`: per unit row, the `uabi` rows on a priced base, at level 1, with `atar` split for the targeting check |
| the firing | `RoundCombat::tick`, right after the swing: the **army** body's own `uabi` list fires each priced row on the body that swing struck (the lane row, or the stage) |
| the targeting | `episode::army_ability_allows` -> `spell::targets_allow_parts`, the categorised `atar` check a scripted cast uses, over the target's object data (`MapData::spell_classes`) |
| the pricing | `RoundCombat::spell_apply` - the same function every dispatch's `Effect::Damage` goes through - so `A04Q`/`A04R`, the berserk buff and the ethereal table are the ones every ability hit takes |
| the channel | `SpellDot` (CP45's acid channel machinery) via `EpisodeState::army_ability_channel`: one tick per second from one second after the hit, until `adur`/the base duration; a second hit **refreshes** the channel (one `abuf` per body) instead of stacking |
| the stage's `Def5` | `spell_apply`'s stage arm calls `damage_story_at(dealt, IncomingAttack::Magic)`, and `IncomingAttack::Magic` is `A04Q`'s `Def5` column |

`story_portal`'s `Def5` item is therefore **closed as a map-data gap**: the stage now takes spell-typed
damage from the map's own ability rows (`episode::tests::
liquid_fire_is_a_map_data_spell_source_at_the_stage_and_def5_scales_it`,
`..._slow_poison_ticks_once_a_second_and_a_second_hit_refreshes_it`,
`..._liquid_fire_lands_on_the_lane_row_with_no_armour_term`). The profile gate is the customary one: the
whole term is `autonomous` only, so the compat golden replay does not move.

One residual inside this batch moved with it: CP45's stage channel ignored its own `key`, so a DoT started
on one stage body would have ticked on the next one after a completion. It now ends when the live stage is
not the body it was started on (`run_spell_dots`, `stage_body_key`).

### 15.4 The fourteen that are not priced, and why (fail-closed)

* **Nine actives** (`ACbz`, `ACfb`, `AEfk`, `AHtc`, `AHtb`, `AOws`, `AOeq`, `ANcs`, `Afod`): the engine runs
  them from an order. The episode's action set has no cast, and the map's own cast sites order its
  script-created dummies and helpers, not the player's bodies. So an active on an army body deals nothing
  **in this episode** - a property of what the episode does, not of the engine, and recorded as such rather
  than modelled as damage nobody orders.
* **`Apxf`** (2 army carriers: `h017` `A0EA` 150 at 0.2 s, `h043` `A0GZ`/`A0H0` 132,500 at 2.13 s in 755,
  `e03G` `A0H2` 53,000 at 0.33 s): the volley is fired from the **carrier's own point** at every body
  inside `aare`. The port has that shape for a script dummy (`Caps::phoenix_fire`, CP47) because the dummy
  has a point; an army body's own point is `Attacker::position` (fed by `advance_positions` under a player
  order), and the volley's radius would have to be measured against the lane line and - for the stage -
  against a body the story model holds no distance to. Recorded, not guessed.
* **`AIfb`** (1 carrier, `h02D` `A03T`: `Idam` 2,500, `Iob5` 1, `aare` 225): an orb's flat bonus rides the
  carrier's own attack (transparent to the swing), and Hive 316271 puts only the **splash** outside
  `DAMAGE_TYPE_NORMAL` ("Orb of Fire (splash only) … Universal"). The splash needs the neighbours of the
  struck body in 225 - the lane line has them, the stage has none - so it is recorded rather than priced
  on half the paths.
* **`Atdg`** (2 carriers, `h03P` `A0BQ` 20,000 and `h04J` `A0WJ` 100,000, both `Tdg1` at `aare` 900/750):
  a periodic area tick. The episode has no per-army-body area tick (the army's own position is one anchor,
  `EpisodeState::army_xy`), so the channel has nothing to count bodies in. Recorded.
* **`AHbh`** and **`Aroc`** are the two bases that already ride the swing, and they stay there: bash's
  `Hbh1`/`Hbh2`/`Hbh3` are `map.hits` (chance, multiplier, bonus - `DATA_SKILLS`), Aroc's `Efk3`/`aare` are
  `map.multis`. **A note on the bash bonus and the damage-type table**: Hive 316271 puts `Bash` in its
  *Force* row ("Same as Magic", armour-bypassing), while `engine-external:bash`'s Warsmash listener adds
  `Hbh3` to the swing's own damage. The two registered sources disagree about that number's type, so the
  batch leaves the bonus where it has been since the first `DATA_SKILLS` port - on the swing, at the
  carrier's own attack type - and records the disagreement instead of choosing a side. It is an open item
  for whichever batch takes the army's swing typing next; nothing in this checkpoint depends on it.

### 15.5 Verification (this batch)

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 426 passed, 0 failed, 31 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 305 passed, 0 failed |
| `cargo check --workspace --locked` | finished (one pre-existing `proc_amount` dead-code warning) |

New pins: `episode::tests::the_army_engine_damage_abilities_are_the_rows_the_map_gives_them`,
`an_army_ability_lands_only_where_its_targets_allowed_says`,
`liquid_fire_is_a_map_data_spell_source_at_the_stage_and_def5_scales_it`,
`slow_poison_ticks_once_a_second_and_a_second_hit_refreshes_it`,
`an_army_swing_arms_the_poison_channel_on_the_stage_it_struck`,
`liquid_fire_lands_on_the_lane_row_with_no_armour_term`.

## 16. The path search, re-read (2026-11-17, checkpoint 51)

§12.5's `story_portal` item (b) was "the engine pathfinding detail of the two walked story legs". The port
already walks `war3map.wpm` (`story::story_route_walk_on` charges 2,922.3465 units for
`lc`->`Sc` + `jc`->`Oc`); this batch asked what of the **engine's own search** is still missing there.

**What changed.** The search under `PathGrid` was a breadth-first sweep, which minimises the number of
*steps* - a staircase of orthogonal steps and a diagonal shortcut cost the same to it. It is now an A*
search in the grid's own metric: one orthogonal step costs 1, a diagonal `sqrt(2)` (`STEP_COST` /
`DIAGONAL_COST`, integer millionths so two candidates can never tie on float rounding), with the octile
distance as the heuristic. That makes the module's own title - "deterministic shortest paths over it" -
true, and the property is pinned by
`pathing::the_search_returns_the_walk_with_the_least_distance`, which compares the returned chain's world
length against a plain Dijkstra over the same neighbour rule on a synthetic 30x30 grid (it fails against
the old breadth-first search, so it is a real pin and not a restatement).

**What did not change, and that is the finding.** Every measured corridor is bit-identical:
`lc`->`Sc` 2,491.8305349728957, `jc`->`Oc` 430.5159695063587, `Dc`->start 1,873.472748770498,
`Dc`->`lc` 2,183.852318837717, and the story total 2,922.3465044792547. The distance these legs charge is
set by the **straightener**, not by the search rule: with a 64-cell lookahead over the same corridor, the
chain's staircase never survives into the polyline. So the port's own measurement was already at its
optimum, and the remaining item is exactly what §12.5 said it was - the **engine's** search, its collision
radius, its crowding and its repath - none of which any member file encodes. The story's "engine
pathfinding detail" residual therefore stays, now with its own boundary drawn: the port charges the
shortest 8-way walk over `war3map.wpm` that a body can actually take (corner-safe diagonals, straightened),
and the engine's route over the same grid remains unclaimed.
## 17. Checkpoint 52 (2026-11-17): the undefined rawcode, a lane row's own position, a self aura, two bash rows, a marching dummy, and two payloads

`Caps::CP52` prices eight walls and **twelve handlers finish: 247 -> 259** (247 is the `cp51`
spell-tree count checkpoint 50 left; the `advance`/`cp51` batch that merged first moved nothing in
this family). Seven of the eight widen
natives `WORLD_NATIVES` already lists, so no name is added; each is registered in
`docs/engine-external-evidence.md`. Nothing dropped: the 272 x 400 pin was measured in slices over
every index (`order_ok=true` in each, no dispatch raised an error), so `SAMPLED_CLEAN` (259) is
exactly what the pin measures.

### 17.1 The eight answers

| answer | what it is | evidence |
|---|---|---|
| `Caps::undefined_create` | `CreateUnit`/`CreateUnitAtLoc` of the **empty rawcode** makes no unit and answers null, and `SetUnitPathing` of a null unit is the engine's own no-op. The map's `iJt` (:36708) reads `mv[R2I(uacq)-2]`, a **negative** array index for a body whose `uacq` is 0-2, and a JASS read below 0 answers element 0 which `G9o` never writes. | Hive 236196 ("'du00' isn't any valid object, so it returns null"); the Troll-Brain `IsUnitTypeId` library (worldedit.free.fr 76329) tests a rawcode exactly by `CreateUnit(...) != null`; the map's own `mv` array |
| `Caps::lane_position` | a lane row's `SetUnitX`/`SetUnitY` is carried as an **across-track offset** from its track point: `EpisodeState::spell_offsets` beside `LaneRow::position`, read by `lane_point` at the presentation, a cast's distance, an aura's coverage and a swung dummy's range. The map's write is a per-tick **slide** (`WMF` :32054-:32057), deliberately off the track. | common.j :16905/:16920 ("low level call ... ignores all pathing"); the map's own arithmetic (`GetUnitX(u)+delta`) |
| `Caps::self_attack_aura` | an `AOae` row whose every level has `Oae1` 0, a positive `Oae2`, and an `atar` naming `self` and no ally is priced on the **carrier's own swing**: `ua1c / (1 + Σ Isx1) / (1 + Oae2)`. The map's `A1CU` (on `h0CP`) is `aare` 1, `Oae2` 0.07-0.42 over six levels, `atar` "air,invulnerable,self,ground". | Tasyen's field test (`Oae1` Move Speed, `Oae2` Attack speed) + the row |
| `Caps::multi_bash` | a carrier may hold **more than one** `AHbh` row and the swing rolls each of them (`Effect::ScriptAttack.bashes`). `h0BH`'s `A13R`+`A13P`, `h0BI`'s `A13Q`+`A13O` and `h07I`'s `A0RM`+`A0RQ` are the shape checkpoint 50 refused. | Warsmash `generalPassives.json` registers one listener per passive instance; Hive 350361's bash table lists the rows as separate abilities |
| `Caps::dummy_march` | `IssuePointOrder*("move",point)` to a script dummy walks it: `VmState::marches` keeps (from, to, speed, start) and `advance_marches` charges the straight line at the dummy's own speed before each timer call. A 0-speed dummy never arrives. | Warsmash `CBehaviorMove`/`CBehaviorMoveIntoRangeFor`; common.j's point-order natives |
| `Caps::purge` | `Aprg`: the dispel loop (every buff the port holds, both polarities) and, on a **hostile** body, the row's own slow - `Prg1` 6 as a remaining-speed divisor (1/6, a 0.8333 reduction), `Prg4` seconds of full stop, lerped back to 0 over `adur`. | OpenWarcraft3's Purge contract (`games/warcraft-3/purge/`); Tasyen's `Prg1`-`Prg6` field names; the map's four rows |
| `Caps::cast_range_stand` | a **unit-target** order past `aran` to a caster that cannot move: the order stands and the cast never happens (the checkpoint-49 point-cast reading, widened). `h04V` (speed 0) is ordered to purge a body 10,009 units away from a 9,999 `aran`. | the checkpoint-49 Warsmash pair; the map's own site |
| `Caps::blizzard` | `AHbz`: `Hbz1` waves of `Hbz2` damage, `Hbz5` DoT, `Hbz6` cap. The two rows the handlers place (`A097`, `A0I9`) write `Hbz2` 0, `Hbz5` 0 and `Hbz6` 0 - two waves that deal nothing - so the cast answers true and no number moves. A damaging row (`A03N`) keeps refusing. | Tasyen's `Hbz1`-`Hbz6` field names (`useSpecific` exactly `AHbz,ACbz,ANrf,ACrf`); the map's rows |

Two widenings that are not new fields: `MapData::spell_dummy_kits` now admits a **stat-free `AId1`
row** beside an active (`MapData::noop_rows`, the checkpoint-40 reading), which is what places
`e099` once its `A097` is a cast; and `MapData::spell_self_auras` is a table rather than a gate on
the area-aura one.

### 17.2 What it moved (`spell_cp52_report`, n=100)

| handler | body | prev -> now | what finished it |
|---|---|---|---|
| `H090` | `xpF` :77495 | 346 -> **400** | a lane row's `SetUnitX`/`SetUnitY` (its timer's slide) |
| `h02U` | `wAF` :74534 | 346 -> **400** | the same |
| `h021` | `upF` :72287 | 374 -> **400** | the same |
| `H0CO` | `dEo` :38823 | 392 -> **400** | `h0CP`'s `A1CU` self attack-speed aura (creation, level write and swing) |
| `h04B` | `FFF` :11827 | 192 -> **400** | `h0BH`'s two bash rows and the `e0J8` dummy's `move` order |
| `H096`, `H0BN` | `gJo` :52664 | 336 -> **400** | `purge` and the zero-speed caster's standing order |
| `h02V` | `ysF` :78591 | 0 -> **400** | `purge` |
| `h03C` | `xJo` :76732 | 348 -> **400** | `purge` |
| `h04J` | `gfo` :53124 | 360 -> **400** | `purge` |
| `H08B`, `H08V` | `PYo` :24434 | 0 -> **400** | the zero-damage blizzard and the stat-free `AId1` row in `e099` |

Nothing dropped: the whole-table scan at n=25 is `clean_prev=248 clean_now=259 added=[H08B, H08V,
H090, H096, H0BN, h021, h02U, h02V, h03C, h04B, h04J] dropped=[]` (H0CO is clean at 25 dispatches
under both configurations and finishes only at 400).

### 17.3 The 13 that remain (`n=100`, `CP52_SHORT_ONLY=1`)

| wall | handlers | count |
|---|---|---:|
| `stampede` (`Nst*` in no registered sheet) | `H08U`, `H0C1`, `h03G` | 3 |
| `clusterrockets` (`Ncs*` in no registered sheet) | `H0AM`, `h04P` | 2 |
| `silence` (`Nsi1` is a **flags** field, 0 on the map's row) | `h08R` | 1 |
| `blizzard` with damage (`A03N`: `Hbz2` 4000) | `h01P` | 1 |
| `UnitAddAbility` (`A0SL`'s `Nbr1`, `A086`/`A03O`'s `ACfl`) | `H099`, `H0C9`, `h00Q`, `h024` | 4 |
| a `MultiboardGetItem` in a timer (`h040`'s own machine) | `h040` | 1 |
| `IssueTargetOrder attack` to a world unit (the story's stage body) | `h06H` | 1 |

What each still needs, stated rather than guessed:

* **`stampede` / `clusterrockets`**: Tasyen's field test lists `Nsi1`-`Nsi4` (silence) but **no**
  `Nst*` or `Ncs*` row, so the meaning of the numbers the map writes (`Nst1` 4-10, `Nst3` 0,
  `Nst4` 285-450; `Ncs1` 0, `Ncs2` 0.14-0.2, `Ncs3` 10-28, `Ncs6` 2.0-2.1) is not stated by a
  registered source. The `ANst` rows spawn beasts the port has no march for, and `A0BZ`'s level 1
  carries a 500 mana cost a dummy cannot pay.
* **`silence`**: `Nsi1` is a **silenceFlags** field (Tasyen), not a boolean: the map's `A0YU` writes
  0, i.e. no flags at all, while Warsmash's silence behavior adds four unconditional disables. The
  field's own name and the reimplementation still disagree, and a silence has no term in a port whose
  lane rows cast nothing.
* **the damaging blizzard**: `A03N` writes `Hbz2` 4000 with a 7,000,000 cap; the inter-wave interval
  is the engine's own and the bodies a base `targs1` of `_` allows are unnamed.
* **the three `UnitAddAbility` rows**: `A0SL` (`ANbr`, `Nbr1` 70,000 - a fraction and a flat amount
  still differ by five orders of magnitude), and `A086`/`A03O` (`ACfl`, whose code `ANfl` **does**
  carry `Ocl1`/`Ocl2` per Tasyen's `useSpecific`, so the rows are legitimate - but the cast is a
  travelling forked wave whose cone geometry and per-target order no registered source states).
* **`h040`**: its 6 remaining rollbacks are a `MultiboardGetItem` inside its own timer machine - a
  presentation object the port does not model, outside the spell layer's walls.
* **`h06H`**: unchanged from checkpoint 49 - the order names the story's stage body, and the port's
  army has no per-unit attack order.

### 17.4 The `trait` family, re-read

Nothing in this batch moves the family's own walls: the four `A04M` writers checkpoint 50 named are
still the whole spell-layer list and all four still dispatch 400 times. What is left in `audit.rs`'s
`trait` entry is unchanged - the engine's own group order inside `GroupEnumUnitsInRangeOfLoc`, the
blast's HP change landing at the next combat tick, and the Hive-scale residuals (the buff strip, the
`A04M`-scaled damage formulas beside the writers, the `UseTrait` book's rows). **Closing the gate is
not this batch's claim.**

### 17.5 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 428 passed, 0 failed, 34 ignored (on the rebased tree, after the `advance`/`cp51` batch merged) |
| `cargo test -p or-ordr-core --test scenarios` | 305 passed, 0 failed (compat untouched: the new numbers are policy-only) |
| `cargo check --workspace --locked` | finished |
| `spell_cp52_report`, all 272 handlers, `CP52_N=25` | `clean_prev=248 clean_now=259 added=[H08B, H08V, H090, H096, H0BN, h021, h02U, h02V, h03C, h04B, h04J] dropped=[]` |
| `spell_cp52_pin_slice` (the 272 x 400 pin, sliced) | **5 slices covering indices 0-272** (0-36, 36-37, 37-38, 38-140, 140-272): 272 handlers measured, `order_ok=true` in every slice, no assertion failure, no dispatch error. Indices 36 and 37 ran as one-handler slices (the two machines that need ~3 minutes each). Re-measured on the rebased tree |

The pinned tests that moved with the truth are `spell::SAMPLED_CLEAN` (247 -> 259, on the tree the
`cp51` batch left),
`spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` (`LAYER_CAPS == Caps::CP52`),
`spell::tests::a_dummy_carrying_an_order_only_active_is_placed_but_its_cast_is_refused` (the three
`Aprg` kits and `e099`/`e09A` move to the cast-kit table),
`spell::tests::every_admitted_active_row_names_the_order_its_script_write_uses` (the same three) and
`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` (nine new timer
starters, for 134 of 259; ten new buff landers, for 126 of 259).

## 18. Checkpoint 53 (2026-11-17): a script dummy's own swing fires its type's on-attack handler

`Caps::CP53` adds one field, and it is the connection the `trait` family was missing: an attack a
**script dummy** lands raises the map's on-attack trigger for its type, exactly as an army body's
does. No native name is added; no dispatch answer changes. The field moves what the **episode** does
with a swing (`RoundCombat::run_script_attackers`), so the 272 x 400 pin is untouched
(`SAMPLED_CLEAN` stays 259).

### 18.1 What the engine says, and what the port was missing

The map does not register its on-attack bodies per unit: `:86202`/`:86417`/`:86655` make
`EVENT_UNIT_ATTACKED` answer the **player** event (`EVENT_PLAYER_UNIT_ATTACKED`,
`ConvertPlayerUnitEvent(18)` - the vendored common.j), the global "any unit was attacked" trigger,
and each body tests `GetAttacker()`'s type (`tLt` :70779 via `ILt` :85273-:85278). Hive thread 84533
and 300401 show the same event firing for a right-click and for an auto-acquired attack with
`GetAttacker()` set, so the attacker is whoever swung, **including a unit the script created**. The
port's army path has always dispatched that pair (`spell_on_attack`, `episode/spell_bridge.rs`); the
script path charged the weapon swing and nothing else (`run_script_attackers`, checkpoint 44).

Checkpoint 53 closes that. On every swing, `RoundCombat::spell_script_on_attack` presents the dummy -
its own type, its own point, its own pools, and the rows a handler has written on it
(`script_attacker_unit`) - as the attacker of a dispatch whose trigger unit is the body it struck,
and applies what the handler lands through the same `spell_apply` every other dispatch uses. A
dispatch that stops on an unmodelled native rolls back as a whole (`spell_rollbacks`) and the swing
lands as the plain weapon hit it was, so a handler is never half-applied.

Two properties of the presentation are named rather than implied:

* the dummy's identity is [`crate::episode::script_body`] - `0xC000_0000 | unit index` - so its mana
  (`spell_mana`), life (`spell_life`) and ability levels (`spell_ability_levels` via `body_key`) are
  stored per dummy and no army body can answer to that id. The map uses exactly that store as a
  counter: `cHo` fires at 115 mana, `VPF` at 120, `sct` at 75, each `+1` a swing
  (`episode::tests::a_script_dummies_own_mana_is_the_counter_its_handler_advances`).
* the pools start where the row starts them: the type's `umpi` (0 on every one of these bodies) and
  its full life. `Effect::ScriptAttack` seeds both when the order is applied, so a handler that
  writes `SetUnitState` on itself before ordering the attack is not overwritten.

### 18.2 The four `A04M` writers, read one by one from the script

The `trait` entry has carried these four as "the `A04M` writers" since checkpoint 44. Read against
`war3map.j` they are not one shape, and only one of them writes `A04M` (`A04M` is `$4130344d`,
`LEt`'s row; `A04R` is `$41303452`, `oUt`'s row):

| type | handler | what the body actually writes | where the numbers come from |
|---|---|---|---|
| `h049` | `cHo` :37738-37854 | **`A04M` +5** on every enemy inside 800 of the struck body (`hft(CHo,800.,kHo,Condition(HV),BV)`, `BV`=`KHo` :18111-:18117), beside `LEt` :5994-:5999 | `KHo`: 1,250,000 NORMAL/UNIVERSAL and 2,750,000 x`yto(1.,1.50)` CHAOS/NORMAL, then `LEt(unit,5)` |
| `h08M` | `sct` :69863-:69890 | **`A04R` +1** (`oUt` :8096-:8101), not `A04M`: the `Z` trigger (`Lct` :19447) walks `hft(Pct,600.,…)` with `xT`=`GsF` :14244 | `GsF`: 300,000 NORMAL/UNIVERSAL then `oUt(unit,1)` |
| `h067`/`h0AF` | `vUF` :73878-:73935 | neither: the stack the damage reads is the map's own stored counter (`LoadInteger(RR,0,…)`) | `Wg`=`y0F` :77754 -> `fnt`=`e0F` :49806 `I2R(I3)*550,000`; `Ng`/`sg`/`xg` -> 350,000 x1.5, 750,000 x1.5, 2,500,000 x1.5 |
| `h0CC` | `VPF` :31097-:31129 | neither: percent-of-life and stored-real damage | `gJ`=`pLF` :64143 -> `BGo` :6859 (`max_life*0.01`) and `oro` :63439 (`state*0.1`); `XJ`=`NLF` :21353 -> `WLF` :32036 (a stored real) |

So of the four, **`h0CC` is the one that can swing in this port today**: it is one of the 86 types
`MapData::armed` admits (its kit carries only `AId1` stat-free rows, an `AIsx` attack-speed row, an
`AIcb` orb row and `Aimp` order-only rows), and from checkpoint 53 its `VPF` body runs on every swing
- its mana counter climbs, its 10 % `XJ` branch lands, and its `ZJ`/`RJ` machines fire. The other
three are **not admitted as swinging types at all**, so no channel ever forms:

| type | the `uabi` rows that keep `MapData::spell_armed_dummies` refusing it |
|---|---|
| `h049` | `A11O` (base `Arsg`) - a damage-taken row the port prices nowhere |
| `h08M` | `A10K` (`AUau`), `A10M` (`AHab`), `A10O` (`ANcl` - cycle 75 s) |
| `h067`/`h0AF` | `A14L` (`AEme`, `Eme1` `h067` / `Emeu` `h0AF`), `AInv` |

That is the family's next step, and it is a map-data step, not an engine one: each of those rows has
to be priced (or shown to change no number the port keeps) before the type can be placed, and only
then can `cHo`'s five `A04M` stacks reach a lane row from the episode. Nothing in this batch claims
them.

### 18.3 What it moved

`script_swing_cp53_report` (the 86 armed types, one swing each at a lane row on the dummy's own
point, `Caps::CP53`):

* **71 dispatch cleanly**, no rollback and no error - every armed type with a handler now runs it;
* **15 have no handler** and swing their weapon only (unchanged from checkpoint 44);
* **0 rollbacks** - the armed types' handlers reach no unmodelled native on this path.

Two pinned episode tests moved with the truth, both through the same door - a dummy a handler leaves
swinging now runs its own body:

* `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`: `h05A` (`put`
  :65051) joins the timer starters (135 of 259) and its buff string gains the unnamed stun its
  dummy's `AHbh` bash rolls on the channel;
* `spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses`: `LAYER_CAPS == Caps::CP53`.

### 18.4 The family's other residuals, re-read on this tree

* **The group order inside `GroupEnumUnitsInRangeOfLoc`** stays exactly where checkpoint 44 put it:
  no registered source states the enumeration order, so a blast's targets are taken in line order and
  the entry keeps saying so. Nothing in this batch narrows it.
* **A blast's HP change lands at the next combat tick** (<= `dt`): `spell_apply` writes the row's hp
  inside the tick and the death handling runs after the attack loop, so the residual is the tick
  granularity checkpoint 31 recorded, not a missing hit.
* **The buff strip**: `N3o`'s `UnitRemoveBuffs(s3o,false,true)` (:21005) is the A11Y phase-1 strip the
  port runs (`Effect::Unbuff`, `episode::tests::a_negative_buff_strip_lifts_a_lane_stun`). The map's
  two other strip sites are **not reachable**, and now measured rather than assumed: `lAF` :58496
  (`UnitRemoveBuffsBJ(bj_REMOVEBUFFS_NEGATIVE,…)`, beside `oUt(…,8)`) and `ppF` :64823
  (`UnitRemoveBuffs(…,false,true)`) are machines of types outside `MapData::armed` (the report's
  handler scan finds neither), so no swing in this port reaches them - a host-body wall, not a strip
  rule.
* **The `A04M`-scaled damage formulas** beside the writers (:6889, :9266-:9267, :20374-:20378,
  :63249) run in bodies the port dispatches only when the type that carries them is placed; 18.2
  lists what each of the four does, and the only one placeable today is `VPF`'s.

### 18.5 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 431 passed, 0 failed, 35 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 305 passed, 0 failed (compat untouched: `spell_script_on_attack` returns early unless the profile is `autonomous`) |
| `cargo check --workspace --locked` | finished |
| `script_swing_cp53_report` (86 armed types, one swing each) | 71 clean, 15 without a handler, 0 rollbacks |

## 19. Checkpoint 54 (2026-11-17): the three armed types' kits, and the two stacks that reach the lane

`Caps::CP54` settles the six `uabi` rows that kept `h049`, `h08M` and `h067`/`h0AF` out of
`MapData::spell_armed_dummies`, and **64 more armed types join them (86 -> 150)**. The 272 x 400 pin
does **not** move (`SAMPLED_CLEAN` 259, same order): the sample's handlers create none of the new
types, so no dispatch takes a new path. Two natives-shaped rows are new table entries rather than
cap fields (`Arsg`, `ANcl`), four are kit classes, and two are aura channels the port now reads.

### 19.1 The six rows, one by one

| row | base | what the map says it is | answer |
|---|---|---|---|
| `A11O` (`h049`), `A14M` (`h067`/`h0AF`) | `Arsg` | `war3map.wts` TRIGSTR_3467 "T특성강화", TRIGSTR_3474 "특성강화 :: 피안화", TRIGSTR_3475 "- 코스트 : 특성포인트 4 필요"; `Kdt(12,...)` at `:82462`/`:82398` registers the trait handler (`Xtt`/`d9t`). `Arsg` is Rexxar's campaign **Summon Misha** (base class `AOsf`, order `spiritwolf`), an active: nothing happens until ordered, and `grep -c spiritwolf war3map-recovered.j` is 0. | `ORDER_ONLY_BASES` += `("Arsg","spiritwolf")` - checkpoint 32's rule, no number moves |
| `A10O` (`h08M`) | `ANcl` | "Illidan - Channel": the engine's do-nothing active. `DataF1` `channel` and the `Ncl*` UI/option fields are its whole data (`Ncl1` 0.95, `Ncl3` 1, `Ncl4` 0.95); its payload is the map's own trigger (`:82849` `Kdt(12,$4131304f,ZIt)`, TRIGSTR_3586 "사용시 '선물상자'를 하나 획득합니다"). | `ORDER_ONLY_BASES` += `("ANcl","channel")` (the follow-through pause a cast would also do is unmodelled, so an order is refused) |
| `A14L` (`h067`/`h0AF`) | `AEme` | a metamorphosis pair: `Eme1` `h067`, `Emeu` `h0AF`, `ahdu` 8, `adur` 0, `amcs` 0 - the two forms of the same trap dummy. The map's ten `metamorphosis` sites (`:5288`, `:11084`, `:19439`, `:25195`, `:25371`, `:30869`, `:52436`, `:64678`, `:70151`, `:76829`) each order a handle; one on `h067`/`h0AF` would be **refused**, not mispriced, because both are non-hero bodies. | a **morph row is a kit entry**: the port models the cast (checkpoint 27) and refuses it on a non-hero body (`WorldHost::metamorphosis`), so placing the body changes nothing |
| `AInv` (`h067`/`h0AF`) | `AInv` | the stock "Inventory" ability: its `AbilityData.slk` rows carry **no per-level data column at all**. The port models no item and no inventory state. | a **marker** in `spell_armed_dummies`, like `Avul`/`Aloc` |
| `A10K` (`h08M`) | `AUau` | "Death Knight - Unholy Aura" on `atar` self+friend, `aare` 800: `Uau1` 0 (movement +0 %) and `Uau2` 2.0 (`ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT`). | **priced**: `Caps::dummy_regen_aura`, the covered body's own `uhpr` rate times `1 + Uau2` |
| `A10M` (`h08M`) | `AHab` | "Arch Mage - Brilliance Aura", `atar` left to the base row (`air,ground,friend,self,vuln,invu`): `Hab1` 1.75 (`ABILITY_RLF_MANA_REGENERATION_INCREASE`). | **priced**: `Caps::dummy_regen_aura`, a flat mana per second |
| `A10J` (`h08M`), `A0J8` (`h049`), `A0D1` (`h067`/`h0AF`) | `AOae` | a **friendly** attack-speed aura: `Oae1` 0, `Oae2` 0.3/0.45/0.15, `aare` 800/825/1,250, `atar` `air,invulnerable,self,ground,vulnerable,friend`. Checkpoint 52's `spell_self_auras` admits only the self-only shape, so these three were the same wall. | **priced**: `Caps::friendly_attack_aura` (the carrier's own interval and an army body's cadence inside `aare`) |

The two row families the brief flagged as "0/dummy marker?" are not markers: the tooltip of the
`h08M` kit (`war3map.wts` TRIGSTR_3600) states the three effects the rows carry - "체력재생 +2 /
마나재생 +1.75 / 공격속도 +30%" - so the numbers are real and are now read. Five of the seven rows
therefore carry numbers; the two that do not are the map's **trait buttons** (`A11O`, `A14M`,
`A10O`), whose bodies the trait system (`Kdt(12,...)`) fires and the port runs through its trait
book rather than through a cast.

### 19.2 The two channels the checkpoint adds

* **A friendly attack-speed aura** is `AuraSpec::attack_speed` (the field existing since checkpoint
  31, never non-zero before). It is read in two places where the port prices a body on the carrier's
  side: the carrier's own swing (`WorldHost::carrier_attack_speed`, `interval / (1 + Σ Oae2)` - the
  same division checkpoint 52's self-only row does) and an army body's attack cadence inside `aare`
  (`EpisodeState::spell_aura_attack_speed`, added to `attack_interval`'s `aura_as`). A **self-only**
  row (`atar` naming `self` and no `friend`, the map's `A1CU`) stays `spell_self_auras`' and is not
  emitted as an area, so `H0CO`'s `A1CU` refusal under the older caps is unchanged.
* **The two regeneration auras** are `AuraSpec::life_regen`/`mana_regen` -> `AuraSource` deltas.
  `Uau2` is a *percent* (the field's own name) applied to the body's own rate, so a body whose `uhpr`
  is 0 gains nothing from it - `h08M`'s base rail is `hrif`'s `uhpr` 0.25, i.e. 0.75/s under
  `A10K`; `Hab1` is a flat mana per second. They are read where the port keeps a pool:
  `EpisodeState::spell_life_now`/`spell_mana_now` for an army body and the script-body presentation
  in `spell_bridge` for a dummy's own counters - which is the store `sct` reads (`== 45.`).

### 19.3 The connection the `trait` family has been missing

With `h049` and `h08M` placeable, their swings now reach the two remaining writers:

* `episode::tests::a_swinging_h049_body_lands_the_map_five_a04m_stacks_on_the_lane` - the body's mana
  counter at 115, one swing, and `cHo` (:37738-:37854) resets it, calls `hft(CHo,800.,kHo,...)` and
  `KHo` (:18111-:18117) writes **five `A04M` levels** on every lane row inside 800 of the body it
  struck (the row's own level 1 -> 6, pinned for both rows).
* `episode::tests::a_swinging_h08m_body_lands_the_map_a04r_stack_on_the_lane` - the body's life
  counter at 45 (its whole pool), and `sct` (:69863-:69890) resets it and fires its third line
  `if Mto(1,16)==1 then TriggerExecute(Z) endif`. `Z`'s action is `Lct` (:19447): stage 0 stores the
  pair and schedules 0.4 s, stage 1 walks `hft(Pct,600.,...)` with `xT`=`GsF` (:14244), which writes
  **one `A04R` level** (`oUt` :8096-:8101, the row's own level 1 -> 2) and deals its 300,000.

### 19.4 What else opened

`script_armed_cp54_report` (the census, one line per unit type, naming the first row that still
refuses):

* **150 armed types**, 64 of them opened here: `H08B`, `H08U`, `H08V`, `H08X`, `H08Z`, `H090`-`H095`,
  `H09A`-`H09F`, `H09I`, `H0AB`, `H0AE`, `H0AM`, `H0AY`, `H0B2`, `H0B3`, `H0B6`, `H0BK`, `H0BT`,
  `H0BV`, `H0BX`, `H0BY`, `H0C1`, `h02Q`, `h037`, `h03G`, `h03V`, `h049`, `h04A`-`h04D`, `h04Q`,
  `h057`-`h05C`, `h05F`, `h067`, `h06A`, `h07J`, `h07L`, `h07Z`, `h087`, `h08M`, `h08N`, `h08R`,
  `h09M`, `h09U`, `h0AF`, `h0AV`, `h0B7`, `h0BC`, `h0CE`, `h0CI`.
* `script_swing_cp53_report` over the same table: **128 clean, 22 without a handler, 0 rollbacks** -
  every newly placed type that has a handler dispatches it cleanly.
* The 400-dispatch sample: **unchanged at 259, same order** (272 handlers x 400 dispatches, sliced).
  The 13 that are not clean are the same 13 §17.3 names.

### 19.5 Residuals, recorded rather than guessed

* **A lane row's own attack cadence and pool** are no numbers this port keeps (a lane body takes
  every hit and deals none), so the friendly auras are priced on the carrier and on an army body
  only; a lane body inside one changes nothing here.
* **The regeneration rows' shapes** follow the field names (`Uau2` percent, `Hab1` flat). The map's
  own tooltip reads `Uau2` 2.0 as a flat "+2"; the two readings differ for a body whose base rate is
  not 1, which is every body - but only the field name is a registered statement of the shape.
* **The map-data tables are not cap-gated**: `ORDER_ONLY_BASES` (two new entries), the aura tables and
  `spell_armed_dummies` are built from `war3map.w3a`/`w3u` alone, so an older `Caps` still sees the
  new classes; only the *dispatch* answers are gated (`collect_auras` refuses a friendly/regen aura
  carrier under `Caps::CP53`). This is the residual checkpoints 47 and 52 already recorded.
* **A tray of `AOae` rows stays out**: a friendly row with a **movement** term (`Oae1` non-zero), a
  row with both terms, and an enemy-side attack-speed row (a lane row's own attack is no number
  here) keep refusing.
* **A multi-level regeneration row stays out**: `collect_auras` reads one set of numbers per row
  (the level the carrier holds is what an aura's radius and deltas are), so a row that writes a
  second level would be mispriced at level 1 - the single-level rule the `ACac` arm already takes.
  Two of the map's types carry one (`h07I`, `h08O`), and they keep refusing rather than being priced
  at a level the engine might not be using.

### 19.6 Verification

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 433 passed, 0 failed, 36 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 305 passed, 0 failed (compat untouched: the aura reads are autonomous-only and no episode path creates the new types in a compat run) |
| `cargo check --workspace --locked` | finished |
| `script_armed_cp54_report` | 150 armed types, 64 opened by this checkpoint |
| `script_swing_cp53_report` (150 armed types, one swing each) | 128 clean, 22 without a handler, 0 rollbacks |
| `spell_cp54_report` (272 x 400, sliced: 0-30, 29-37, 37-39, 39-80, 80-125, 125-170, 170-215, 215-260, 260-272) | `clean=259`, the same 13 not clean, no handler errors |

## 20. Checkpoint 55 (2026-11-17): the last thirteen walls - `stampede`, `clusterrockets`, `silence`, a damaging `blizzard`, `battleroar`, `forkedlightning`, a multiboard view and an `attack` order

### 20.1 The eight answers

Every one is `docs/engine-external-evidence.md`'s checkpoint-55 section, read from a public source the
tree did not have before: OpenWarcraft3's per-ability pages (`ANst`, `ANcs`, the travelling wave),
ScrewTheTrees' retail-tested editor-ability document (blizzard, battle roar, silence/cloud), Tasyen's
`AbilityMetaData` field test (the `Nst*`/`Ncs*`/`Nsi*`/`Nbr1`/`Ocl*` field ids), Blizzard's own
`AbilityData.slk` base rows (via the `wc3-devkit` mirror) and the vendored `common.j`.

| field | what the port now answers | wall it closes |
|---|---|---|
| `Caps::stampede` | a point cast whose `Nst3` is 0 answers true, no number; `Nst3` non-zero refuses | `H08U`, `H0C1`, `h03G` |
| `Caps::cluster_rockets` | `Ncs1` per body per `Ncs2` over `Ncs6`, a wave held to `Ncs4 / n`, `Ncs5` on a building, `adur` stun on the ground victims | `H0AM`, `h04P` |
| `Caps::silence` | `Nsi3`/`Nsi4` as **signed** speed fractions for `adur`/`ahdu`; `Nsi1` non-zero refuses | `h08R` |
| `Caps::blizzard_damage` | `Hbz1` waves of `Hbz2`, `acas` apart, `Hbz6` per wave, `Hbz4` on a building, every body in `aare` | `h01P` |
| `Caps::battle_roar` | `Nbr1` as a **flat** attack-damage increase (`BuffKind::FlatDamage`) | `H099`, `H0C9` |
| `Caps::forked_lightning` | the `AUcs` corridor with `Ocl2` as a **target count** (never a damage cap) | `h00Q`, `h024` |
| `Caps::multiboard_item` | `MultiboardGetItem` = a new view handle per call; the family's writes are presentation | `h040` |
| `Caps::body_attack_order` | `IssueTargetOrder(body,"attack",target)` keeps the explicit `goalentity` (`VmUnit::order_target`, read before `Caps::dummy_acquire`) | `h06H` |

Three shapes are new to `CastLevel`: a `interval`/`sequence` pair (the periodic casts), a `waves`
count and two signed speed fractions; and `CastKind` gains `Stampede`, `ClusterRockets`, `Silence`,
`BattleRoar`, `ForkedLightning`.

### 20.2 The one shape that needed a ruling

`A0SL`'s `Nbr1` 70,000 was the open question two checkpoints running: Warsmash's `generalPassives`
reads the same field as `ALLATKPCT` (a fraction, which 70,000 would make absurd) and ScrewTheTrees'
retail test says the ability "provides a **flat** damage increase" and contrasts it with Roar's
percent tags. Its stock `DataA1` 10 settles it - a flat +10 beside Roar's `1.10`-shaped row - so the
port carries a flat amount, `BuffKind::FlatDamage`, added to an army body's own swing before every
multiplier. The map's `atar` (`invulnerable,sapper,ground,player`) requires the **sapper** class, which
no army type of this map carries, so the payload lands on no presented body - priced, and recorded as
a residual rather than a silent nothing.

### 20.3 What it moved

`spell_cp54_report` under `Caps::CP55`: 272 x 400, **`clean=272`**, `order_ok=true`, no drop, the same
order. The thirteen that moved are the exact list §17.3 named, each 400/400 now. The whole pin was
re-measured in slices: 0-20, 20-36, 36 (204 s), 37 (209 s), 38-60, 60-100, 100-140, 140-180, 180-220,
220-272.

### 20.4 Residuals, recorded rather than guessed

* The blizzard's ~0.9 s shard-fall delay and the rockets' scatter/launch frames (a retail observation
  and a reimplementation's constants, not fields).
* The integer distribution inside a cluster-rockets wave and which bodies `Ocl2` leaves out when more
  are inside the corridor (the engine's group order - the port takes world order, the `Efk3` reading).
* Four machines now reach their own cast's range check on the episode's lane presentation, the same
  gap `carrionswarm`/`chainlightning` already record: `H099`/`H0C9` 145 of 600 ticks, `h00Q`/`h024`
  28/56.
* `silence`'s flag bits beyond 0 and 8 are unobserved; a row writing `Nsi1` refuses.
* A positive `Nsi3` is applied to the lane walk (the only movement number a lane row has); the engine
  states the fraction, not which of the port's movement models it lands on.

### 20.5 Verification (this batch)

| command | result |
|---|---|
| `cargo test -p or-ordr-core --lib -- --skip sampled_dispatch_is_clean` | 442 passed, 0 failed, 37 ignored |
| `cargo test -p or-ordr-core --test scenarios` | 305 passed, 0 failed (compat untouched: every new read is autonomous-only or has no compat caller) |
| `cargo check --workspace --locked` | finished (4m 17s) |
| `cargo test -p or-ordr-core --test citation_parity` | 4 passed, 0 failed |
| `spell_cp52_pin_slice` (the 272 x 400 pin, sliced over every index) | 272 handlers measured, `clean=272`, `order_ok=true` in every slice, no assertion failure, no dispatch error |
| `spell_cp54_report`, 272 handlers, `CP54_N=2` | the thirteen above 8/8 each |

The pinned tests that moved with the truth are `spell::SAMPLED_CLEAN` (259 -> 272),
`spell::tests::the_layer_dispatches_under_the_caps_the_sample_uses` (`LAYER_CAPS == Caps::CP55`),
`spell::tests::dummy_cast_specs_come_from_the_map_data` (`A069` is a `Stampede` cast now),
`spell::tests::a_dummy_carrying_an_order_only_active_is_placed_but_its_cast_is_refused` (`h089`'s
`A0BZ`), `spell::tests::every_admitted_active_row_names_the_order_its_script_write_uses` (`e0FY` and
`e0MC` are cast kits) and `episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick`
(eight new timer starters, eight new buff landers and four new out-of-range entries).
