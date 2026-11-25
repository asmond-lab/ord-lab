//! The one-shot map events: search, the glyph channel, the ascension, the archaeologist, the
//! unique dig, the stomp, the KC casts, dig, the treasure box, and the item effects.
//!
//! No story-attack handler lives here any more: the story body is damaged by the army's own swings
//! inside the round's timer loops, and the map exposes no input for it (`env/mask.rs` records the
//! oracle's `UNKNOWN` and the measurement that closed it).

use super::*;

/// The `A0VO` cast ability (`EZt` `:10338`, registered `Kdt(12,$4130564f,D2)` at :81964).
pub(crate) const ASCEND_ABILITY: &str = "A0VO";
/// The body `EZt` `:10353` summons: `$68303449` = `h04I`, NOT `h049` (`$68303439`).
pub(crate) const ASCEND_SUMMON: &str = "h04I";

fn apply_xj_search_payout(state: &mut EpisodeState) {
    let branch = if state.round < 50 {
        mto(state, 1, 2)
    } else {
        1
    };
    let mut count = 1i64;
    if state.army.units.iter().any(|unit| unit.raw == "h02P") && mto(state, 1, 100) > 35 {
        count = 2;
    }
    let us_flag = state.army.units.iter().any(|unit| unit.raw == "h0BG");
    if us_flag {
        count = 2;
    }
    if branch == 1 {
        if us_flag && state.round < 50 {
            state.select_wisps += count as i32;
        } else {
            for _ in 0..count {
                random_wisp(state);
            }
        }
    } else {
        // Search grants held e017 only in the autonomous profile; compat appends pool KE.
        if state.config.profile == "autonomous" {
            state.held_e017 += count;
        } else {
            for _ in 0..count {
                let pool = state.map.pool("KE");
                let raw = state.rng.choice(&pool);
                let unit = state.make_unit(&raw);
                state.army.add(unit).expect("search e017");
            }
        }
    }
    if state.config.profile == "autonomous" {
        let roll = mto(state, 1, 1000);
        state.berries += crate::berry::search_gain(roll as i32, state.lost);
    }
}

/// `env._search` (`eqo` :50985 -> `bqt` :22750 -> `xjF` :22706).
pub(crate) fn search(state: &mut EpisodeState) {
    if !state.search_unlocked {
        return;
    }
    let autonomous = state.config.profile == "autonomous";
    if autonomous && state.search_bonus <= 0 && state.game_time + 1e-9 < state.search_ready_at {
        return;
    }
    if state.search_bonus > 0 {
        state.search_bonus -= 1;
    } else {
        let cd = state.search_cooldown.unwrap_or(100.0);
        state.search_ready_at = state.game_time + cd;
        let per_round = f64::from(state.config.round_seconds(state.round));
        state.search_ready_round = state.round + (cd / per_round).ceil().max(1.0) as u32;
    }
    if !autonomous {
        apply_xj_search_payout(state);
        return;
    }
    let has_nami = state.army.units.iter().any(|unit| unit.raw == "h02P");
    let has_robin = state.army.units.iter().any(|unit| unit.raw == "h0BG");
    let radius = if has_nami && has_robin {
        1125.0
    } else if has_nami || has_robin {
        978.0
    } else {
        crate::hidden::TREASURE_ABILITY_RADIUS
    };
    let hits = crate::hidden::treasure_walk(&mut state.treasures, state.army_xy, radius);
    for _ in hits {
        apply_xj_search_payout(state);
        state.treasure_searches += 1;
        if state.treasure_searches == crate::hidden::TREASURE_HUNTER_SOLO_SEARCHES {
            state.lumber += crate::hidden::TREASURE_HUNTER_LUMBER;
            state.hero_aa_step();
            record_shared_mission(state);
        }
    }
}

/// The death bodies behind one hidden target in `autonomous` (FOUNDATION checkpoint 11). Only the
/// seven [`crate::hidden::HIDDEN_UO_MISSIONS`] bodies charge `UO`; `creep1`/`creep2` reach none,
/// and `creep3`'s `fwt` (`:52185-:52196`) runs only the `AA` tail (`:52192-:52195`). The `seaking`
/// body `C5o` first gives every group hero 325 XP (`:7717`, `QB` = `S5o` `:27175`) and the
/// `admiral` body `HUt` 600 XP (`:14635`, `fe` = `dUt` `:49285`); every `UO` body then runs the
/// `AA` tail (e.g. `:7725-:7728`, `:14656-:14659`).
pub(crate) fn hidden_death_bodies(state: &mut EpisodeState, name: &str) {
    match name {
        "seaking" => state.hero_xp_group(325.0),
        "admiral" => state.hero_xp_group(600.0),
        _ => {}
    }
    let uo_body = crate::hidden::HIDDEN_UO_MISSIONS
        .iter()
        .any(|(target, _, _, _)| *target == name);
    if uo_body {
        state.hero_aa_step();
        record_shared_mission(state);
    } else if name == "creep3" {
        state.hero_aa_step();
    }
}

/// `CQF` `:8203-:8206`: while the seaking `tC` lives (created at game start by `b9o` `:36495`,
/// cleared only by its own death body `C5o` `:7704`), the trait body deals it
/// `aVo(...,max life,2.,2.,CHAOS,UNIVERSAL)`: `yto(2.,2.)` (`:4470-:4477`) steps the shared `OI`
/// once and returns 2, so the hit is twice the seaking's maximum life. The port's damage model
/// does not reduce `DAMAGE_TYPE_UNIVERSAL` by armour ([`crate::episode`] `proc_amount`) and the
/// map's chaos row is at least 0.5 against every defence type, so the hit is lethal: the death
/// pays the seaking reward and runs `C5o` (`AA` is still non-negative here, `PC` not yet set).
pub(crate) fn cqf_dismisses_the_seaking(state: &mut EpisodeState) {
    if state.hidden_done.contains("seaking") {
        return;
    }
    let _ = crate::episode::rolled_factor(2.0, 2.0, &mut state.shared);
    state.oi = state.shared.state();
    state.hidden_hp.insert("seaking".to_owned(), 0.0);
    state.hidden_done.insert("seaking".to_owned());
    state.hidden_travel.remove("seaking");
    hidden_reward(state, "seaking");
    hidden_death_bodies(state, "seaking");
}

