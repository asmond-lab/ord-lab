//! The action mask: `build_mask_with`, the per-family gates, and the availability lists the
//! policy reads.

use super::*;

/// `env.mask()` in the compat profile. Insertion order is observable and stable.
pub fn build_mask(state: &mut EpisodeState) -> Mask {
    build_mask_with(state, None)
}

/// [`build_mask`] plus the autonomous profile's dealt quest state.
pub fn build_mask_with(state: &mut EpisodeState, dealt: Option<&QuestState>) -> Mask {
    let mut mask = Mask::default();
    build_mask_into(&mut mask, state, dealt);
    mask
}

/// Whether `token` is one of the allowed keys of the mask `build_mask_with` would return.
///
/// `env._executable` answers "may this token run?" by building `self.mask()` and testing membership
/// (`ordr/env.py`), and the port copies that literally: every step on a token outside the handful of
/// scalar gates rebuilt the whole 232-recipe availability list, the per-unit order rows and the
/// berry/trait sweeps, three mask builds per decision (observe, the legal list, and this check).
///
/// This walks the same builder, so a token cannot be allowed here and refused there, and stops as
/// soon as the key has been written: the sections below the token's own family are never reached.
/// `MaskSink::done` is constant `false` for a [`Mask`], so the real build is unchanged.
pub fn mask_allows_with(state: &mut EpisodeState, dealt: Option<&QuestState>, token: &str) -> bool {
    let mut probe = TokenProbe { token, hit: false };
    build_mask_into(&mut probe, state, dealt);
    probe.hit
}

/// Where a mask build writes its rows.
///
/// One builder serves both the real [`Mask`] and the membership probe, so the two cannot drift.
trait MaskSink {
    fn insert(&mut self, key: impl AsRef<str>, status: &str);
    /// True once the sink has everything it was asked for; the builder may stop.
    fn done(&self) -> bool {
        false
    }
}

impl MaskSink for Mask {
    fn insert(&mut self, key: impl AsRef<str>, status: &str) {
        Mask::insert(self, key.as_ref(), status);
    }
}

/// The probe sink: keeps only whether `token` was offered as allowed.
struct TokenProbe<'a> {
    token: &'a str,
    hit: bool,
}

impl MaskSink for TokenProbe<'_> {
    fn insert(&mut self, key: impl AsRef<str>, status: &str) {
        if status == "allowed" && key.as_ref() == self.token {
            self.hit = true;
        }
    }

    fn done(&self) -> bool {
        self.hit
    }
}

