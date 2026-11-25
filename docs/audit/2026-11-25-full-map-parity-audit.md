# WC3 Original Map (`ordr-2331-rules`) vs `or-ordr-core` Full Parity Audit

- **Audit Date**: `2026-11-25`
- **Baseline Map Assets**: `waves/ordr-2331-rules/unpack/{war3map-recovered.j, war3map.w3u, war3map.w3a, war3map.w3q, war3map.w3b, war3map.wpm, war3mapMisc.txt, war3map.wts}`
- **Baseline Difficulty**: Hard (`어려움`, `Lp=3`), Solo (`M9o=1`), `mode=off`, `profile="autonomous"`, `story_track="cited-route"`, `hidden_track="cited-air"`
- **Scope Summary**: 10 categories audited across 82 distinct findings (`CRITICAL: 24`, `HIGH: 30`, `MEDIUM: 21`, `LOW: 7`) plus verified-clean checks.

| Category | CRITICAL | HIGH | MEDIUM | LOW |
|---|---:|---:|---:|---:|
| 1. Shops, Stock/Restock, Gambles, Unlock Techs | 4 | 1 | 2 | 1 |
| 2. Wisps, Chests, Fortune, Search/Dig, Items | 2 | 4 | 2 | 2 |
| 3. Fusions, Evolution (`e0HP`), Top-Tier Limits | 0 | 4 | 1 | 1 |
| 4. Research Upgrades (`R000..R032`), Lab (`h06S`) | 1 | 2 | 1 | 1 |
| 5. Traits, Navi, Helpshop (`h08A`), Exchange, Berry | 3 | 2 | 4 | 1 |
| 6. Hidden Air Raids (`hidden:*`) | 5 | 2 | 0 | 0 |
| 7. Missions (`h07A`), Quests (`Q000..Q017`) | 2 | 4 | 5 | 0 |
| 8. Story Stages (`n000..n009`) | 1 | 2 | 1 | 1 |
| 9. Rounds, Waves, Bosses, Scaling, State Reset | 2 | 3 | 2 | 0 |
| 10. Combat Formulas, Auras, Actives (`cast`/`Apxf`), Move/Warehouse | 4 | 6 | 3 | 0 |
| **Total** | **24** | **30** | **21** | **7** |

---

## 1. Shops, Stock/Restock, Gambles & Unlock Techs
- **1.1 `[CRITICAL]` Missing `ureq` tech gates on 5 shops/gambles**: `H0AZ` & `h06C` require `R009` (R10 boss kill `Lgt :19613`), `h06D` requires `R00G` (R15 `qfo :66170`), `h069` & `H0B0` require `R01N` (Story Stage 5 Thriller Bark `T5F :70465`). Missing in `env/mask.rs:148-285`, `combat.rs:2626-2644`.
- **1.2 `[CRITICAL]` `buy_rare` (`H0B0`) missing stock=1 / `usrg=3600` limit**: Allows unlimited 5,000g Rare draws after graduation (`mask.rs:266-269`, `shop.rs:130-142` vs `w3u H0B0 usma=1, usrg=3600`, `JnF :17586`).
- **1.3 `[CRITICAL]` `buy_supply` vs `buy_h0ax` (`h0AX`) duplicated stock (2+2=4 vs 2) & `buy_supply` ignores graduation lockout**: `h062` sells one `h0AX` (`usma=2`), destroyed on graduation (`Loo :19762`). (`wood_stock=5` + `AI13` `+2` = `7` is `[VERIFIED OK]`.)
- **1.4 `[CRITICAL]` `executable_with` bypasses `locked_shops` for `gamble`/`gamble_h06B`**: `mask.rs:808` omits `!state.locked_shops.contains("h06B")`.
- **1.5 `[HIGH]` Lucky Token combine (`h06G` `A0K9`, `dvF :49677-49751`) missing**: 3x `h06G` -> 80% `e016` / 20% `e019`.
- **1.6 `[MEDIUM]` `sell_units=false` default blocks unit sell/recycle; `h00H` missing dynamic `A09G` (`mnF :61124`)**.
- **1.7 `[MEDIUM]` `buy_h06f` (`usrg=11s`) capped at 1/round + missing 21s pre-R1 timer (`V0o :30944`)**.
- **1.8 `[LOW]` `H0AZ` 0.1s float drift (`9.1s` vs `9.0s`); duplicate `gamble`/`gamble_h06B` & `isekai_gamble`/`buy_h0aw` mask tokens**.