/// One shared-mission completion. The map's eight bodies all read:
/// ```text
/// if UO>=7 then
///     set UO=UO+1
///     call iEt()
/// else
///     set UO=UO+1
/// endif
/// ```
/// so `true` means the ritual fired. `iEt` :7686-:7696 prints the unlock and `:7695` sets `jj`.
pub(crate) fn record_shared_mission(state: &mut EpisodeState) {
    let reached = state.shared_missions >= 7;
    state.shared_missions += 1;
    if reached {
        state.ponegryph_unlocked = true;
    }
}

/// The region test behind [`parse_glyph`]: `xao` is registered as an ENTER action over
/// `ei` (`:81332` `Rect(-8896.,6304.,-8640.,6592.)`), so the anchor must be inside that rect. The
/// port keeps one `army_xy` anchor instead of per-unit positions, so the test is measured from the
/// anchor, the same way `stun_army` measures its 600 radius.
pub(crate) fn parse_glyph_admitted(state: &EpisodeState) -> bool {
    state.army_xy.0 >= -8896.0
        && state.army_xy.0 <= -8640.0
        && state.army_xy.1 >= 6304.0
        && state.army_xy.1 <= 6592.0
}

/// `xao` `:77108-:77160`, reached by entering region `ei` (`:81332`). The admission checks run in
/// the map's order via [`crate::berry::ponegryph_admit`]: unlocked (`jj`), not already running
/// (`nj`), no decode ability among the eight at `:77118`, and not `Aloc` (`:77124`). A pass pauses
/// the decoder for `ponegryph_duration` seconds, 50 when a 해석자 is present (`JO`, `:77152`) and
/// 150 otherwise (`:77155`).
pub(crate) fn parse_glyph(state: &mut EpisodeState) {
    if !parse_glyph_admitted(state) {
        return;
    }
    state.ensure_ids();
    let units: Vec<(UnitId, String, Vec<String>)> = state
        .army
        .units
        .iter()
        .map(|unit| (unit.uid, unit.raw.clone(), state.map.unit_abilities(&unit.raw)))
        .collect();
    for (uid, raw, abilities) in units {
        let borrowed: Vec<&str> = abilities.iter().map(String::as_str).collect();
        let locust = abilities
            .iter()
            .any(|ability| ability == crate::berry::PONEGRYPH_LOCUST);
        if crate::berry::ponegryph_admit(
            state.ponegryph_unlocked,
            state.ponegryph_in_progress,
            &borrowed,
            locust,
        )
        .is_err()
        {
            continue;
        }
        // `:77140` `call PauseUnit(Iao,true)` then the timer: the decoder is held for the whole
        // channel. Under `autonomous`, `ponegryph_decoder_uid` suspends that unit in combat.
        state.ponegryph_in_progress = true;
        state.ponegryph_decoder = Some(raw);
        state.ponegryph_decoder_uid = Some(uid);
        state.ponegryph_seconds_left =
            crate::berry::ponegryph_duration(state.ponegryph_decoder_present);
        return;
    }
}

/// `Aao` `:6060-:6078`, run by the timer `rV` (`:79485`). It unpauses the decoder and, unless
/// `Pp`, pays one berry to every connected player (`CO[p]`), which is
/// [`crate::berry::ponegryph_gain`]. The channel can also abort on the decoder's death (`vao`
/// `:73979-:73998`), so a dead decoder pays nothing.
pub(crate) fn finish_glyph_channel(state: &mut EpisodeState) {
    state.ponegryph_in_progress = false;
    state.ponegryph_seconds_left = 0.0;
    let decoder_uid = state.ponegryph_decoder_uid.take();
    let Some(decoder) = state.ponegryph_decoder.take() else {
        return;
    };
    let alive = decoder_uid.map_or_else(
        || state.army.units.iter().any(|unit| unit.raw == decoder),
        |uid| state.army.units.iter().any(|unit| unit.uid == uid),
    );
    // `Aao` :6071-:6077: one berry per connected player. The port runs player 0 only; the `Pp`
    // gate is :6069.
    let payout = crate::berry::ponegryph_payout(alive, state.lost, [true, false, false, false]);
    state.berries += payout[0];
    // `Aao` :6109 `set jj=false`: a successful completion spends the unlock, while the failure
    // branch (:6110-:6131) and `vao` (:73979-:73998) leave it set.
    state.ponegryph_unlocked =
        crate::berry::ponegryph_unlocked_after(alive, state.ponegryph_unlocked);
}

