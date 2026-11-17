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