## 2. Wisps, Chests, Fortune, Search/Dig & Item Effects
- **2.1 `[CRITICAL]` `fortune` (`$41305045` = `A0PE`, `Vso :31721-31760`) 5 bugs**: (1) `$41305045` misread as `A0P5` on Jinbe `H09A`/`H0AY` instead of `A0PE` on Hawkins `H094`/`h08L`; (2) missing `88.0s` cooldown & 33% reset (`:31754`); (3) single roll instead of 5 sequential `Mto(1,100)` rolls; (4) `select_wisps += 2` instead of `1` random wisp `e0IX`; (5) `Tso :29056` caster transfer missing.
- **2.2 `[CRITICAL]` `search` (`A05D`, `bqt :22750-22808`) pays unconditional rewards with no buried treasures**: `events.rs:16-89` ignores `hits` and `treasures`; `Vwt` round 10/20/30/40/50 spawns never populated; radius/flags (`ES`/`US`) & cooldown integer-round rounding off.
- **2.3 `[HIGH]` Missing lumber-gamble pad (`lcF :58903-58929`) & auto-opened 5 starting wisps (`state.rs:1066-1070`)**: `e0IX` -> 67% `+1` lumber / 33% `75*Dk` gold (`EJ` counter).
- **2.4 `[HIGH]` `open_bundle` (`h0BR` `A149`, `uyo :23214`) drops claimed item flag, effect, & Q000; missing `A0KA` (`Nbo :21630`: 15k-30k gold + 14-20 lumber)**.
- **2.5 `[HIGH]` Dig items (`Gvo :15176-15224`)**: `AI02` (`+0.5` HP/s) falsely grants `+14%` dmg; 5 passives missing (`AI04`, `AI07`, `AI08`, `AI09` +5k dmg, `AI14`); 6 actives missing (`AI03`, `AI11`, `AI12`, `AI16`, `AI17`, `AI21`); `AI19`/OnePiece `Iv` unread in combat.
- **2.6 `[HIGH]` Fabricated R10 boss `dig_stack += 1` + missing 5% `AI10` roll (`Lgt :19601`); missing `+1 dig_stack` on 5 hidden targets (`seaking`, `door`, `dressrosa`, `ghosts`, `creep3`)**.
- **2.7 `[MEDIUM]` Missing `A0KP` (`Mpo :20893`: 4 normal digs -> 1 unique dig)**.
- **2.8 `[MEDIUM]` `dig` uses `PyRandom` instead of `SharedOi` and shift-remove instead of `Vvo` swap-remove (`events.rs:483-511`)**.
- **2.9 `[LOW]` `PyRandom` vs `SharedOi` mismatches, short cast delays (`A09C`/`A0YE`), dead fields (`unique_pool`, `wildcards`, `search_bonus`)**.

## 3. Fusions, Evolution (`e0HP`) & Top-Tier Limits
- **3.1 `[HIGH]` Missing 1-per-player limits on `IM05` (`h04Q`), `ET04` (`h0CJ`), `A10V` (`h083`)**: `iGt :54883`, `q8o :65311`, `R7o :25803`.
- **3.2 `[HIGH]` Missing `areq=R00G` (R15+) on 4 `CHCT` recipes (`A0K2/K3/K4/K6`)**.
- **3.3 `[HIGH]` `ET02` (`H0BK`) uncraftable**: missing `KNo :18314` alias (`H099`/`H0B2` -> `H08T`).
- **3.4 `[HIGH]` `PICK` recipes (`isekai`) fail to require/consume 2nd `A800` sacrifice (`axo :36121`, `jNo :55768`)**.
- **3.5 `[MEDIUM]` Legacy `greedy_fuse` skips `KING` blocks and `on_fusion` counters (`fuse.rs:51-92`)**.
- **3.6 `[LOW]` Missing auxiliary fusion side effects (`R00R`/`A11B`, `R031`, `R03C`, `R03D`, `JS` radius)**.