/// `EZt` `:10338-:10360`, registered by `call Kdt(12,$4130564f,D2)` at :81964.
///
/// `A0VO` is H09I's 특성강화 cast. The guard is `:10343`
/// `if GetPlayerState(SZt,PLAYER_STATE_RESOURCE_FOOD_USED)<4 then` - and `FOOD_USED` here is the
/// TRAIT-POINT counter, not unit supply: the refusal text at `:10344` says 특성포인트, and the only
/// two writers that raise it are `VMt` `:31067` (h0AL purchase, announced as 특성포인트 1 획득 at
/// `:31066`) and `UPo` `:5725` (특성공학). [`EpisodeState::traits`] is that counter, which is why the
/// point spend and [`crate::traits::TRAIT_COST_POINTS`] share the same `i64`.
///
/// The body then
///
/// * `:10353` `call CreateUnitAtLoc(SZt,$68303449,kZt,bj_UNIT_FACING)` summons **`h04I`**: the
///   literal's four bytes are `h` `0` `4` `I`. `h049` is `$68303439` - a different unit, produced by
///   the 조합 recipe `IM08` (`h03A`+`h02Y`+`h032`+10 wood), not by this ability. `h04I` is Laboon
///   (`uabi` `Avul,A0VI,A0VK,A0VN`), a support body with no top-tier marker, so this cast does not
///   raise `top_tier`;
/// * `:10354` `call SetPlayerAbilityAvailable(SZt,$4130564f,false)` latches the cast for the whole
///   PLAYER, which is why the port writes [`EpisodeState::player_disabled_abilities`] rather than
///   `Attacker::removed` (a per-unit list cannot express it);
/// * `:10355` subtracts the four points, and only after the create succeeds.
///
/// Returns whether the cast fired. A second call is refused by the player-wide latch; the summoned
/// `h04I` does not carry `A0VO` either, so it can never be the caster of a second ascend.
pub fn ascend(state: &mut EpisodeState) -> bool {
    let cost = i64::from(crate::traits::TRAIT_COST_POINTS);
    if state.traits < cost {
        return false;
    }
    if state.player_disabled_abilities.contains(ASCEND_ABILITY) {
        return false;
    }
    // The cast needs a live carrier: H09I is the only unit whose `uabi` list holds `A0VO`.
    if !state
        .army
        .units
        .iter()
        .any(|unit| unit.has_ability(ASCEND_ABILITY))
    {
        return false;
    }
    // `:10352` `GetStartLocationLoc(GetPlayerStartLocation(Player(nZt)))`, and `:84095` fixes
    // player 0's start at (-3776, 4480). The port has no per-player start table, so the body lands
    // there instead of at a per-player origin.
    let unit = state
        .make_unit(ASCEND_SUMMON)
        .with_position((-3776.0, 4480.0));
    if state.army.add(unit).is_err() {
        return false;
    }
    state.traits -= cost;
    state
        .player_disabled_abilities
        .insert(ASCEND_ABILITY.to_owned());
    true
}

/// `env._dig` + `episode.dig_item`: 90% normal pool, else unique; a claim removes the entry.
/// Map: jyo :56191-:56193.
/// `UnitDamagePointLoc(caster, 0., radius, loc, damage, ...)`: lane rows whose 2-D position is within
/// `radius` of `point` take `damage`. `position: f64` is a distance along the four-segment loop, so
/// `episode::pos_at` turns it into the world coordinate `UnitDamagePointLoc` measures from.
fn finish_kc_damage_deaths(state: &mut EpisodeState, state_now: f64) {
    let mut dead_rows = Vec::new();
    let mut survivors = Vec::with_capacity(state.line.len());
    for row in std::mem::take(&mut state.line) {
        if row.hp > 0.0 {
            survivors.push(row);
        } else {
            dead_rows.push(row);
        }
    }
    state.line = survivors;
    for dead in &dead_rows {
        if crate::episode::on_lane_row_died(state, dead, state.round, state_now) {
            state.have_r00h = true;
        }
    }
}

pub(crate) fn damage_point(state: &mut EpisodeState, point: (f64, f64), radius: f64, damage: f64) {
    let state_now = state.game_time;
    for row in &mut state.line {
        let at = crate::episode::pos_at(row.position);
        if (at.0 - point.0).hypot(at.1 - point.1) <= radius {
            // FOUNDATION checkpoint 14-D: `B07S` (berserk) raises every damage taken.
            row.hp -= damage * row.a11y.damage_taken(state_now);
        }
    }
    finish_kc_damage_deaths(state, state_now);
}

/// `Uyo` `:30898-:30931`: spend one `Jv` stack and swap-remove one entry from the unique pool. The
/// draw index is `Mto(0, pN-1)` on the SHARED OI (`:30914`); `Vvo(...,1)` swap-removes the entry
/// (`:15160-:15176`), and an empty pool pays nothing (`:30911-:30913`), which is why the mask
/// refuses the token in that state. `pN` is the ONE unique pool: `myo`/`dig`/`uyo`/`Uyo` all draw
/// from it, so this handler claims from `item_pool_unique` rather than a second copy.
/// Q000 고고학자 payout: `:64628` `XEt(Player(xkF),2)` = 2 select wisps and `:64629`
/// `yEt(Player(xkF),1)` = 1 held wisp, both `CreateUnit` through `:4741`, paid once by the
/// `:64639` done flag. The payout lands on the model's own wisp fields rather than private
/// counters: `XEt`'s two `e018` units become pending select wisps
/// ([`EpisodeState::select_wisps`], spent by the select-wisp action) and `yEt`'s one `e0IX`
/// becomes a held wisp ([`EpisodeState::held_wisps`], the same e0IX that `grant_e0ix` and the
/// search/sell paths feed). The bodies are counted rather than spawned because `entity.rs`
/// carries no generic `CreateUnit` surface for those two rawcodes.
pub(crate) fn pay_archaeologist(state: &mut EpisodeState, player: usize) {
    let Some(payout) = crate::nav::archaeologist_payout(
        state.hv[player],
        state.archaeologist_assigned[player],
        state.archaeologist_done[player],
    ) else {
        return;
    };
    state.archaeologist_done[player] = true;
    state.select_wisps += payout.select_wisps as i32;
    state.held_wisps += i64::from(payout.held_wisps);
}