/// The builder behind [`build_mask_with`] and [`mask_allows_with`].
///
/// Every insert goes through `sink`; nothing else about the walk depends on which sink it is.
fn build_mask_into<S: MaskSink>(
    sink: &mut S,
    state: &mut EpisodeState,
    dealt: Option<&QuestState>,
) {
    let _ = dealt;
    // `env._mask_impl` -> `_ensure_ids()`: ids are assigned here, not in `Army::add`.
    state.ensure_ids();
    let terminated = state.terminated();
    let gold = i64::from(state.gold);
    let wood = i64::from(state.lumber);
    let status = |ok: bool| if ok { "allowed" } else { "unavailable" };

    sink.insert("noop", status(!terminated));
    sink.insert("advance", status(!terminated));
    sink.insert(
        "buy_supply",
        status(!terminated && state.stock_supply > 0 && gold >= 100),
    );
    let gamble = |kind: &str, g: i64, w: i64| {
        !terminated && !state.locked_shops.contains(kind) && gold >= g && wood >= w
    };
    sink.insert("gamble", status(gamble("h06B", 200, 1)));
    sink.insert("gamble_h06B", status(gamble("h06B", 200, 1)));
    sink.insert("gamble_h06C", status(gamble("h06C", 1000, 2)));
    sink.insert(
        "isekai_gamble",
        status(
            !terminated
                && state.config.mode == "isekai"
                && state.h0aw_tickets > 0
                && gold >= 3500
                && wood >= 5,
        ),
    );
    sink.insert("gamble_h06D", status(gamble("h06D", 2000, 4)));
    sink.insert(
        "gamble_h069",
        status(!terminated && gold >= 500 && wood >= 1),
    );
    sink.insert(
        "fuse",
        status(!terminated && state.config.control_mode == "legacy" && can_fuse(state)),
    );
    // `env.py:835-837`: autonomous closes the bare token and the player picks one of uv[1..9].
    sink.insert(
        "select_wisp",
        status(state.config.profile != "autonomous" && !terminated && state.select_wisps > 0),
    );
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" {
        for raw in crate::episode::UV_RAWS {
            sink.insert(
                format!("select_wisp:{raw}"),
                status(!terminated && state.select_wisps > 0),
            );
        }
    }
    sink.insert(
        "sell_ship",
        status(!terminated && state.army.units.iter().any(|unit| unit.raw == "h060")),
    );
    // `env.py:839-842`: the recycle burst is cast by the unit itself, so autonomous names the uid.
    // The map's A0BB sale is fully modelled, but `ordr/episode.py:604-608` (`SELL_SHIPS = False`)
    // measured it as a regression on every difficulty (easy seeds 1000-1011: 5/12 wins / 37.92
    // rounds with selling vs 12/12 / 41.0 without), so the default autonomous mask does not offer
    // it until a policy can judge surplus. `EpisodeConfig::sell_units` enables the rows.
    sink.insert(
        "recycle",
        status(
            state.config.profile != "autonomous"
                && !terminated
                && state.army.units.iter().any(|unit| is_common(&unit.raw)),
        ),
    );
    if state.config.profile == "autonomous" && state.config.sell_units {
        for unit in &state.army.units {
            if unit.has_ability("A09G") {
                sink.insert(format!("recycle:{}", unit.uid), status(!terminated));
            }
        }
    }
    // `move:<uid>:<target>` and `stop:<uid>`: the map issues both as unit orders (`:5204`
    // `IssueImmediateOrder(f9F,"stop")`, `:5234` `IssueTargetOrder(VPt,"attack",HPt)`), and the port
    // can now honour them per unit because every `Attacker` carries its own `position`.
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" && !terminated {
        for unit in &state.army.units {
            sink.insert(
                format!("stop:{}", unit.uid),
                status(state.army_order.is_some()),
            );
            for target in MOVE_TARGETS {
                sink.insert(format!("move:{}:{target}", unit.uid), status(true));
            }
        }
    }
    // FOUNDATION checkpoint 57: `cast:<uid>` sits behind the same `order_actions` switch the other
    // player-issued orders take (twelve armed slots would otherwise dilute `advance` further), which
    // is a training-config choice, not a capability: the action parses and dispatches either way.
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" && !terminated && state.config.order_actions {
        // `cast:<uid>` - the body's own order-only active. The engine runs
        // such an ability from an order and the map's script never orders a player's body, so this
        // is the player's (the agent's) press. Offered once the row's `acdn` is up; a body with more
        // than one active also gets one token per row.
        for unit in &state.army.units {
            let Some(rows) = state.map.army_actives.get(&unit.raw) else {
                continue;
            };
            let ready = |ability: &str| {
                state
                    .army_kit_ready_at(unit.uid, ability)
                    .is_none_or(|next| next <= state.game_time + 1e-9)
            };
            let default = rows
                .iter()
                .find(|row| row.lands())
                .or_else(|| rows.first());
            if let Some(row) = default {
                sink.insert(format!("cast:{}", unit.uid), status(ready(&row.ability)));
            }
            if rows.len() > 1 {
                for row in rows {
                    sink.insert(
                        format!("cast:{}:{}", unit.uid, row.ability),
                        status(ready(&row.ability)),
                    );
                }
            }
        }
    }
    if sink.done() {
        return;
    }
    sink.insert(
        "buy_wood",
        status(!terminated && state.graduated && state.wood_stock > 0 && gold >= 10_000),
    );
    sink.insert(
        "buy_rare",
        status(!terminated && state.graduated && gold >= 5000),
    );
    // `Vso` :31721-:31760 answers `GetSpellAbilityId()==$41305045` (`A0P5`), and the only units
    // that carry `A0P5` are `H09A` and `H0AY` (`diag_fortune_ability.rs`). A cast therefore needs a
    // live caster in the army, not merely an autonomous profile.
    let fortune_caster = state
        .army
        .units
        .iter()
        .any(|unit| unit.has_ability("A0P5"));
    sink.insert(
        "fortune",
        status(!terminated && state.config.profile == "autonomous" && fortune_caster),
    );
    sink.insert(
        "buy_h0az",
        status(!terminated && !state.graduated && state.high > 0 && gold >= 500),
    );
    sink.insert(
        "buy_h0aw",
        status(
            !terminated
                && state.h0aw_tickets > 0
                && gold >= 3500
                && wood >= 5
                && (state.config.profile != "autonomous" || state.config.mode == "isekai"),
        ),
    );
    sink.insert(
        "search",
        status(
            !terminated
                && state.search_unlocked
                && (state.round >= state.search_ready_round || state.search_bonus > 0),
        ),
    );
    sink.insert("dig", status(!terminated && state.dig_stack > 0));
    sink.insert(
        "buy_h06f",
        status(!terminated && !state.graduated && state.cheap > 0 && gold >= 10),
    );
    sink.insert(
        "buy_h0al",
        status(!terminated && state.graduated && state.h0al_stock > 0 && gold >= 15_000),
    );
    sink.insert(
        "buy_h0ax",
        status(!terminated && !state.graduated && state.h0ax_stock > 0 && gold >= 100),
    );
    // `war3map.w3u` `h07A`'s seven `useu` rows. The shop charges nothing (`ugol=0`) and keeps one
    // of each in stock (`usma=1`) on a 3,600 s replenish (`usrg=3600`), so the only gates are the
    // ticket's `ureq` research, the two `SetPlayerUnitAvailableBJ` retirements (`:62248`, `:62314`)
    // and whether the last purchase has restocked (`EpisodeState::mission_available`).
    if sink.done() {
        return;
    }
    for mission in crate::mission::MISSIONS {
        sink.insert(
            format!("mission:{}", mission.ticket),
            status(!terminated && state.mission_available(mission.ticket)),
        );
    }
    sink.insert("portal_story_entry", "unavailable");
    sink.insert("portal_story_return", "unavailable");
    // The story body is damaged by the army's own swings inside the round's timer loops
    // (`episode/combat.rs` sizes each swing from `a.ready`/`attack_interval`), and the map gives the
    // player no input for it: the oracle env keeps the token UNKNOWN and never executes it
    // (`ordr/action_interface.py` "story_attack = 'UNKNOWN' ... attack on arrival remains user
    // observation t4u", `ordr/env.py:10` "Portal/story travel actions stay UNKNOWN and are never
    // executed"). The Rust port had executed it as `sum(unit_dps) * dt` per dispatch, which is free
    // damage the map's own cooldown clock never grants: measured on run #44219973651, a greedy
    // policy spent 79,562 of 99,855 decisions (79.7%) on this one token and 15 of its 20 eval
    // episodes burned all 6,000 steps at round 15 repeating it. The family therefore stays closed
    // under every profile, exactly as the oracle closes it, and the story track pays only through
    // `advance`.
    sink.insert("story_attack", "unavailable");
    sink.insert("attack_in_range_lane", "folded_into_advance");
    sink.insert("available_fuses", status(!terminated));
    sink.insert("available_research", status(!terminated));
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" {
        for ability in available_fuses(state) {
            sink.insert(format!("fuse:{ability}"), "allowed");
        }
        for uid in available_research(state) {
            sink.insert(format!("research:{uid}"), "allowed");
        }
    }

    if sink.done() {
        return;
    }
    for code in QUEST_SPECS.iter().map(|row| row.0) {
        let active = state.quests.values().filter(|s| *s == "active").count();
        // `env.py:848-849`: an accept-any `quest:<code>` is not a map action, so the autonomous
        // mask fail-closes every row (the oracle overwrites the value in place, keeping the key).
        let open = state.config.profile != "autonomous";
        sink.insert(
            format!("quest:{code}"),
            status(open && !terminated && !state.quests.contains_key(code) && active < 3),
        );
    }
    // `env.py:851-853` / `B1t` :6636-:6660: one reroll per player, `Dk<10`, slot not completed.
    if state.config.profile == "autonomous" {
        if let Some(dealt) = dealt {
            for slot in 0..crate::quest::SLOTS {
                sink.insert(
                    format!("quest_swap:{slot}"),
                    status(!terminated && dealt.can_swap(slot, state.round, 0)),
                );
            }
        }
    }

    if sink.done() {
        return;
    }
    let hidden_on = state.config.hidden_track == "cited-air";
    let any_air = state
        .army
        .units
        .iter()
        .any(|unit| is_air_unit(state, &unit.raw));
    for (name, _, _, _, deadline) in crate::episode::HIDDEN_TARGETS {
        let ready = *name != "admiral" || state.hidden_done.contains("door");
        let allowed = hidden_on
            && !terminated
            && any_air
            && ready
            && !state.hidden_done.contains(*name)
            && state.hidden_hp.get(*name).copied().unwrap_or(0.0) > 0.0
            && deadline.is_none_or(|round| state.round < round);
        sink.insert(format!("hidden:{name}"), status(allowed));
    }

    // `ordr/episode.py:604-608` measured this exact trade and turned it off: selling a ship pays
    // one wisp and a lumber roll, but the sold ship is often the line-holding unit, so easy went
    // from 12/12 clears at mean 41.0 rounds to 5/12 at 37.92 with selling on. `sell_units` mirrors
    // the oracle's `SELL_SHIPS = False`, so the default autonomous mask offers no sale. Compat is
    // not part of that policy dial: the oracle's golden replay does sell, so the rows stay in the
    // compat mask exactly as before the gate existed.
    if sink.done() {
        return;
    }
    if !terminated && (state.config.profile != "autonomous" || state.config.sell_units) {
        for unit in &state.army.units {
            if let Some(tag) = sell_tag(state, &unit.raw) {
                sink.insert(format!("sell:{tag}:{}", unit.uid), "allowed");
            }
        }
    }

    if sink.done() {
        return;
    }
    let navi_open =
        !terminated && state.navigation.is_none() && state.wildcards == 0 && state.round >= 20;
    for key in [
        "navi:UPo:1",
        "navi:UPo:2",
        "navi:UPo:3",
        "navi:PPo:1",
        "navi:PPo:2",
        "navi:PPo:3",
        "navi:CPo:1",
        "navi:CPo:2",
        "navi:CPo:3",
    ] {
        sink.insert(key, status(navi_open));
    }
    for (index, cap) in [(1, 1), (2, 2), (3, 2)] {
        sink.insert(
            format!("navi:gPo:{index}"),
            status(navi_open && state.top_tier < cap),
        );
    }
    sink.insert("navi:random", status(navi_open));

    if sink.done() {
        return;
    }
    for (ability, cost) in EXCHANGE {
        let allowed = !terminated
            && state.kompu.is_some_and(|kompu| kompu >= cost)
            && !state.exchange_used.contains(ability)
            && (ability != "A0MA" || state.config.mode == "isekai");
        sink.insert(format!("exchange:{ability}"), status(allowed));
    }

    if !terminated {
        for unit in &state.army.units {
            if !is_common(&unit.raw) {
                continue;
            }
            let can_store = unit.has_ability("A07Y") && !unit.has_ability("A0TJ");
            let can_take = unit.has_ability("A0TJ");
            sink.insert(format!("warehouse:store:{}", unit.uid), status(can_store));
            sink.insert(format!("warehouse:take:{}", unit.uid), status(can_take));
        }
        sink.insert("warehouse:ao_toggle", "allowed");
    } else {
        sink.insert("warehouse:ao_toggle", "unavailable");
    }

    if sink.done() {
        return;
    }
    if !terminated {
        // The rawcode list is the same for every skin row, so it is built once, not once per row.
        let raws = berry_raws(state);
        for (sid, cost) in crate::berry::SKIN_COSTS {
            for raw in &raws {
                let owned = state.berry_unlocks.contains(&(raw.clone(), sid));
                sink.insert(
                    format!("berry_shop:skin:{raw}:{sid}"),
                    status(state.berries >= cost && !owned),
                );
            }
        }
        for (tid, _) in crate::berry::BERRY_TITLE_COSTS {
            // `cet` :8280-:8293 gates only five ids, and `oIo` :8263-:8278 matches `AO[p]` (the
            // runtime `GetPlayerName`, :9145) against a hardcoded literal name table (:85582+).
            // No simulator run has an account name, so no tier exists; the five gated ids are all
            // `dE` kind 2 (:84789, :84813-:84819) and are not offered here anyway, so the berry
            // titles 39/40/42 (`cet` returns true) are the only purchasable rows.
            let allowed = crate::berry::claim_title(tid, 0, state.berries, 0)
                .is_some_and(|claim| claim.allowed);
            sink.insert(format!("berry_shop:title:{tid}"), status(allowed));
        }
    }

    // `DMt` `:9235-:9248` via `Kdt(12,$4130425a,vxt)` `:83279`: A0BZ is the 도움소 nuke whose effect
    // the actor model carries (`UnitDamagePointLoc` over the four-segment lane loop, radius 450). The
    // point is `GetSpellTargetLoc()` at `:9237`, i.e. the PLAYER chooses it, so every candidate aim
    // point is its own key and the policy picks. A07U has the same shape: `Uxt` = `RNF` (`:80595`)
    // reads `GetSpellTargetX/Y` at `:26300-:26301` and creates the stomper there.
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" {
        let cost = 500.0;
        let level = state.kc.levels.get("A0BZ").copied().unwrap_or(1);
        let affordable = !terminated && state.kc.mana >= cost && level <= 2;
        for step in 0..8 {
            let place = crate::episode::pos_at(f64::from(step) * 900.0);
            sink.insert(
                format!("kc_cast:A0BZ:{:.1}:{:.1}", place.0, place.1),
                status(affordable),
            );
        }
        // `Qro` `:25502-:25511`: the mana potion costs 0 (`HELPSHOP_MANA`), so it is always legal
        // while the ability is held. It is the only way to fund the 500-cost nuke from empty.
        if state.kc.levels.contains_key("A0UY") && !state.kc.removed.contains("A0UY") {
            sink.insert("kc_cast:A0UY", status(!terminated));
        }
        // `gvF` `:53405-:53418` (A07W, 100), `OSt` `:22888-:22901` (A081, 90) and `JHt`
        // `:16879-:16886` (A07T, 320) are point casts, so they take the same aim points as A0BZ.
        // `held` already filters `removed`, which is how the CPo:1 branch `:5523` switches A07T off.
        for (ability, cost) in [("A07W", 100.0), ("A081", 90.0), ("A07T", 320.0)] {
            let held = state.kc.levels.contains_key(ability) && !state.kc.removed.contains(ability);
            if !held {
                continue;
            }
            let level = state.kc.levels.get(ability).copied().unwrap_or(1);
            let ok = !terminated
                && state.kc.mana >= cost
                && (ability != "A07W" || level >= 2)
                && (ability != "A07T" || level <= 2);
            for step in 0..8 {
                let place = crate::episode::pos_at(f64::from(step) * 900.0);
                sink.insert(
                    format!("kc_cast:{ability}:{:.1}:{:.1}", place.0, place.1),
                    status(ok),
                );
            }
        }
        // `Kdt(12,$41303755,Uxt)` `:83289`: A07U reads the spell target point (`RNF` :26300-:26301)
        // and its summon's `stomp` only ever stuns, never damages (`Wrs1@1 = 0.0`). Cost 200 by
        // `HELPSHOP_MANA`; the ability has to be held under `KcState`.
        if state.kc.levels.contains_key("A07U") && !state.kc.removed.contains("A07U") {
            let ok = !terminated && state.kc.mana >= 200.0;
            for step in 0..8 {
                let place = crate::episode::pos_at(f64::from(step) * 900.0);
                sink.insert(
                    format!("kc_cast:A07U:{:.1}:{:.1}", place.0, place.1),
                    status(ok),
                );
            }
        }
        // `dwt` `:49752-:49765`: one trait point (FOOD_USED) buys one 선택위습 (`:49764`); 80 mana.
        if state.kc.levels.contains_key("A082") && !state.kc.removed.contains("A082") {
            sink.insert(
                "kc_cast:A082",
                status(!terminated && state.kc.mana >= 80.0 && state.population > 0),
            );
        }
    }

    if sink.done() {
        return;
    }
    // `Uyo` `:30898-:30931`: one stack buys one pool entry, so the key exists only while both last.
    // The `AG20` sentinel is the zero-stack branch (`:30904`), not a legal key: this token is the
    // simulator's name for the rule, since the oracle has no action for it yet. The key is inserted
    // only in the autonomous profile, so the compat mask the golden layers pin is byte-identical.
    if state.config.profile == "autonomous" {
        sink.insert(
            "unique_dig",
            status(
                !terminated
                    && crate::nav::unique_dig_legal(
                        state.unique_dig_stack,
                        state.item_pool_unique.len(),
                    ),
            ),
        );
        // `o9F` `:62547`: the A0KQ interaction is legal exactly while a live h075 body exists.
        sink.insert(
            "open_chest",
            status(!terminated && state.chest_target_available()),
        );
        // `uyo` :23214-:23246 through the `A149` spellbook (`Obo` :23252-:23271 names the ten
        // casts). Legal exactly while a live h0BR body is held: the wrapper kills the box it opens
        // (:23273), so one held box pays at most one cast. Every cast is listed, not only the ones
        // whose item the pool still holds, because the map's own refusal (:23228, `-1`) is a
        // reachable outcome the policy must be able to take.
        if state.army.units.iter().any(|unit| unit.raw == crate::entity::H0BR_RAW) {
            for (cast, _) in crate::berry::BUNDLE_BOX_SPELLS {
                sink.insert(format!("open_bundle:{cast}"), status(!terminated));
            }
        }
        // `xao` `:77108-:77160` via `ScF(ei,gNt)` `:83451` with `gNt=function xao` `:80658`:
        // the ritual starts on entering region `ei` (`:81332` `Rect(-8896.,6304.,-8640.,6592.)`)
        // and only when `jj` is already set (`:77111` `if nj or(not jj) then`).
        sink.insert(
            "parse_glyph",
            status(
                !terminated
                    && state.ponegryph_unlocked
                    && state.army_xy.0 >= -8896.0
                    && state.army_xy.0 <= -8640.0
                    && state.army_xy.1 >= 6304.0
                    && state.army_xy.1 <= 6592.0,
            ),
        );
    }

    // `oit` :63174 registration `Kdt(12,$41304a32,oit)` :83278: the A0J2 cast is a policy action,
    // so each legal own unit becomes its own key rather than an automatic decomposition.
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" && !terminated {
        for unit in &state.army.units {
            if crate::nav::alchemy_target_legal_any(&unit.raw, unit.abilities.iter().map(String::as_str))
            {
                sink.insert(format!("alchemy:{}", unit.uid), "allowed");
            }
        }
    }

    // `ordr/orders.py::PLAYER_ISSUABLE_ORDERS`: the engine IDs are `attack` 851983 (target
    // order), `patrol` 851990 and `smart` 851971 (point/target). The map itself only issues attack
    // (`:22145`) and stop (`:5204`) - `grep -c 'OrderId("patrol")'` over the script is 0 - and the
    // oracle's own catalog lists `attack/patrol/smart` as NOT exposed as actions
    // (`ordr/action_audit.py:224`). They are movement-only here and twelve armed slots would dilute
    // `advance`, the single action that progresses a round, from 1/15 to 1/29, so they stay behind
    // `order_actions` exactly the way `sell_units` mirrors the oracle's `SELL_SHIPS = False`.
    // The engine IDs remain modelled and reachable; `episode::issue_army_order` is unchanged.
    if sink.done() {
        return;
    }
    if state.config.profile == "autonomous" && state.config.order_actions {
        let mobile = !terminated && state.army_speed().is_some();
        for family in ["attack", "patrol", "smart"] {
            for (x, y) in ARMY_ORDER_POINTS {
                sink.insert(format!("{family}:{x:.1}:{y:.1}"), status(mobile));
            }
        }
    }

    if sink.done() {
        return;
    }
    if !terminated && state.rare_reroll_charges > 0 && (state.pv == 2 || wood >= 2) {
        for unit in &state.army.units {
            if unit.has_ability("A0YE") {
                sink.insert(format!("reroll:{}", unit.uid), "allowed");
            }
        }
    }
    // `RCF` :25858-:25895 (registration `Kdt(12,$4130595a,TWt)` :83557): the 이세계 리롤 is offered
    // for every `A0YZ` carrier while the token it spends exists. `pv==2` (리스크헷지) waives the
    // token (:25869-:25871), so the 이세계 pool is the only other condition.
    if !terminated
        && (state.pv == 2 || state.army.units.iter().any(|unit| unit.raw == "h06G"))
    {
        for unit in &state.army.units {
            if unit.has_ability("A0YZ") {
                sink.insert(format!("isekai_reroll:{}", unit.uid), "allowed");
            }
        }
    }
    if !terminated && state.wildcard_charges > 0 {
        for unit in &state.army.units {
            if is_special(state, &unit.raw) {
                sink.insert(format!("wildcard:{}", unit.uid), "allowed");
            }
        }
        for raw in WILDCARD_BOARD {
            sink.insert(format!("wildcard_board:{raw}"), "allowed");
        }
    }
    if sink.done() {
        return;
    }
    sink.insert(
        "trait_engineering",
        status(
            !terminated
                && state.navigation.as_deref() == Some("특성공학")
                && state.held_wisps >= 2
                && wood >= 1,
        ),
    );
    // `EZt` :10343-:10355: four trait points and an unspent `A0VO`. The map spends the ability
    // player-wide (`:10354`), so the latch - not a per-unit removal - is the second gate.
    sink.insert(
        "ascend",
        status(
            !terminated
                && state.config.profile == "autonomous"
                && state.traits >= i64::from(crate::traits::TRAIT_COST_POINTS)
                && !state.player_disabled_abilities.contains(ASCEND_ABILITY)
                && state
                    .army
                    .units
                    .iter()
                    .any(|unit| unit.has_ability(ASCEND_ABILITY)),
        ),
    );
    sink.insert(
        "open_wisp",
        status(!terminated && state.config.wisp_track == "held" && state.held_wisps > 0),
    );
    if state.config.profile == "autonomous" {
        sink.insert("open_e017", status(!terminated && state.held_e017 > 0));
        sink.insert("open_e019", status(!terminated && state.held_e019 > 0));
        sink.insert("open_e016", status(!terminated && state.held_e016 > 0));
        sink.insert("open_e015", status(!terminated && state.held_e015 > 0));
        for rect in ["mc", "Gc", "rc"] {
            sink.insert(
                format!("open_e01A:{rect}"),
                status(!terminated && state.held_e01a > 0),
            );
        }
    }
    sink.insert(
        "open_evolution",
        status(!terminated && state.evolution_wisps > 0),
    );
    if sink.done() {
        return;
    }
    if !terminated {
        if let Some(track) = trait_track(state) {
            for unit in &state.army.units {
                for spell in traits::spells_for_track(track) {
                    if traits::can_use(unit, spell, state.traits as u32, track) {
                        sink.insert(format!("trait:{spell}@{}", unit.uid), "allowed");
                    }
                }
            }
        }
        // Step43 lane E: the autonomous profile exposes the map's full 60-row `Kdt(12)` table
        // (`traits.handlers()`, which `traits.py` never wires into env) and the two Nv setters
        // (`env.py`'s autonomous-only block: A186 `WxF` :32666 / A0DE `nmo` :62047). The compat
        // mask keeps exactly the oracle's three keys, so the golden layers stay bit-identical.
        if state.config.profile == "autonomous" {
            let points = state.traits;
            for unit in &state.army.units {
                for spell in state.map.traits.spells() {
                    // A186 is both a `Kdt(12)` row and an Nv setter; the Nv block below owns it
                    // because the map disables it for the whole player (`WxF` :32677), which a
                    // per-unit `removed` check cannot see.
                    if crate::item_flags::nv_trait(spell).is_some() {
                        continue;
                    }
                    if state.map.traits.can_use(unit, spell, points as u32) {
                        sink.insert(format!("trait:{spell}@{}", unit.uid), "allowed");
                    }
                }
                for nv in crate::item_flags::NV_TRAITS.iter() {
                    if crate::item_flags::nv_trait_usable(
                        nv.spell,
                        unit.uid,
                        &unit.raw,
                        points,
                        &state.player_disabled_abilities,
                        &unit.removed,
                    ) {
                        sink.insert(format!("trait:{}@{}", nv.spell, unit.uid), "allowed");
                    }
                }
            }
        }
    }
}