## 4. Research Upgrades & Lab (`h06S`)
- **4.1 `[CRITICAL]` ALL `ratt` attack-speed bonuses (`gba1`/`gmo1`) missing across 17+ `Rugf` upgrades & 20+ cascades**: e.g. `R003` 초월 (`+215%` -> `+335%`), `R002` 불멸 (`+210%` -> `+330%`), `R000` 전설 (`+195%` -> `+295%`), `R004` 제한 (`+185%` -> `+285%`), `R001` 히든 (`+160%` -> `+260%`), `R008` 희귀 (`+70%` -> `+130%`), `R00E` 특별 (`+25%` -> `+53%`). Reduces all combat DPS and proc rates by `20%~77%` (`upgrades.rs:476-527`, `damage.rs:81-100`).
- **4.2 `[HIGH]` `R002`/`R003` missing inherited `gglb=100` base gold cost (`upgrades.rs:518`: 4,000g discount over Lv1..21)**.
- **4.3 `[HIGH]` `h06S` (연구소) & 4 global aura researches missing (`Rhra` +12% dmg, `Rhfc` -10% ms, `Rhgb` +0.45 HP/s, `Rhpt` +0.80 mana/s)**.
- **4.4 `[MEDIUM]` `step.rs` `research()` lacks internal cost/cap/`R00H` validation**.
- **4.5 `[LOW]` `MSF :20463` `R003->R02W` +1 level quirk & unclamped cascades**.

## 5. Traits, Navigation, Helpshop (`h08A`), Exchange & Berry
- **5.1 `[CRITICAL]` 16 player-wide `SetPlayerAbilityAvailable(..., false)` trait spells bypass lock**: `TraitBook::can_use` ignores `player_disabled_abilities`; `use_trait` never inserts `plan.disables` -> infinite `h04I` Laboon summons (`A0VO`), infinite `A11Y` pulses, infinite `A0VH`/`A116`/`A1B0` stacking.
- **5.2 `[CRITICAL]` `alchemy:<uid>` (`A0J2`) bypasses `CPo:2` gate, `100` KC mana, & `5.0s` cooldown**.
- **5.3 `[CRITICAL]` `kc_cast`: zero cooldowns on all skills (`A0BZ`/`A07T`/`A07U`/`A07W`), `A0BZ` usable after `CPo:3` removal, `A0BZ` Lv2 mana overcharged (`500` vs `333`), `damage_point` `retain` drops `lane_row_died`**.
- **5.4 `[HIGH]` `h08A` mana & skills**: starts at `0` vs `15` mana, missing `umpr=0.30/s` & `R037` (+70%), `kc_cast:A082` dead (`population` vs `traits`, `wisp_grants` vs `select_wisps`, missing `R009`/`30s`), missing `A095` (`CPo:1` nuke), `A07X` (-20/-25 armor), `A07W`/`A07T` max-HP riders.
- **5.5 `[HIGH]` Trait mapping bugs**: bogus `A0DE` on `H08Z` (real `A04E` on `H099`), `A12M` 10-stack branches paid all at once, `A1AQ` `h04V` missing `A0RL` (+400% AS), 5 missing non-4pt traits (`A14Q/R/U` Vegapunk, `A0FO`, `A114`).
- **5.6 `[MEDIUM]` `navi:random` missing `TPo` bonus (`+1` wisp / `+1` lumber / `+1` `h010`)**.
- **5.7 `[MEDIUM]` `trait_engineering` (`A0VD`) missing `10s` CD; `UPo:3` doesn't disable `A082`**.
- **5.8 `[MEDIUM]` `ponegryph_decoder_present` (`JO`) never set to `true`; decoder unit never paused during 50s/150s channel**.
- **5.9 `[MEDIUM]` `berry_shop:title` lacks duplicate-purchase block (all skins/titles verified purely cosmetic `AId1, Idef=0` in WC3); `exchange` unmasked guards / `A0EZ` `EJ`**.
- **5.10 `[LOW]` `traits.rs::functions` boundary quirk (0 live leaks verified)**.