pub(crate) fn unique_dig(state: &mut EpisodeState) {
    if state.unique_dig_stack <= 0 || state.item_pool_unique.is_empty() {
        return;
    }
    let remaining = state.item_pool_unique.len() as i32;
    let index = mto(state, 0, i64::from(remaining - 1)) as usize;
    let taken = crate::nav::unique_pool_take(&mut state.item_pool_unique, index);
    state.unique_dig_stack -= 1;
    if let Some(spell) = taken {
        // `:30921` `set hv[Cyo]=hv[Cyo]+1`; `:30926` `call evo(Jyo,Eyo)` -> `Gvo` (`:15228`).
        state.hv[0] += 1;
        state.item_flags.insert(spell.clone());
        apply_item_effect(state, &spell);
        pay_archaeologist(state, 0);
    }
}

/// `A0JW` War Stomp stun radius: zero damage, 600 radius, 3 s on a non-hero and 1.5 s on a hero.
pub(crate) const STOMP_RADIUS: f64 = 600.0;

/// Apply the map's War Stomp stun to the owned army around `point`.
///
/// The RNF summon is created for `go`=Player(4) (`:78810`), and the alliance block `:84210-:84235`
/// puts Player(4) with 5-8, i.e. at war with 0-3; the stomp therefore lands on the PLAYER's army,
/// not on the Player(6) lane rows. The port models the army as one station anchor
/// (`EpisodeState::army_xy`), so every owned unit shares that position and the 600-radius test is
/// measured from it. Per-class duration comes from `lane::stun_seconds`.
pub(crate) fn stun_army(state: &mut EpisodeState, point: (f64, f64)) {
    let anchor = state.army_xy;
    if (anchor.0 - point.0).hypot(anchor.1 - point.1) > STOMP_RADIUS {
        return;
    }
    let heroes: Vec<bool> = state
        .army
        .units
        .iter()
        .map(|unit| is_hero_unit(state, &unit.raw))
        .collect();
    for (unit, hero) in state.army.units.iter_mut().zip(heroes) {
        unit.stun.apply_for(hero);
    }
}

pub(crate) fn kc_mana_cost(ability: &str, level: u32) -> Option<f64> {
    match ability {
        "A0BZ" => Some(if level >= 3 {
            0.0
        } else if level == 2 {
            333.0
        } else {
            500.0
        }),
        "A0BY" => Some(700.0),
        "A07X" => Some(620.0),
        "A07T" => Some(320.0),
        "A07U" => Some(200.0),
        "A095" => Some(300.0),
        "A0UY" => Some(0.0),
        "A0J2" => Some(100.0),
        "A07W" => Some(100.0),
        "A082" => Some(80.0),
        "A07Z" => Some(150.0),
        "A07V" => Some(25.0),
        "A081" => Some(90.0),
        _ => None,
    }
}

pub(crate) fn kc_cooldown(ability: &str, level: u32) -> f64 {
    match ability {
        "A0BZ" => {
            if level >= 3 {
                150.0
            } else if level == 2 {
                66.0
            } else {
                100.0
            }
        }
        "A07T" => {
            if level >= 2 {
                100.0
            } else {
                150.0
            }
        }
        "A07U" => 30.0,
        "A07W" => {
            if level >= 2 {
                25.0
            } else {
                17.0
            }
        }
        "A082" => 30.0,
        "A081" => 4.0,
        "A095" => 150.0,
        "A07X" => 170.0,
        "A0J2" => 5.0,
        "A0UY" => 0.0,
        _ => 0.0,
    }
}

/// First owned `h089` (`AI21` 버스터콜 지령서) whose lv3 `A0BZ` is off its 150s cooldown.
pub(crate) fn ready_h089_a0bz(state: &EpisodeState) -> Option<crate::unit::UnitId> {
    state.army.units.iter().find_map(|u| {
        let ready = state
            .h089_a0bz_ready_at
            .get(&u.uid)
            .copied()
            .unwrap_or(0.0)
            <= state.game_time + 1e-9;
        (u.uid > 0
            && u.raw == "h089"
            && u.ability_level("A0BZ") >= 3
            && !u.removed.contains("A0BZ")
            && ready)
            .then_some(u.uid)
    })
}