pub(crate) fn berry_raws(state: &EpisodeState) -> Vec<String> {
    let raws: BTreeSet<String> = state
        .army
        .units
        .iter()
        .map(|unit| unit.raw.clone())
        .collect();
    if raws.is_empty() {
        vec!["h003".to_owned()]
    } else {
        raws.into_iter().collect()
    }
}

pub(crate) fn trait_track(state: &EpisodeState) -> Option<TraitTrack> {
    crate::episode::parse_trait_track(&state.config.trait_effect_track)
}

pub(crate) fn sell_tag(state: &EpisodeState, raw: &str) -> Option<&'static str> {
    for ability in state.map.unit_abilities(raw) {
        let tag = match ability.as_str() {
            "A0B8" => "uncommon",
            "A0BA" => "special",
            "A0B9" => "rare",
            "A080" => "loot",
            _ => continue,
        };
        return Some(tag);
    }
    None
}

/// `env._executable`.
pub fn executable(state: &mut EpisodeState, token: &str) -> bool {
    executable_with(state, token, None)
}

/// [`executable`] plus the autonomous profile's dealt quest state.
pub fn executable_with(state: &mut EpisodeState, token: &str, dealt: Option<&QuestState>) -> bool {
    if token == "wait" {
        return false;
    }
    if state.terminated() {
        return false;
    }
    if let Some(ability) = token.strip_prefix("fuse:") {
        if !available_fuses(state).iter().any(|id| id == ability) {
            return false;
        }
        // The mask cannot know a cast target, so the PICK condition is enforced here instead.
        return recipe_of(state, ability).is_some_and(|recipe| {
            crate::fusion::cast_checks_ok(recipe, pick_target_available(state))
        });
    }
    if let Some(uid) = token.strip_prefix("research:") {
        return available_research(state).iter().any(|id| id == uid);
    }
    // `env._executable` calls `self.mask()` for every other token, and `_mask_impl` assigns ids.
    state.ensure_ids();
    match token {
        "noop" | "advance" => true,
        "buy_supply" => state.stock_supply > 0 && state.gold >= 100,
        "buy_h0ax" => !state.graduated && state.h0ax_stock > 0 && state.gold >= 100,
        "gamble" | "gamble_h06B" => state.gold >= 200 && state.lumber >= 1,
        "fuse" => state.config.control_mode == "legacy" && can_fuse(state),
        other => mask_allows_with(state, dealt, other),
    }
}