## 6. Hidden Air Raids (`hidden:*`)
- **6.1 `[CRITICAL]` `ghosts` (`B008`) ignores solid 704-unit `0x04` NO-FLY ring in `war3map.wpm` (Blink-only in WC3)**.
- **6.2 `[CRITICAL]` `alabasta` (`n002`) & `dressrosa` (`n00C`) cloned as R1 raidable hidden targets instead of timed Story Stage 1 (<R9) & Stage 10 (<R30) achievements (`alabasta` also pays `select_wisps` instead of `yEt`)**.
- **6.3 `[CRITICAL]` `creep1/2/3` (`n00E/F/G`) ignore sequential spawn, `25,000/40,000` HP/s regen, `Amim` spell immunity, & P0 coords**.
- **6.4 `[CRITICAL]` Destructables (`door`/`bell`/`ghosts`) & single hidden bosses receive `expected_proc_dps` with `3.0x` AoE multiplier (3.7x–16.4x DPS inflation)**.
- **6.5 `[CRITICAL]` Unarmed `uaen=0` flyers (`h06G`, `h05P`, etc.) treated as combat air units unlocking `hidden:*`**.
- **6.6 `[HIGH]` Zero return travel, pre-combat rewards, lane auras & `army_kit` stay active during raids, banked `hidden_travel`**.
- **6.7 `[HIGH]` Reward mismatches**: `bell` pays `select_wisps` instead of `yEt`, `seaking` missing `ubba=5000g`, `admiral` missing permanent `A0KX/KW/KY` aura, 5 targets missing `+1 dig_stack`, `SS=4` vs solo `5` (`14` vs `16`).

## 7. Missions (`h07A`) & Quests (`Q000..Q017`)
- **7.1 `[CRITICAL]` `Q002` (`목재수집`) completes free on boss/story lumber instead of `EJ >= 9` lumber-gamble wisps**.
- **7.2 `[HIGH]` `Q001` (`오늘만산다`) missing `Dk < 15` round deadline (`fjF :51992`)**.
- **7.3 `[HIGH]` `Q017` (isekai-only) leaked into `mode=off` 18-quest pool (`observe.rs:105`)**.
- **7.4 `[HIGH]` Active mission boss / round boss does not block Story combat (`lA != 0` / `Ct != 0`, `RiF :26940`)**.
- **7.5 `[HIGH]` `H0AO` (`o00J` Burgess, `9.9M/s` regen) bypassed by coarse `dt=0.1s` tick batching**.
- **7.6–7.8 `[MEDIUM]` Fusion quests scan whole army vs `FirstOfGroup(vI)`; `Q014` `A0X0` inert; `Q016` blocked by `sell_units=false`; `H0AU` `R00G` 1-round late; Easy/Normal `line_techs` `R01D/E`**.

## 8. Story Stages (`n000..n009`)
- **8.1 `[CRITICAL]` Zero-cost Story shadow-boxing**: army damages `Oc` from `LC` every idle tick with 0 walk/return travel, dual-zone auras, and `A0TJ`/stunned/`umvs=0`/`uaen=0` units attacking.
- **8.2 `[HIGH]` `player5_techs` missing `R01H`, `R02I`, `R02Y`**: Hard solo Wano (`n00B`) HP inflated `+41.5%` (`142.5M` vs `100.7M`); all 14 stages `+10%` fake armor.
- **8.3 `[HIGH]` Stage 11 (`n00D`) missing `+1` trait point (`Z4F :28319`); `R01N..Q` untracked**.
- **8.4 `[MEDIUM]` Non-spell-layer story procs force `type=1.0` & `IncomingAttack::Magic`**.
- **8.5 `[LOW]` Stages 9–14 missing `1,000 HP/s` regen (`uhpr`)**.