/// `Kdt(12,...)` `:83279-:83289`: the 도움소 casts. Each handler is quoted at its arm; `amcs`
/// and `acdn` are engine-side, so mana spend and cooldowns are modelled here.
pub(crate) fn kc_cast(state: &mut EpisodeState, token: &str) {
    let mut parts = token.split(':');
    parts.next();
    let Some(ability) = parts.next() else {
        return;
    };
    let point = match (parts.next(), parts.next()) {
        (Some(x), Some(y)) => match (x.parse::<f64>(), y.parse::<f64>()) {
            (Ok(x), Ok(y)) => Some((x, y)),
            _ => return,
        },
        _ => None,
    };
    if ability == "A0BZ" {
        let Some(point) = point else { return };
        if state
            .army
            .units
            .iter()
            .any(|u| u.raw == "h089" && u.uid == 0)
        {
            state.ensure_ids();
        }
        if let Some(h089_uid) = ready_h089_a0bz(state) {
            damage_point(state, point, 450.0, 7_000_000.0);
            state
                .h089_a0bz_ready_at
                .insert(h089_uid, state.game_time + kc_cooldown("A0BZ", 3));
            return;
        }
    }
    if !state.kc.levels.contains_key(ability) || state.kc.removed.contains(ability) {
        return;
    }
    if state.kc.cooldowns.get(ability).copied().unwrap_or(0.0) > state.game_time + 1e-9 {
        return;
    }
    let level = state.kc.levels.get(ability).copied().unwrap_or(1);
    if ability == "A0BZ" && level > 2 {
        return;
    }
    let Some(cost) = kc_mana_cost(ability, level) else {
        return;
    };
    if state.kc.mana < cost {
        return;
    }
    let mut cast_fired = false;
    match ability {
        // `DMt` `:9235-9248`: 450 radius, 10000000. at level 2 else 7000000., CHAOS/UNIVERSAL.
        "A0BZ" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            let damage = if level == 2 {
                10_000_000.0
            } else {
                7_000_000.0
            };
            damage_point(state, point, 450.0, damage);
            cast_fired = true;
        }
        // `Qro` `:25502-:25511`: the mana potion grants 300 (`:25510`) and steps its own ability
        // level, removing it at level 3 (`:25504-:25508`). Cost 0, so it is the enabler for the rest.
        "A0UY" => {
            state.kc.mana = (state.kc.mana + 300.0).min(crate::episode::H08A_MANA_POOL);
            if level >= 3 {
                state.kc.removed.insert("A0UY".to_owned());
                state.kc.levels.remove("A0UY");
            } else {
                state.kc.levels.insert("A0UY".to_owned(), level + 1);
            }
            cast_fired = true;
        }
        // `SHt` `:27407-:27445`: 마더플레임. Deduct 300, capture remaining mana, zero mana,
        // deal `10 * (300_000 + 1_000 * rem)` (`ATTACK_TYPE_CHAOS`, `DAMAGE_TYPE_UNIVERSAL`) in 800 radius.
        "A095" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            let rem = state.kc.mana;
            state.kc.mana = 0.0;
            let state_now = state.game_time;
            let lane_raw = state.map.round_unit(state.round).unwrap_or_default();
            let base_dmg = 10.0 * (300_000.0 + 1_000.0 * rem);
            for row in &mut state.line {
                let at = crate::episode::pos_at(row.position);
                if (at.0 - point.0).hypot(at.1 - point.1) <= 800.0 {
                    let target_raw = row.boss_raw.as_deref().unwrap_or(lane_raw);
                    let mult = state
                        .map
                        .type_multiplier_kind(Some(crate::misc::AttackKind::Chaos), target_raw);
                    row.hp -= base_dmg * mult * row.a11y.damage_taken(state_now);
                }
            }
            finish_kc_damage_deaths(state, state_now);
            cast_fired = true;
        }
        // `w3a A07X` + `UTo :85102-85103`: 독약 (ANab), 500 radius.
        // Lv1: 400_000 magic + -20 armor (5.0s); Lv2: 600_000 magic + -25 armor (10.0s).
        "A07X" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            let state_now = state.game_time;
            let (base_dmg, delta, dur) = if level >= 2 {
                (600_000.0, -25.0f32, 10.0)
            } else {
                (400_000.0, -20.0f32, 5.0)
            };
            let lane_raw = state.map.round_unit(state.round).unwrap_or_default();
            for idx in 0..state.line.len() {
                let at = crate::episode::pos_at(state.line[idx].position);
                if (at.0 - point.0).hypot(at.1 - point.1) <= 500.0 {
                    let target_raw = state.line[idx].boss_raw.as_deref().unwrap_or(lane_raw);
                    let mult = state
                        .map
                        .type_multiplier_kind(Some(crate::misc::AttackKind::Spells), target_raw);
                    let taken = state.lane_taken_scale(
                        state.map,
                        idx,
                        crate::story::IncomingAttack::Magic,
                    );
                    let d_taken = state.line[idx].a11y.damage_taken(state_now);
                    state.line[idx].hp -= base_dmg * mult * taken * d_taken;
                }
            }
            finish_kc_damage_deaths(state, state_now);
            let buff_id = crate::spell::type_id("B06Y");
            for (idx, row) in state.line.iter().enumerate() {
                let at = crate::episode::pos_at(row.position);
                if (at.0 - point.0).hypot(at.1 - point.1) <= 500.0 {
                    let key = crate::spell::lane_key(idx, row.sid);
                    state.spell_buffs.entry(key).or_default().insert(
                        buff_id,
                        crate::spell::Buff {
                            kind: crate::spell::BuffKind::Armor { delta },
                            level: level as i32,
                            from: state_now,
                            until: state_now + dur,
                        },
                    );
                }
            }
            cast_fired = true;
        }
        // `gvF` `:53405-:53418`: at level 2, 2_200_000 plus max-life CHAOS/UNIVERSAL rider on nearest lane row.
        "A07W" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            if level >= 2 {
                if state.config.profile == "autonomous" {
                    let state_now = state.game_time;
                    if let Some((idx, _)) = state.line.iter().enumerate().min_by(|(_, a), (_, b)| {
                        let pa = crate::episode::pos_at(a.position);
                        let pb = crate::episode::pos_at(b.position);
                        let da = (pa.0 - point.0).hypot(pa.1 - point.1);
                        let db = (pb.0 - point.0).hypot(pb.1 - point.1);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    }) {
                        let lane_raw = state.map.round_unit(state.round).unwrap_or_default();
                        let row = &mut state.line[idx];
                        let target_raw = row.boss_raw.as_deref().unwrap_or(lane_raw);
                        let max_hp = if row.max_hp > 0.0 { row.max_hp } else { row.hp };
                        let chaos_mult = state
                            .map
                            .type_multiplier_kind(Some(crate::misc::AttackKind::Chaos), target_raw);
                        let rider = if row.is_enraged {
                            0.20 * max_hp * chaos_mult
                        } else if row.boss_raw.is_some() {
                            0.05 * max_hp * chaos_mult
                        } else {
                            0.0
                        };
                        row.hp -= (2_200_000.0 + rider) * row.a11y.damage_taken(state_now);
                        finish_kc_damage_deaths(state, state_now);
                    }
                } else {
                    damage_point(state, point, 0.0, 2_200_000.0);
                }
            }
            cast_fired = true;
        }
        // `dwt` `:49752-:49767`: one FOOD_USED (trait point) buys one 선택위습 `XEt` (`:49764`), gated on R009/search & !disabled.
        "A082" => {
            if state.config.profile == "autonomous" {
                if state.traits <= 0
                    || !(state.mission_techs.contains("R009") || state.search_unlocked)
                    || state.player_disabled_abilities.contains("A082")
                {
                    return;
                }
                state.kc.mana -= cost;
                state.traits -= 1;
                state.select_wisps += 1;
                state.wisp_grants += 1;
                cast_fired = true;
            } else {
                if state.population == 0 {
                    return;
                }
                state.kc.mana -= cost;
                state.population -= 1;
                state.wisp_grants += 1;
                cast_fired = true;
            }
        }
        // `OSt` `:22888-:22901`: instant-kill the target unless it carries the tag set at `:22890`.
        // The map issues `stop` and refuses in that case, so the cast has no effect there.
        "A081" => {
            state.kc.mana -= cost;
            cast_fired = true;
        }
        // `JHt` `:16879-:16886` / `JIF` `:16887-:16892`: 625 radius, 2_250_000 + 0.0175 * max_hp.
        "A07T" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            if state.config.profile == "autonomous" {
                let state_now = state.game_time;
                for row in &mut state.line {
                    let at = crate::episode::pos_at(row.position);
                    if (at.0 - point.0).hypot(at.1 - point.1) <= 625.0 {
                        let max_hp = if row.max_hp > 0.0 { row.max_hp } else { row.hp };
                        let dmg = 2_250_000.0 + 0.0175 * max_hp;
                        row.hp -= dmg * row.a11y.damage_taken(state_now);
                    }
                }
                finish_kc_damage_deaths(state, state_now);
            } else {
                damage_point(state, point, 625.0, 2_250_000.0);
            }
            cast_fired = true;
        }
        // `Uxt` = `RNF` (`:80595`, registered for A07U by `Kdt(12,$41303755,Uxt)` `:83289`): the
        // handler creates h0F5 at the spell target for `go`=Player(4) (`:78810`, `:26302`), orders
        // `stomp` (`:26304`), and applies a 1 s timed life only while the summon carries Aloc
        // (`:26305-:26307`). h0F5's w3u uabi already carries Aloc, so that guard is always true for
        // this summon: there is no non-locust path and the timed life always runs. The stomp is
        // A0JW (base AOws): `Wrs1@1 = 0.0` (zero damage), 600 radius, 3 s on a non-hero and 1.5 s
        // on a hero. `IssueImmediateOrder(rNF,"stomp")` applies the buff at cast time, so the stun
        // is applied here regardless of the summon's 1 s life. The body itself is now carried by
        // the spawned-object model (`spawn_h0f5`, autonomous only); the stomp adds no damage.
        "A07U" => {
            let Some(point) = point else { return };
            state.kc.mana -= cost;
            let _ = state.spawn_h0f5(point);
            stun_army(state, point);
            cast_fired = true;
        }
        // `U5o` `:29480-:29488` damages only the CASTER itself, the h08A helper. The helper's
        // war3map.w3u row has no uhpm override and its uabi carries Avul (invulnerable), so the
        // self-damage is inert. This cast is NOT offered by the mask.
        "A0BY" => {}
        _ => {}
    }
    if cast_fired {
        let cd = kc_cooldown(ability, level);
        if cd > 0.0 {
            state
                .kc
                .cooldowns
                .insert(ability.to_owned(), state.game_time + cd);
        }
    }
}