/// `fusion_counters.king_blocked` (`vxo` :74416): a KING recipe is blocked when vv==1, or vv>0
/// once Ev (top_tier) reaches 1.  Only the two mask paths apply it; greedy `fuse` does not.
///
/// The answer depends only on the recipe's own `KING` row, so a caller holding the recipe passes it
/// straight in. Both mask callers do, and the previous shape searched the 232-entry recipe list for
/// the id first - once per recipe, per build, i.e. a quadratic scan - to discover a fact it already
/// had in hand.
pub(crate) fn king_blocked_recipe(state: &EpisodeState, recipe: &crate::fusion::Recipe) -> bool {
    let is_king = recipe.req.iter().any(|row| row.kind == "KING");
    is_king && (state.vv == 1 || (state.vv > 0 && state.top_tier >= 1))
}

/// `env._gated_ok`'s player state, read once per gate evaluation (see `fusion::GateState`).
pub(crate) fn gate_state(state: &EpisodeState) -> crate::fusion::GateState<'_> {
    crate::fusion::GateState {
        gold: i64::from(state.gold),
        lumber: i64::from(state.lumber),
        charges: state.chct,
        traits: state.traits,
        round: i64::from(state.round),
        lumber_inflation: state.ifct_lv,
        autonomous: state.config.profile == "autonomous",
        item_flags: (!state.item_flags.is_empty()).then_some(&state.item_flags),
        nv: state.nv,
        // `vxo` :74416: the KING block is on when `vv==1`, or `vv>0` with a top-tier unit.
        king_blocked: state.vv == 1 || (state.vv > 0 && state.top_tier >= 1),
    }
}