## 9. Rounds, Waves, Bosses, Difficulty Scaling & State Reset
- **9.1 `[CRITICAL]` `M0o` Round-50 transition fires at START of R50 instead of END of R50 (`yk :84045`) & omits 70s intermission**: grants 2 `e015` before R50 Sengoku, wipes deaths & missions 1 round early.
- **9.2 `[CRITICAL]` `rarm` ("Apply Defense Upgrade Bonus") adds `gba1` (`+0.1`) instead of `level * udup`**: Hard bosses R30–R65 gain `+40` to `+110` fake armor (`R55/60 +100`, `R65 +110` -> `23%–25%` less physical damage taken); Hell+ creeps lose `+70..+110` armor.
- **9.3 `[HIGH]` `EpisodeState::reset()` leaks 29 fields across episodes (`spawns`, `bounty_pity`, `lumber_gathered`, `spell_*`, etc.)**.
- **9.4 `[HIGH]` Enraged creeps (`g0o`) missing `A08R` (`Absk` `+50%` damage taken); R55/60/65 boss/creep spawn delay & coords**.
- **9.5 `[HIGH]` Missing `Tp[p]` kill-gold multipliers (`h02P` +60%, `ET05` +30%)**.
- **9.6 `[MEDIUM]` Missing `Player(6)` `ubba` engine bounty on R8/13/39/44 creeps (`3,220g` total)**.

## 10. Combat Formulas, Auras, Actives & Movement
- **10.1 `[CRITICAL]` Negative armor uncapped beyond WC3's `-20` cap (`1.3324x` max -> up to `1.95x` = `+46.5%` excess DPS)**.
- **10.2 `[CRITICAL]` All 49 army-carried enemy-slow `AOae` auras completely unimplemented (`combat.rs:1490-1560`)**.
- **10.3 `[CRITICAL]` `Apxf` (Phoenix Fire) hits ALL enemies in radius instead of 1 target per cooldown & uses physical armor**.
- **10.4 `[CRITICAL]` `move:<uid>:<target>` 0.0s teleportation (even with `order_actions=false` / `umvs=0`), 2,176 `Dc`/`LC` split, global `stop`, Story/Boss teleports**.
- **10.5–10.10 `[HIGH]` Missing `MinUnitSpeed=89` / `MaxUnitSpeed=490`; 12 `AHad` auras default `aare=0.0` vs `900.0`; illegal `abuf`/`atar`(`sapper`/`nonsapper`)/`spell_auras` stacking; AS cap `[-80%, +400%]` broken; multiplicative `%` dmg stacking + green flat/Bash scaling; `A11P` (`-25` armor at `A04M>=10`) missing (`A08Q` Hero durations missing on God/Nightmare only)**.
- **10.11–10.13 `[MEDIUM]` `cast:<uid>` missing `A0EQ` stun+`WVt` & 13 `Kdt(12)` payloads / `A0HN` 200 mana fallback; `A0TJ` warehoused units hit Story & `army_kit`; `proc_amount_typed` reduces `ENHANCED`/`None` by armor**.

---

## Sequenced Fix PR Roadmap
- **Wave 1 (`fix/parity-wave1-exploits`)**: Close all critical exploits & reset leaks (`buy_rare`, `H0AZ`/`h06C`/`h06D`/`h069` `ureq`, `buy_supply`/`buy_h0ax`, `executable_with` `locked_shops`, `fortune` `A0PE`, `alchemy`, `player_disabled_abilities`, `kc_cast` CD/`CPo:3`/`damage_point`, `search`, `Q001/Q002/Q017`, `M0o` R50 end + 70s, R10 `o01V`, `reset()` 29 fields).
- **Wave 2**: Restore core combat balance (`ratt` AS upgrades, `R002/3` `gglb`, `rarm` `udup`, Story `R01H/I/Y`, 49 slow auras, 12 `AHad` 900 radius, `abuf`/`atar` aura dedup, `-20` neg armor cap, AS/MS caps, additive white `%` dmg, `A11P`, `A08R`, `Apxf` 1-target).
- **Wave 3**: Fix `hidden:*` (`ghosts` Blink, `alabasta`/`dressrosa` Story, `creep2/3` spawn/regen/`Amim`, destructables no-proc & `1.0x`, `uaen=0`, raid isolation) & physical Story/movement travel.
- **Wave 4**: Restore missing content (`lcF` lumber gamble, `h06S` Lab, `A0K9` token combine, `open_bundle` items/`A0KA`, dig items `AI02..21`, `IM05`/`ET04` 1-cap, `CHCT` R15, `ET02` `H08T`, `h08A` regen/`A082`/`A095`/`A07X`, `Tp[p]`, `n00D` +1 trait, traits `A04E`/`A12M`/`A1AQ`/Vegapunk).