pub(crate) fn dig(state: &mut EpisodeState) {
    if state.dig_stack <= 0 {
        return;
    }
    let autonomous = state.config.profile == "autonomous";
    state.dig_stack -= 1;
    let roll = if autonomous {
        mto(state, 1, 100)
    } else {
        state.rng.randint(1, 100)
    };
    let use_normal =
        (roll <= 90 && !state.item_pool_normal.is_empty()) || state.item_pool_unique.is_empty();
    let pool_len = if use_normal {
        state.item_pool_normal.len()
    } else {
        state.item_pool_unique.len()
    };
    if pool_len == 0 {
        return;
    }
    let index = if autonomous {
        mto(state, 0, pool_len as i64 - 1) as usize
    } else {
        state.rng.randint(0, pool_len as i64 - 1) as usize
    };
    let item = {
        let pool = if use_normal {
            &mut state.item_pool_normal
        } else {
            &mut state.item_pool_unique
        };
        if autonomous {
            crate::nav::unique_pool_take(pool, index).expect("non-empty pool")
        } else {
            pool.remove(index)
        }
    };
    if !use_normal {
        // `:56185` `set hv[pyo]=hv[pyo]+1`; the normal branch writes the separate `jv` (`:56176`).
        // The port is single-player, so the grant is attributed to player 0.
        state.hv[0] += 1;
    }
    state.item_flags.insert(item.clone());
    apply_item_effect(state, &item);
    if !use_normal {
        pay_archaeologist(state, 0);
    }
}

/// `Mpo` `:20893-:20925`: `A0KP` converts 4 normal dig stacks (`Ov`) into 1 unique dig stack (`Jv`).
pub(crate) fn convert_dig(state: &mut EpisodeState) {
    if state.config.profile != "autonomous"
        || state.dig_stack < 4
        || state.unique_dig_stack >= crate::nav::UNIQUE_DIG_STACK_MAX
    {
        return;
    }
    state.dig_stack -= 4;
    state.unique_dig_stack += 1;
}