/// The same gate snapshot [`gate_state`] builds, exposed so a test or diagnostic can ask the
/// recipe gate a question without duplicating the KING/ITEM/Nv derivation.
pub fn gate_state_for_test(state: &EpisodeState) -> crate::fusion::GateState<'_> {
    gate_state(state)
}

/// One ability in the compat recipe list or the gated list.
pub(crate) fn recipe_of<'a>(state: &'a EpisodeState, ability: &str) -> Option<&'a crate::fusion::Recipe> {
    state
        .map
        .recipes
        .iter()
        .chain(state.map.gated_recipes.iter())
        .find(|(id, _)| id == ability)
        .map(|(_, recipe)| recipe)
}

/// `Zxo` :34938-:34948 only requires the spell target to carry A800; it does not say the player
/// picks the target. The honest floor is therefore "some owned A800 carrier is a legal target":
/// the cast is allowed while one exists and refused when none does. No priority order is invented.
pub(crate) fn pick_target_available(state: &EpisodeState) -> bool {
    state
        .army
        .units
        .iter()
        .any(|unit| unit.has_ability(crate::fusion::PICK_TARGET_ABILITY))
}

/// `env._available_fuses` (compat: `reserved` is empty and gated recipes are policy-only).
/// CHCT gate :57273, CHCT check/spend Cxo :8803 / oNo :62878.
pub fn available_fuses(state: &EpisodeState) -> Vec<String> {
    let mut have: BTreeMap<String, i64> = BTreeMap::new();
    for unit in &state.army.units {
        *have.entry(unit.raw.clone()).or_insert(0) += 1;
    }
    let mut found = Vec::new();
    for (ability, recipe) in &state.map.recipes {
        // The cheap gates first, and the unit map is never built: `requirements_met` reads the same
        // rows `needs` does, without a `BTreeMap` per recipe (232 recipes, three mask builds a step).
        let (units_ok, gold, wood) = crate::fusion::requirements_met(recipe, 0, &have);
        if !units_ok
            || gold > i64::from(state.gold)
            || wood_cost(state, ability, wood) > i64::from(state.lumber)
            || state.chct < state.map.recipe_charges.get(ability).copied().unwrap_or(0)
            || king_blocked_recipe(state, recipe)
        {
            continue;
        }
        found.push(ability.clone());
    }
    // `env._available_fuses` appends the gated path only for the policy profile; the compat
    // profile runs `control_mode == "legacy"`, so its list is unchanged.
    if state.config.control_mode == "policy" {
        found.extend(crate::fusion::available_gated(
            &state.map.gated_recipes,
            &gate_state(state),
            &have,
        ));
    }
    found.sort();
    found
}

/// `env._available_research`.
pub fn available_research(state: &EpisodeState) -> Vec<String> {
    let have_r00h = state
        .rc
        .as_ref()
        .map_or(state.have_r00h, |rc| rc.have_r00h());
    let mut found = Vec::new();
    for id in &state.map.researchable {
        let level = state.levels.get(id);
        if !state
            .map
            .upgrades
            .can_research(id, level, have_r00h)
            .unwrap_or(false)
        {
            continue;
        }
        let Ok((gold, wood)) = state.map.upgrades.next_cost(id, level) else {
            continue;
        };
        if i64::from(state.gold) < gold || i64::from(state.lumber) < wood {
            continue;
        }
        found.push(id.clone());
    }
    found
}