/// `o9F` :62547-:62595, the `A0KQ` treasure-box open. `ShowUnit(unit,false)` + `KillUnit` always
/// run first (:62554-:62555); the roll is `Mto(1,100)` (:62549). Returns the branch the map took,
/// or `None` when no live `h075` chest exists.
pub(crate) fn open_treasure_box(state: &mut EpisodeState, player: usize) -> Option<crate::berry::TreasureBox> {
    if !state.chest_target_available() {
        return None;
    }
    state.spawns.remove_first(crate::entity::H075_RAW)?;
    let roll = mto(state, 1, 100) as i32;
    let branch = crate::berry::treasure_box_open(roll, state.treasure_maps[player]);
    match branch {
        // `:62558` `call yEt(Player(H5o),1)`: the same e0IX grant the other yEt sites use.
        crate::berry::TreasureBox::Wisp => grant_e0ix(state, 1),
        // `:62561` `call SetPlayerState(Player(H5o),PLAYER_STATE_RESOURCE_LUMBER` + 1.
        crate::berry::TreasureBox::Lumber => state.lumber += 1,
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
        // `:62564-:62587`: `up[p]` reaches 0. `:62565` pays `gE[p] += 10` berries; `:62568`
        // `mkF(wW[H5o],$41304b56,true)` adds the record-guide ability `A0KV` (an `Aimp` row with
        // no data fields) to the player's granted set; `:62569-:62572` add A0KT, A0KU, A0KS and
        // A0KR to the player's unit; `:62573-:62574` add ten to `lp` and `Iv`.
        //
        // A0KU is the `AHad` row (`Had1@1` = -30, `aare@1` = 1850, `atar` enemies), which is
        // exactly the shape `episode::data_aura` accepts, and `item_auras` feeds the lane armour
        // sum. A0KT/A0KS/A0KR are `AOae`/`ACac` rows with no `AHad` field, so they go through
        // `EpisodeState::apply_one_piece_auras` into `item_aura_extents`.
        //
        // `lp` is `EpisodeState::a11s_level`: both start at 21 (`:57269`), the port's `AI20` item
        // adds the same 5 that `$41493230` gives `lp` (`:15221`), and `damage_scale` reads it, so
        // `lp += 10` is a consumed write. `Iv` (line-zone magic resistance, starts at 26,
        // `:57268`) has no consumer, so it is tracked on a skipped field only.
        crate::berry::TreasureBox::OnePiece => {
            state.treasure_maps[player] = 0;
            state.berries += crate::berry::one_piece_gain(0);
            state
                .item_flags
                .insert(crate::berry::ONE_PIECE_RECORD_ABILITY.to_owned());
            state.item_auras.push(DataAura {
                ability: "A0KU".to_owned(),
                armor: -30.0,
                radius: 1850.0,
                armor_levels: vec![-30.0],
                radius_levels: vec![1850.0],
                buff: crate::spell::type_id("B03J"),
                effective_radius_levels: vec![1850.0],
                requires_sapper: false,
                excludes_sapper: false,
                excludes_ancient: false,
            });
            // `:62569-:62572`: A0KU stays on the `DataAura` armour path above; A0KT (attack speed
            // +0.3), A0KR (damage taken +0.3) and A0KS (enemy movement slow -0.3) go through the
            // extent constructor, which reads `map.aura_ext_rows`. A0KS is recorded but has no
            // consumer: lane bodies move by their spawn-table `speed`.
            state.apply_one_piece_auras();
            state.a11s_level += 10;
            state.iv[player] += 10;
        }
        // `:62590` `set B5o=Mto($7d0,$1388)` pays that gold to the player.
        crate::berry::TreasureBox::Gold => state.gold += mto(state, 2000, 5000) as i32,
    }
    Some(branch)
}

/// `myo` :15230-:15267: claim a specific item rawcode from `oN` (`item_pool_normal`, :15235-:15245)
/// or `nN` (`item_pool_unique`, :15246-:15259, incrementing `hv[p]` at :15254), then run `evo`
/// (:15225-:15229: record flag + `Gvo` effect) and `TriggerEvaluate(sQ)` (:15263: archaeologist).
/// Callers such as `mmt` (:68729-:68736) and `RPF` (:19611-:19618) guard against duplicate claims in
/// `vN` before calling `myo`, so `item_flags.contains(item)` returns `false` early.
pub(crate) fn claim_myo(state: &mut EpisodeState, item: &str) -> bool {
    if state.item_flags.contains(item) {
        return false;
    }
    let claimed = if let Some(pos) = state.item_pool_normal.iter().position(|entry| entry == item) {
        crate::nav::unique_pool_take(&mut state.item_pool_normal, pos);
        true
    } else if let Some(pos) = state.item_pool_unique.iter().position(|entry| entry == item) {
        crate::nav::unique_pool_take(&mut state.item_pool_unique, pos);
        // `:15254` `set hv[pyo]=hv[pyo]+1`
        state.hv[0] += 1;
        true
    } else {
        false
    };
    if claimed {
        state.item_flags.insert(item.to_owned());
        apply_item_effect(state, item);
        pay_archaeologist(state, 0);
    }
    claimed
}

/// `episode.apply_item_effect`: only the decoded magnitudes are applied.
///
/// Shared with the story reward rolls (`story.rs::pay_story_roll`), which call the same `Gvo`
/// branches as the dig path.
pub(crate) fn apply_item_effect(state: &mut EpisodeState, item: &str) {
    let autonomous = state.config.profile == "autonomous";
    match item {
        "AI00" => state.item_as += 0.10,
        // `Gvo` :15180-:15181: `elseif Lvo==$41493031 then call UnitAddAbility(y[mvo],$41304e58)`
        // (`war3map.w3a` `A0NX`, base `ACac`, `Cac1@1 = 0.14`, `aare@1 = 99999`).
        "AI01" if autonomous => state.item_dmg += 0.14,
        // `Gvo` `:15182-:15183`: `AI02` grants `A0NZ` (`AUau` +0.5/s flat HP regen, radius 99999);
        // `compat` keeps the legacy `+0.14 item_dmg`.
        "AI02" => {
            if autonomous {
                if !state.item_regen_auras.iter().any(|(id, _)| id == "A0NZ") {
                    let aura = state
                        .map
                        .regen_aura_rows
                        .get("A0NZ")
                        .copied()
                        .unwrap_or(crate::episode::DataRegenAura {
                            mana_regen: 0.0,
                            life_regen: 0.5,
                            radius: 99_999.0,
                            self_only: false,
                            not_self: false,
                        });
                    state.item_regen_auras.push(("A0NZ".to_owned(), aura));
                }
            } else {
                state.item_dmg += 0.14;
            }
        }
        "AI03" => {
            state.item_auras.push(DataAura {
                ability: "A0O0".to_owned(),
                armor: -6.0,
                radius: 1850.0,
                armor_levels: vec![-6.0],
                radius_levels: vec![1850.0],
                buff: crate::spell::type_id("B04R"),
                effective_radius_levels: vec![1850.0],
                requires_sapper: false,
                excludes_sapper: false,
                excludes_ancient: false,
            });
        }
        // `Gvo` `:15186-:15197`: `AI04`->`A0O1`, `AI07`->`A0O4`, `AI08`->`A0O5`, `AI09`->`A0O6`.
        "AI04" | "AI07" | "AI08" | "AI09" if autonomous => {
            let ab = match item {
                "AI04" => "A0O1",
                "AI07" => "A0O4",
                "AI08" => "A0O5",
                _ => "A0O6",
            };
            if let Some(&(ext, rad)) = state.map.aura_ext_rows.get(ab) {
                if !state.item_aura_extents.iter().any(|(id, _, _)| id == ab) {
                    state.item_aura_extents.push((ab.to_owned(), ext, rad));
                }
            }
        }
        // `Gvo` `:15188-15191`: `AI05` grants `A0O2` (`AHab` +0.5/s mana regen), `AI06` grants
        // `A0O3` (`AUau` +0.3/s flat HP regen), both 99,999 radius on `y[mvo]`.
        "AI05" if autonomous => {
            if let Some(&aura) = state.map.regen_aura_rows.get("A0O2") {
                state.item_regen_auras.push(("A0O2".to_owned(), aura));
            }
        }
        "AI06" if autonomous => {
            if let Some(&aura) = state.map.regen_aura_rows.get("A0O3") {
                state.item_regen_auras.push(("A0O3".to_owned(), aura));
            }
        }
        "AI10" => state.search_cooldown = Some(80.0),
        "AI11" | "AI12" | "AI16" | "AI17" | "AI21" if autonomous => {
            state.active_items.insert(item.to_owned());
        }
        // `Gvo` `:15209-15210`: `AI14` grants `A0O7` (`AHad`, -3.0 armor, radius 1850, buff `B04S`).
        "AI14" if autonomous => {
            state.item_auras.push(DataAura {
                ability: "A0O7".to_owned(),
                armor: -3.0,
                radius: 1850.0,
                armor_levels: vec![-3.0],
                radius_levels: vec![1850.0],
                buff: crate::spell::type_id("B04S"),
                effective_radius_levels: vec![1850.0],
                requires_sapper: false,
                excludes_sapper: false,
                excludes_ancient: false,
            });
        }
        // `Gvo` `:15211-15216`: `AI15` researches `R035` (+0.2/s 도움소 mana regen) and `AI18`
        // researches `R03A` (+0.5/s 도움소 mana regen).
        "AI15" => {
            state.techs.insert("R035".to_owned());
        }
        "AI18" => {
            state.techs.insert("R03A".to_owned());
        }
        // `Gvo` `:15217-15219`: `AI19` adds `+5` to `Iv` (line magic defense -5%).
        "AI19" => state.iv[0] += 5,
        "AI20" => state.a11s_level += 5,
        "AI13" => {
            state.line_gold_mult += 1.0;
            state.wood_stock += 2;
        }
        _ => {}
    }
}

/// Activate one held one-shot dig item (`AI11`/`AI12`/`AI16`/`AI17`/`AI21`) under `autonomous`.
pub(crate) fn use_dig_item(state: &mut EpisodeState, id: &str) {
    if state.config.profile != "autonomous" || !state.active_items.remove(id) {
        return;
    }
    match id {
        // `Wvo` `:32643-:32665`: 3x `mto(1, 3)` -> 1: e0IX, 2: select_wisps, 3: e017.
        "AI11" => {
            for _ in 0..3 {
                match mto(state, 1, 3) {
                    1 => grant_e0ix(state, 1),
                    2 => state.select_wisps += 1,
                    _ => state.held_e017 += 1,
                }
            }
        }
        // `cvo` `:38574-:38580`: +`mto(2, 4)` lumber.
        "AI12" => {
            state.lumber += mto(state, 2, 4) as i32;
        }
        // `Qvo` `:25526-:25542`: spawn `h060` and `h05Y`.
        "AI16" => {
            let h060 = state.make_unit("h060");
            state.grant_army_unit(h060).expect("AI16 h060");
            let h05y = state.make_unit("h05Y");
            state.grant_army_unit(h05y).expect("AI16 h05Y");
        }
        // `Jvo` `:17634-:17675`: 1 `e016`, then 2x (`pvo=mto(1,3)`, `vvo=mto(1,100)`).
        "AI17" => {
            state.held_e016 += 1;
            for _ in 0..2 {
                let pvo = mto(state, 1, 3);
                let vvo = mto(state, 1, 100);
                if vvo <= 5 {
                    state.held_e019 += 1;
                } else if pvo == 1 {
                    state.held_e016 += 1;
                } else if pvo == 2 {
                    state.select_wisps += 1;
                } else {
                    state.held_e017 += 1;
                }
            }
        }
        // `Bpo` `:7294-:7303`: spawn `h089` with `A0BZ` at level 3.
        "AI21" => {
            let mut unit = state.make_unit("h089");
            unit.ability_levels.insert("A0BZ".to_owned(), 3);
            state.grant_army_unit(unit).expect("AI21 h089");
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// quests
// ---------------------------------------------------------------------------
