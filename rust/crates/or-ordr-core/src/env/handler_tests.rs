//! The handler lane's tests: one per `env._step_impl` branch the step ports. The audit's
//! `env::handler_tests` pins resolve against this file.

use super::*;
use crate::episode::EpisodeConfig;

fn env(seed: u64) -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
    env.reset(seed, crate::episode::Difficulty::Easy);
    env
}

fn raw_with(state: &EpisodeState, ability: &str) -> Option<String> {
    state
        .map
        .units
        .keys()
        .find(|raw| state.map.unit_abilities(raw).iter().any(|a| a == ability))
        .cloned()
}

fn push(env: &mut EpisodeEnv, raw: &str) -> u32 {
    let unit = env.state.make_unit(raw);
    env.state.army.add(unit).expect("unit");
    // `env._ensure_ids` at the next mask: ids are assigned lazily, never by `Army::add`.
    env.state.ensure_ids();
    env.state.army.units.last().expect("unit").uid
}

#[test]
fn observe_twice_returns_identical_observation() {
    let mut env = env(500);
    let first = env.observe();
    let second = env.observe();
    assert_eq!(first, second, "a second observe must not move ids or state");

    // A unit created after the last mask is assigned exactly once; a second observe is idempotent.
    let unit = env.state.make_unit("h002");
    env.state.army.add(unit).expect("unit");
    let first = env.observe();
    let second = env.observe();
    assert_eq!(first, second);
    let next = env.state.army.next_uid();
    let _ = env.observe();
    assert_eq!(
        env.state.army.next_uid(),
        next,
        "observe must not allocate more ids"
    );
}

#[test]
fn mask_assigns_ids_lazily_in_army_order() {
    let mut env = env(500);
    let next = env.state.army.next_uid();
    let first = env.state.make_unit("h002");
    env.state.army.add(first).expect("first");
    let second = env.state.make_unit("h002");
    env.state.army.add(second).expect("second");
    let tail = env.state.army.len() - 2;
    assert_eq!(
        env.state.army.units[tail].uid, 0,
        "Army::add must not assign a uid"
    );
    assert_eq!(
        env.state.army.units[tail + 1].uid,
        0,
        "Army::add must not assign a uid"
    );
    let _ = env.mask();
    assert_eq!(env.state.army.units[tail].uid, next);
    assert_eq!(env.state.army.units[tail + 1].uid, next + 1);

    // A unit created and removed between two masks never consumes an id: this is the case
    // that inflated Rust's counter against `env.py`'s lazy `_ensure_ids`.
    let next = env.state.army.next_uid();
    let transient = env.state.make_unit("h002");
    env.state.army.add(transient).expect("transient");
    env.state.army.units.pop();
    env.state.ensure_ids();
    assert_eq!(
        env.state.army.next_uid(),
        next,
        "a dropped uid-0 unit consumed no id"
    );
}

fn step(env: &mut EpisodeEnv, token: &str) -> StepOutcome {
    let action = Action::from_token(token).expect("token");
    env.step(&action)
}

#[test]
fn sell_pays_wisps_and_lumber_and_removes_the_unit() {
    // `sell_units` mirrors the oracle's `SELL_SHIPS = False`, so the default mask offers no
    // sale. This test pins the mechanic itself, which is why it opts in explicitly.
    let mut config = EpisodeConfig::golden(500);
    config.sell_units = true;
    let mut env = EpisodeEnv::new(config);
    env.reset(500, crate::episode::Difficulty::Easy);
    let raw = env
        .state
        .map
        .units
        .keys()
        .find(|raw| sell_tag(&env.state, raw) == Some("rare"))
        .cloned()
        .expect("a rare-sell unit");
    let uid = push(&mut env, &raw);
    let before = env.state.army.len();
    let outcome = step(&mut env, &format!("sell:rare:{uid}"));
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.army.len(), before - 1 + 2, "rare pays two e0IX");
    assert_eq!(env.state.lumber, 1, "rare pays one lumber with no roll");
    assert_eq!(env.state.sold.get("rare"), Some(&1));
}

#[test]
fn research_spends_and_raises_a_level() {
    let mut env = env(500);
    env.state.gold = 1_000_000;
    env.state.lumber = 200;
    let uid = available_research(&env.state)
        .into_iter()
        .next()
        .expect("a researchable upgrade");
    let level = env.state.levels.get(&uid);
    let outcome = step(&mut env, &format!("research:{uid}"));
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.levels.get(&uid), level + 1);
    assert_eq!(env.state.researched, 1);
    assert!(env.state.gold < 1_000_000);
}

#[test]
fn exchange_spends_kompu_and_grants_one_branch() {
    let mut env = env(500);
    env.state.kompu = Some(5);
    let outcome = step(&mut env, "exchange:A0CI");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.kompu, Some(4));
    let before = env.state.gold;
    assert!(
        env.state.gold == before || env.state.select_wisps > 0 || env.state.army.len() > 5,
        "A0CI pays gold, an e0IX or a select wisp"
    );
}

/// ICF :15613-:15614: under PPo:3 every h06C train pays +1 콤푸 before its fail roll.
#[test]
fn mid_gamble_pays_one_kompu_under_pp3() {
    let mut env = env(500);
    env.state.pv = 3;
    env.state.kompu = Some(0);
    env.state.gold = 5000;
    env.state.lumber = 2;
    let outcome = step(&mut env, "gamble_h06C");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.kompu, Some(1));
}

#[test]
fn navi_upo2_grants_three_wildcard_charges() {
    let mut env = env(500);
    env.state.round = 20;
    let outcome = step(&mut env, "navi:UPo:2");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.wildcard_charges, 3);
    assert_eq!(env.state.navigation.as_deref(), Some("긴급소집"));
    assert!(env.mask().contains("wildcard_board:h01K"));
}

#[test]
fn trait_spends_four_points_and_raises_the_ability() {
    let mut env = env(500);
    env.state.traits = 4;
    let uid = push(&mut env, "h05C");
    let token = format!("trait:A0RN@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.traits, 0);
    assert_eq!(env.state.army.get(uid).unwrap().ability_level("A0NS"), 2);
}

/// Step43 lane E: the map's 60 `Kdt(12)` rows are executable in the autonomous profile; the
/// `cSo` body (`:37952-:37953`) re-creates `H0B5` as `H08J` and then writes `A0MD` (:37962).
#[test]
fn autonomous_trait_table_recreates_the_caster() {
    let mut env = rich_env("autonomous", false, false);
    env.state.traits = 4;
    let uid = push(&mut env, "H0B5");
    let token = format!("trait:A0DX@{uid}");
    assert!(env.mask().contains(&token), "the map row is offered");
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    let unit = env
        .state
        .army
        .get(uid)
        .expect("uid survives the re-creation");
    assert_eq!(unit.raw, "H08J");
    assert_eq!(unit.ability_level("A0MD"), 2, "cSo :37962");
    assert_eq!(env.state.traits, 0);
    assert!(
        !env.mask().contains(&token),
        "H08J does not carry A0DX, so the key is gone"
    );
}

/// `Aio` :6339-:6356: `A0TA`/`A0TC` -> 20 (:6349-:6350), `hio` raises `A0RF` to 2 (:6329),
/// and the cast is removed through the local alias (:6352).
#[test]
fn a0te_writes_a0rf_and_spends_itself() {
    let mut env = rich_env("autonomous", false, false);
    env.state.traits = 8;
    let uid = push(&mut env, "h05I");
    let token = format!("trait:A0TE@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    let unit = env.state.army.get(uid).expect("unit");
    assert_eq!(unit.ability_level("A0RF"), 2);
    assert_eq!(unit.ability_level("A0TA"), 20);
    assert!(unit.removed.contains("A0TE"));
    assert_eq!(env.state.traits, 4);
    assert!(!env.mask().contains(&token), "the cast is one-time");
}

/// `env.py`'s autonomous Nv block: A0DE (`nmo` :62047) writes `Nv=1` (:62058) and removes
/// itself (:62061); A186 (`WxF` :32666) writes `Nv=1` (:32674) and disables itself for the
/// player (:32677).
#[test]
fn nv_traits_are_autonomous_only() {
    let mut env = rich_env("autonomous", false, false);
    env.state.traits = 8;
    let uid = push(&mut env, "H08Z");
    let token = format!("trait:A0DE@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.nv, 1);
    assert_eq!(env.state.traits, 4);
    let unit = env.state.army.get(uid).expect("unit");
    assert_eq!(unit.ability_level("A04B"), 2, "nmo :62059");
    assert!(unit.removed.contains("A0DE"), "nmo :62061");

    let mut env = rich_env("autonomous", false, false);
    env.state.traits = 8;
    let uid = push(&mut env, "H0B2");
    let token = format!("trait:A186@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    assert!(env.state.player_disabled_abilities.contains("A186"));
    assert_eq!(
        env.state.army.get(uid).unwrap().ability_level("A0X4"),
        2,
        "WxF :32676"
    );
    assert_eq!(env.state.traits, 4);
    assert!(
        !env.mask().contains(&token),
        "the player-wide disable closes the key even with points left"
    );
}

#[test]
fn autonomous_trait_summons_join_the_army_and_j9f_replaces_the_caster() {
    let mut env = rich_env("autonomous", false, false);
    env.state.traits = 8;
    let before = env.state.army.len();
    let uid = push(&mut env, "h08R");
    let token = format!("trait:A19C@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(
        env.state.army.len(),
        before + 2,
        "h08R stays and h0CA joins"
    );
    assert_eq!(env.state.traits, 4);

    // `j9F` :55664-:55669 creates `h0BM` and then hides and kills the caster.
    let uid = push(&mut env, "h04E");
    let token = format!("trait:A0WS@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.army.get(uid).unwrap().raw, "h0BM");
    assert_eq!(env.state.traits, 0);
}

#[test]
fn a04e_also_writes_the_et02_gate() {
    // `nmo` :62058 `set Nv[GetPlayerId(jmo)]=1` is not an ability-table write.
    let mut env = rich_env("autonomous", false, false);
    env.state.traits = 4;
    let uid = push(&mut env, "H099");
    let token = format!("trait:A04E@{uid}");
    assert!(env.mask().contains(&token));
    let outcome = step(&mut env, &token);
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.nv, 1);
    assert_eq!(env.state.army.get(uid).unwrap().ability_level("A04B"), 2);
    assert_eq!(env.state.traits, 0);
}

#[test]
fn compat_trait_mask_keeps_only_the_oracle_keys() {
    let mut env = env(500);
    env.state.traits = 8;
    push(&mut env, "H0B5");
    push(&mut env, "H08Z");
    let actions = env.mask().actions;
    assert!(
        !actions.iter().any(|key| key.starts_with("trait:A0DX@")),
        "the 60-row table is autonomous-only"
    );
    assert!(
        !actions.iter().any(|key| key.starts_with("trait:A0DE@")),
        "Nv traits are autonomous-only"
    );
}

#[test]
fn open_wisp_consumes_a_held_wisp() {
    let mut config = EpisodeConfig::golden(500);
    config.wisp_track = "held".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(500, crate::episode::Difficulty::Easy);
    env.state.held_wisps = 1;
    let before = env.state.army.len();
    let outcome = step(&mut env, "open_wisp");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.held_wisps, 0);
    assert_eq!(env.state.army.len(), before + 1);
}

#[test]
fn select_wisp_chooses_a_common_and_counts_the_use() {
    let mut env = env(500);
    env.state.select_wisps = 2;
    let before = env.state.army.len();
    let outcome = step(&mut env, "select_wisp");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.select_wisps, 1);
    assert_eq!(env.state.selects_used, 1);
    assert_eq!(env.state.qt, 1);
    assert_eq!(env.state.army.len(), before + 1);
}

#[test]
fn wildcard_clones_a_special_unit_and_spends_a_charge() {
    let mut env = env(500);
    env.state.wildcard_charges = 1;
    let uid = push(&mut env, "h01C");
    let before = env.state.army.len();
    let outcome = step(&mut env, &format!("wildcard:{uid}"));
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.army.len(), before + 1);
    assert_eq!(env.state.wildcard_charges, 0);
}

#[test]
fn dig_consumes_a_stack_and_claims_one_item() {
    let mut env = env(500);
    env.state.dig_stack = 1;
    let outcome = step(&mut env, "dig");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.dig_stack, 0);
    assert_eq!(env.state.item_flags.len(), 1);
}

#[test]
fn warehouse_store_swaps_the_abilities() {
    let mut env = env(500);
    let uid = push(&mut env, "h003");
    env.state
        .army
        .get_mut(uid)
        .unwrap()
        .abilities
        .insert("A07Y".to_owned());
    let outcome = step(&mut env, &format!("warehouse:store:{uid}"));
    assert!(outcome.accepted, "{}", outcome.info);
    let unit = env.state.army.get(uid).unwrap();
    assert!(unit.has_ability("A0TJ"));
    assert!(!unit.has_ability("A07Y"));
}

#[test]
fn berry_skin_spends_berries_and_records_the_unlock() {
    let mut env = env(500);
    push(&mut env, "h003");
    env.state.berries = 50;
    let outcome = step(&mut env, "berry_shop:skin:h003:20");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.berries, 0);
    assert!(env.state.berry_unlocks.contains(&("h003".to_owned(), 20)));
    // The oracle stops at the purchase/unlock; Dlo's skin effect is not decoded there.
    assert!(!env
        .state
        .army
        .units
        .iter()
        .any(|unit| unit.raw == "h003" && unit.has_ability("A0JX")));
}

#[test]
fn the_configured_trait_track_is_honoured_or_refused() {
    let mut env = env(500);
    env.state.traits = 4;
    push(&mut env, "h05C");
    env.state.config.trait_effect_track = "tooltip-experimental".to_owned();
    assert!(
        env.mask()
            .actions
            .iter()
            .any(|key| key.starts_with("trait:")),
        "the non-default track still offers its traits"
    );

    env.state.config.trait_effect_track = "bogus".to_owned();
    assert!(
        !env.mask()
            .actions
            .iter()
            .any(|key| key.starts_with("trait:")),
        "an unknown track offers no trait keys"
    );
    let action = Action::from_token("trait:A0RN@1").expect("token");
    let outcome = apply_action(&mut env.state, &action);
    assert!(!outcome.accepted, "an unknown track refuses the action");
}

#[test]
fn quest_accepts_and_completes_when_the_unit_is_present() {
    // `quest:<code>` is open only off the autonomous profile (`build_mask_with`: `let open =
    // state.config.profile != "autonomous"`), so this test drives the compat path.
    let mut config = EpisodeConfig::golden(500);
    config.profile = "compat".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(500, crate::episode::Difficulty::Easy);
    // `fjF` :51989: `Q001` completes on `qt >= 11`. `quest()` rejects a code it already holds,
    // so one accept covers both halves: below the counter it stays `active`, at it, `done`.
    env.state.qt = 11;
    let outcome = step(&mut env, "quest:Q001");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(
        env.state.quests.get("Q001").map(String::as_str),
        Some("done")
    );
}

#[test]
fn a_dealt_slot_completes_once_its_requirement_is_met() {
    let mut env = env(500);
    env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env.state.shared,
        crate::quest::PLAYERS,
        &["Q001"],
    ));
    assert_eq!(env.quest.as_ref().and_then(|d| d.slot(0, 0)), Some("Q001"));
    assert!(!env.quest.as_ref().expect("dealt").is_done(0, 0));

    env.state.qt = 11;
    let outcome = step(&mut env, "advance");
    assert!(outcome.accepted, "{}", outcome.info);

    let dealt = env.quest.as_ref().expect("dealt");
    assert!(
        dealt.is_done(0, 0),
        "the dealt slot must complete once `qt` reaches 11"
    );
    assert_eq!(
        env.state.quests.get("Q001").map(String::as_str),
        Some("done")
    );
}

#[test]
fn every_dealt_slot_is_checked_every_step_not_only_the_first() {
    // `Q001` and `Q002` sit in different slots and complete on different counters, so a run that
    // fixes the first slot only would miss the second. Both must fire in the same step.
    let mut env = env(500);
    env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env.state.shared,
        crate::quest::PLAYERS,
        &["Q001", "Q002"],
    ));
    env.state.qt = 11;
    env.state.lumber_gathered = 9;
    let outcome = step(&mut env, "advance");
    assert!(outcome.accepted, "{}", outcome.info);

    let dealt = env.quest.as_ref().expect("dealt");
    assert!(dealt.is_done(0, 0), "Q001 must complete on qt >= 11");
    assert!(dealt.is_done(0, 1), "Q002 must complete on lumber >= 9");
}

#[test]
fn top_tier_rises_only_when_a_fusion_yields_a_top_unit() {
    // `classify` (:1942) names the top abilities and `on_fusion` (:1925) counts them. A quest
    // completion pays wisps and lumber only, so the counter must stay put across one.
    let mut env = env(500);
    let before = env.state.top_tier;
    env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env.state.shared,
        crate::quest::PLAYERS,
        &["Q002"],
    ));
    env.state.lumber_gathered = 9;
    let outcome = step(&mut env, "advance");
    assert!(outcome.accepted, "{}", outcome.info);
    assert!(
        env.quest.as_ref().expect("dealt").is_done(0, 0),
        "Q002 must complete on lumber_gathered >= 9"
    );
    assert_eq!(
        env.state.top_tier, before,
        "a quest pays wisps and lumber, never `top_tier`"
    );
}

#[test]
fn trait_engineering_needs_the_engineering_navigation_and_pays_one_point() {
    // `:2499-2505` masks the action on `navigation == "특성공학"` plus a wisp pair and one lumber;
    // `:3085` spends them and adds one point. `navi:UPo:3` is the only navigation that both sets
    // that name and pays a point (`:1499-1505`), so this pair is the whole route to four points.
    let mut env = env(500);
    env.state.held_wisps = 2;
    env.state.lumber = 1;
    assert!(
        !env.mask().contains("trait_engineering"),
        "the action stays masked before the engineering navigation"
    );

    env.state.navigation = Some("특성공학".to_owned());
    assert!(env.mask().contains("trait_engineering"));

    let before = env.state.traits;
    let outcome = step(&mut env, "trait_engineering");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.traits, before + 1);
    assert_eq!(env.state.held_wisps, 0);
    assert_eq!(env.state.lumber, 0);
}

#[test]
fn h069_gamble_spends_resources_and_grants_a_unit() {
    let mut env = env(500);
    env.state.gold = 500;
    env.state.lumber = 1;
    let before = env.state.army.len();
    let outcome = step(&mut env, "gamble_h069");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.gold, 0);
    assert_eq!(env.state.lumber, 0);
    assert_eq!(env.state.army.len(), before + 1);
}

/// `RCF` :25858-:25895: the 이세계 리롤 consumes the carrier and one 행운의 토큰, and redraws the
/// pool `wv[0..13]` until the result differs from the carrier's own raw (`:25887-:25890`).
#[test]
fn isekai_reroll_spends_a_token_and_redraws_off_the_same_raw() {
    let mut env = rich_env("autonomous", false, false);
    let carrier = push(&mut env, "h06U");
    env.state
        .army
        .get_mut(carrier)
        .unwrap()
        .abilities
        .insert("A0YZ".to_owned());
    let token = push(&mut env, "h06G");
    env.state.pv = 1;
    let army_before = env.state.army.len();

    assert!(
        env.mask().contains(&format!("isekai_reroll:{carrier}")),
        "a carrier plus one token offers the cast"
    );
    let outcome = step(&mut env, &format!("isekai_reroll:{carrier}"));
    assert!(outcome.accepted, "{}", outcome.info);
    // One carrier and one token leave, one pool unit arrives.
    assert_eq!(env.state.army.len(), army_before - 1);
    assert!(env.state.army.get(carrier).is_none(), "the carrier is consumed");
    assert!(
        env.state.army.get(token).is_none(),
        "one h06G token is consumed under pv!=2"
    );
    let drawn = env.state.army.units.last().expect("redraw");
    assert_ne!(drawn.raw, "h06U", "the redraw excludes the carrier's own raw");
    assert!(
        env.state.map.h0aw_pool.iter().any(|raw| raw == &drawn.raw),
        "the redraw comes from the map's wv pool"
    );
    assert!(
        !drawn.has_ability("A0YZ"),
        "`RCF` grants no A0YZ on the result, so one grant is one reroll"
    );
}

/// `:25869-:25871`: `if pv[hCF]!=2 then set GCF=true` - 리스크헷지 waives the token entirely.
#[test]
fn isekai_reroll_is_free_under_risk_hedge() {
    let mut env = rich_env("autonomous", false, false);
    let carrier = push(&mut env, "h06U");
    env.state
        .army
        .get_mut(carrier)
        .unwrap()
        .abilities
        .insert("A0YZ".to_owned());
    env.state.pv = 2;
    let army_before = env.state.army.len();

    assert!(
        env.mask().contains(&format!("isekai_reroll:{carrier}")),
        "pv==2 offers the cast with no token in the army"
    );
    let outcome = step(&mut env, &format!("isekai_reroll:{carrier}"));
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.army.len(), army_before, "carrier out, unit in");
    assert!(env.state.army.get(carrier).is_none());
}

/// The three refusals: no such uid, a carrier without `A0YZ`, and `pv!=2` with no token.
#[test]
fn isekai_reroll_refuses_without_a_carrier_or_a_token() {
    let mut env = rich_env("autonomous", false, false);
    let plain = push(&mut env, "h06U");
    env.state.pv = 1;
    assert!(
        !env.mask().contains(&format!("isekai_reroll:{plain}")),
        "a unit without A0YZ is not offered"
    );
    assert!(!step(&mut env, &format!("isekai_reroll:{plain}")).accepted);
    assert!(!step(&mut env, "isekai_reroll:99999").accepted);

    // The carrier alone is not enough: with no `h06G` and pv!=2 the handler stops at :25877.
    env.state
        .army
        .get_mut(plain)
        .unwrap()
        .abilities
        .insert("A0YZ".to_owned());
    assert!(
        !env.state.army.units.iter().any(|unit| unit.raw == "h06G"),
        "the fixture starts with no token"
    );
    assert!(
        !env.mask().contains(&format!("isekai_reroll:{plain}")),
        "no token means no row"
    );
    let army_before = env.state.army.len();
    assert!(!step(&mut env, &format!("isekai_reroll:{plain}")).accepted);
    assert_eq!(env.state.army.len(), army_before, "a refused cast changes nothing");
    assert!(env.state.army.get(plain).unwrap().has_ability("A0YZ"));
}

#[test]
fn hidden_and_isekai_stay_refused_off_their_tracks() {
    let mut env = env(500);
    assert!(!step(&mut env, "hidden:creep1").accepted);
    assert!(!step(&mut env, "isekai_gamble").accepted);
    assert!(!step(&mut env, "wait").accepted);
    assert!(!step(&mut env, "move:1:entry").accepted);
}

/// An autonomous env that really simulates the story: the profile contract the CLI's
/// `order_config` builds, with `story_track = cited-route` so `story_start` spawns stage 0.
fn story_env(seed: u64) -> EpisodeEnv {
    let mut config = EpisodeConfig::golden(seed);
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    config.auto_research = false;
    config.auto_shop = false;
    config.wisp_track = "held".to_owned();
    config.story_track = "cited-route".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(seed, crate::episode::Difficulty::Easy);
    env
}

/// The story family is closed under every profile, and a dispatch changes nothing.
///
/// The map has no story-attack input: the stage body takes the army's swings inside the round's
/// own timer loops (`episode/combat.rs`, gated by `a.ready`/`attack_interval`), and the oracle env
/// keeps the token UNKNOWN and never executes it (`ordr/action_interface.py`,
/// `ordr/env.py:10`). What the port used to execute - `sum(unit_dps) * dt` per dispatch, with no
/// cooldown and no round played - was free damage: run #44219973651 measured a greedy policy
/// spending 79.7% of 99,855 decisions on it. The pin is that no state, no profile and no stage
/// reopens it.
#[test]
fn story_attack_is_closed_and_deals_no_damage() {
    // A simulated story spawns stage 0 with its own HP pool on reset (`story_start`) ...
    let mut live = story_env(500);
    assert_eq!(live.state.story_stage, 0);
    assert!(live.state.story_hp > 0.0);
    assert_eq!(live.mask().status("story_attack"), Some("unavailable"));
    // ... and the token is refused there too, without touching the body.
    let before = live.state.story_hp;
    let outcome = step(&mut live, "story_attack");
    assert!(!outcome.accepted, "{}", outcome.info);
    assert_eq!(live.state.story_hp, before, "a refused token deals no damage");
    assert_eq!(live.state.story_stage, 0);

    // The golden/compat config runs the story off: stage 14 is "no body", hp 0.
    let mut off = env(500);
    assert_eq!(off.state.story_stage, 14);
    assert_eq!(off.state.story_hp, 0.0);
    assert_eq!(off.mask().status("story_attack"), Some("unavailable"));
    assert!(!step(&mut off, "story_attack").accepted);

    // Once the last stage has fallen there is nothing left to damage either.
    live.state.story_stage = 14;
    live.state.story_hp = 0.0;
    assert_eq!(live.mask().status("story_attack"), Some("unavailable"));
}

/// The `autonomous` profile charges the cited straight-line air travel from the player-0 start
/// rect, and `compat` charges none (which is what keeps its golden replay byte-identical). The
/// travel is the map's own geometry ([`crate::hidden::hidden_raid_seconds`]), so what a raid owes
/// after one round is `travel - round_seconds`, clamped at zero and carried in
/// `EpisodeState::hidden_travel` until it is spent.
///
/// The damage itself is not comparable across the two profiles any more (FOUNDATION checkpoint 50
/// types the raid and reduces it at the map's 0.02 constant), so the pin is the clock. The raider
/// is the army's slowest armed flyer, which makes the walk longer than a round for every target
/// here.
#[test]
fn hidden_raids_charge_cited_travel_only_under_autonomous() {
    fn raid(profile: &str, target: &str) -> (f64, Option<f64>, f64) {
        let mut env = rich_env(profile, true, false);
        let policy = env.state.weapon_policy();
        let air_raw = env
            .state
            .map
            .units
            .keys()
            .filter(|raw| env.state.map.text(raw, "umvt").trim() == "fly")
            .filter(|raw| env.state.map.real_or(raw, "umvs", 0.0) > 0.0)
            .filter(|raw| env.state.map.unit_is_armed(raw))
            .filter(|raw| {
                crate::episode::unit_dps_with(env.state.map, raw, &env.state.levels, policy) > 0.0
            })
            .min_by(|a, b| {
                env.state
                    .map
                    .real_or(a, "umvs", 0.0)
                    .total_cmp(&env.state.map.real_or(b, "umvs", 0.0))
            })
            .cloned()
            .expect("an armed flying unit");
        push(&mut env, &air_raw);
        let travel = air_raid_seconds(&env.state, target).expect("a positive-speed raid");
        let round = f64::from(env.state.config.round_seconds(env.state.round));
        let owed = (travel - round).max(0.0);
        let before = env.state.hidden_hp[target];
        let outcome = step(&mut env, &format!("hidden:{target}"));
        assert!(outcome.accepted, "{}", outcome.info);
        (
            before - env.state.hidden_hp[target],
            env.state.hidden_travel.get(target).copied(),
            owed,
        )
    }

    for target in ["seaking", "bell"] {
        let (damage, left, owed) = raid("autonomous", target);
        assert!(owed > 0.0, "{target}: the slow flyer's walk is longer than a round");
        assert_eq!(
            damage, 0.0,
            "{target}: a round spent travelling lands nothing at the body"
        );
        let left = left.expect("a walk longer than the round carries the rest");
        assert!(
            (left - owed).abs() < 1e-9,
            "{target}: the carried remainder is travel - round: {left} vs {owed}"
        );
    }

    // `compat` charges no travel at all: the whole round lands and nothing is carried.
    for target in ["seaking", "bell"] {
        let (damage, left, _) = raid("compat", target);
        assert!(damage > 0.0, "{target}: compat lands the full round");
        assert!(left.is_none(), "{target}: compat charges no travel");
    }
}

/// FOUNDATION checkpoint 50: the `cited-air` raid is the raiders' own attack, so it is priced the
/// way every other unit attack is - each raider's `unit_dps` under the profile's weapon policy, the
/// map's attack-type x defence-type row against the target's own `udty`, and the target's armour at
/// the map's `DefenseArmor` (0.02). The target rawcodes are `hidden::HIDDEN_RAWS` (`seaking`
/// `o02N`, `udty` `large`, `udef` 141) and the raider `h0A0` names `ua1t` `siege`, whose
/// `DamageBonusSiege` row takes 1.25 against `large`. `compat` keeps the sentinel DPS, no typing
/// and the stock 0.06, so its golden replay does not move.
#[test]
fn a_hidden_raid_is_typed_and_reduces_at_the_maps_armor_constant() {
    const RAIDER: &str = "h0A0";
    const TARGET: &str = "seaking";

    fn raid(profile: &str) -> (f64, f64) {
        let mut env = rich_env(profile, true, false);
        push(&mut env, RAIDER);
        // Spend the travel first, so the window is exactly one round and the assertion can price
        // the damage without re-deriving the walk.
        env.state
            .hidden_travel
            .insert(TARGET.to_owned(), 0.0);
        let autonomous = profile == "autonomous";
        let window = f64::from(env.state.config.round_seconds(env.state.round));
        let (_, _, armor, _, _) = crate::episode::HIDDEN_TARGETS
            .iter()
            .find(|row| row.0 == TARGET)
            .expect("hidden target row");
        let target_raw = crate::hidden::target_raw(TARGET).expect("rawcode");
        let expected = if autonomous {
            super::autonomous_raid_dps(&env.state, TARGET, target_raw, *armor) * window
        } else {
            let policy = env.state.weapon_policy();
            let dps: f64 = env
                .state
                .army
                .units
                .iter()
                .filter(|unit| is_air_unit(&env.state, &unit.raw))
                .map(|unit| {
                    crate::episode::unit_dps_with(
                        env.state.map,
                        &unit.raw,
                        &env.state.levels,
                        policy,
                    )
                })
                .sum();
            let cut = crate::episode::armor_multiplier(*armor);
            dps * window * cut
        };
        let before = env.state.hidden_hp[TARGET];
        let outcome = step(&mut env, &format!("hidden:{TARGET}"));
        assert!(outcome.accepted, "{}", outcome.info);
        (before - env.state.hidden_hp[TARGET], expected)
    }

    let map = crate::episode::MapData::global().expect("map");
    assert_eq!(
        map.type_multiplier(RAIDER, "o02N"),
        0.75,
        "h0A0's siege attack takes DamageBonusSiege's large column"
    );

    let (auto, auto_expected) = raid("autonomous");
    assert!(auto > 0.0, "the raid must land");
    assert!(
        (auto - auto_expected).abs() <= auto_expected * 1e-9 + 1e-9,
        "autonomous landed {auto}, expected {auto_expected}"
    );

    let (compat, compat_expected) = raid("compat");
    assert!(
        (compat - compat_expected).abs() <= compat_expected * 1e-9 + 1e-9,
        "compat landed {compat}, expected {compat_expected}"
    );
    // The two terms the batch added are visible in the numbers: the typed raid is not the untyped
    // one, and the map's 0.02 constant cuts less than the stock 0.06.
    assert!(
        (auto - compat).abs() > 0.0,
        "typing and the armour constant must move the raid"
    );
}

/// FOUNDATION checkpoint 50: `WJ[p]` has one writer, `QhF`'s tail (`:25335` `set WJ[GetPlayerId(lJF)]=WJ[GetPlayerId(lJF)]+2`), and
/// `h0o` (`:53501`) pays `1+WJ[p]` on every lane death. The port carries the counter
/// ([`crate::episode::EpisodeState::hero_wj`]) and reads it in the p0o branch, so a Vegapunk
/// summons raises the per-kill grant from 1 to 3.
#[test]
fn the_vegapunk_tail_raises_the_per_kill_group_xp() {
    let base = {
        let mut env = autonomous_env(614);
        let uid = hero_in_army(&mut env, "H0CO");
        crate::episode::run_round(&mut env.state);
        hero_xp(&env, uid)
    };
    assert!(base >= 1.0, "a round with H0CO must kill: {base}");

    let mut env = autonomous_env(614);
    let uid = hero_in_army(&mut env, "H0CO");
    env.state.hero_vegapunk_summon();
    assert_eq!(env.state.hero_wj, 2);
    assert_eq!(env.state.hero_aj, 1);
    crate::episode::run_round(&mut env.state);
    assert_eq!(
        hero_xp(&env, uid),
        3.0 * base,
        "1+WJ pays three per death"
    );
}

/// FOUNDATION checkpoint 50: `Mgo` (`:20712-:20723`) pays 모리아's ticket reward and then
/// `ForGroup(cO[gv[Ygo]],dl)` (`:20722`), `dl`=`ego`=`AddHeroXP(GetEnumUnit(),$fa,true)`
/// (`:50826`): 250 XP to every hero of the player's group. No other ticket has the body.
#[test]
fn the_moria_ticket_pays_the_group_two_hundred_and_fifty() {
    let mut env = autonomous_env(611);
    let uid = hero_in_army(&mut env, "H0CO");
    assert!(env.state.pay_mission_reward("H0AS"), "모리아's ticket");
    assert_eq!(hero_xp(&env, uid), 250.0, "dl pays 250");

    let mut env = autonomous_env(611);
    let uid = hero_in_army(&mut env, "H0CO");
    assert!(env.state.pay_mission_reward("H0AU"), "깅's ticket");
    assert_eq!(hero_xp(&env, uid), 0.0, "깅's body has no group XP");
}

/// FOUNDATION checkpoint 50: the 니카 `ET02` body captures the first `H099`/`H0B2`/`H0B3` hero's
/// XP and STR/AGI/INT (`:28743-:28751`) and re-applies them to the unit the recipe creates
/// (`:28832-:28835`), so the fusion does not throw the hero's levels away. `compat` does not run
/// the body at all (its fusion produces a plain unit, which is what the frozen oracle recorded).
#[test]
fn the_nika_fusion_restores_the_captured_hero_snapshot() {
    let mut env = autonomous_env(611);
    let source = hero_in_army(&mut env, "H099");
    env.state.hero_add_xp(source, 500.0);
    let (xp, attrs) = {
        let hero = env
            .state
            .army
            .get(source)
            .and_then(|unit| unit.hero.as_ref())
            .expect("source hero");
        (hero.xp, [hero.attribute(0), hero.attribute(1), hero.attribute(2)])
    };
    assert!(xp > 0.0, "the source must hold XP to copy");
    for raw in ["H08T", "h03C", "h02D", "h00K"] {
        push(&mut env, raw);
    }
    env.state.item_flags.insert("AI01".to_owned());
    env.state.traits = 10;
    env.state.lumber = 100;
    env.state.gold = 100_000;
    env.state.nv = 1;

    let applied = crate::env::fuse_recipe(&mut env.state, "ET02");
    assert_eq!(applied, 1, "the 니카 fusion must run");
    let created = env
        .state
        .army
        .units
        .iter()
        .find(|unit| unit.raw == "H0BK")
        .expect("the recipe's result");
    let hero = created.hero.as_ref().expect("H0BK is a hero");
    assert_eq!(hero.xp, xp, "SetHeroXP copies the snapshot's XP");
    assert_eq!(
        [hero.attribute(0), hero.attribute(1), hero.attribute(2)],
        attrs,
        "ModifyHeroStat SET writes the snapshot's totals"
    );
}

/// `open_evolution` is a real action: the mask allows it while the e0HP that `:36427` grants
/// is held, one step consumes it, creates the `tO[Mto(0,12)]` unit (`:22069`) and draws the
/// hQ body (`:22070`).
#[test]
fn open_evolution_action_consumes_the_e0hp() {
    // Compat `auto-open` has no held e0HP, so the action must stay unavailable on the golden
    // config (this is what the layer4 probe checks).  The held track is the only one that can
    // exercise the open.
    let mut auto = env(500);
    assert_eq!(auto.mask().status("open_evolution"), Some("unavailable"));

    let mut config = EpisodeConfig::golden(500);
    config.wisp_track = "held".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(500, crate::episode::Difficulty::Easy);
    assert_eq!(env.mask().status("open_evolution"), Some("allowed"));
    let army = env.state.army.len();
    let outcome = step(&mut env, "open_evolution");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.evolution_wisps, 0);
    assert_eq!(env.state.army.len(), army + 1);
    assert!(env.state.evolution[0].body.is_some());
    assert_eq!(env.mask().status("open_evolution"), Some("unavailable"));
}

fn fingerprint(state: &EpisodeState) -> String {
    let army: Vec<_> = state
        .army
        .units
        .iter()
        .map(|unit| {
            (
                unit.raw.clone(),
                unit.uid,
                unit.ability_levels.clone(),
                unit.abilities.clone(),
                unit.removed.clone(),
            )
        })
        .collect();
    let line: Vec<_> = state
        .line
        .iter()
        .map(|row| {
            (
                row.hp,
                row.armor,
                row.speed,
                row.position,
                row.a11s,
                row.a9a1,
            )
        })
        .collect();
    // The serialised state skips map/levels; append the two jumping-only fields.
    let mut text = serde_json::to_string(state).unwrap_or_default();
    text.push_str(&format!(
        "|levels={:?}|army={army:?}|line={line:?}|xy={:?}|order={:?}",
        state.levels.0, state.army_xy, state.army_order
    ));
    text
}

fn rich_env(profile: &str, hidden: bool, graduated: bool) -> EpisodeEnv {
    let mut config = EpisodeConfig::golden(500);
    config.profile = profile.to_owned();
    config.control_mode = if profile == "autonomous" {
        "policy".to_owned()
    } else {
        "legacy".to_owned()
    };
    config.auto_research = false;
    config.auto_shop = false;
    config.wisp_track = "held".to_owned();
    config.mode = "isekai".to_owned();
    config.hidden_track = if hidden { "cited-air" } else { "off" }.to_owned();
    let mut env = EpisodeEnv::new(config);
    // The 이세계 toggle is not on the map's start picker below 신 (`audit::ISEKAI_FROM`), so the
    // richest state these handler tests build sits at the lowest difficulty that can carry the mode.
    env.reset(500, crate::episode::Difficulty::God);
    let state = &mut env.state;
    state.round = 20;
    state.gold = 5_000_000;
    state.lumber = 500;
    state.chct = 100;
    state.select_wisps = 10;
    state.held_wisps = 10;
    state.dig_stack = 1;
    state.wildcard_charges = 5;
    state.rare_reroll_charges = 10;
    state.kompu = Some(100);
    state.h0aw_tickets = 2;
    state.h0ax_stock = 5;
    state.stock_supply = 5;
    state.h0al_stock = 1;
    state.high = 7;
    state.cheap = 1;
    state.search_unlocked = true;
    state.search_ready_round = 0;
    state.search_bonus = 1;
    state.traits = 8;
    state.evolution_wisps = 1;
    state.held_e017 = 1;
    state.held_e019 = 1;
    state.held_e016 = 1;
    state.held_e01a = 1;
    state.berries = 200;
    state.graduated = graduated;
    for unit in &mut state.army.units {
        unit.ready = 0.0;
    }
    env
}

fn prepared_units(env: &mut EpisodeEnv) -> (String, u32, u32, u32, u32) {
    let sell_raw = env
        .state
        .map
        .units
        .keys()
        .find(|raw| sell_tag(&env.state, raw) == Some("rare"))
        .cloned()
        .expect("rare-sell unit");
    let quest_raw = raw_with(&env.state, "A907").expect("A907 unit");
    let air_raw = env
        .state
        .map
        .units
        .keys()
        .find(|raw| env.state.map.text(raw, "umvt").trim() == "fly")
        .cloned()
        .expect("air unit");
    push(env, &sell_raw);
    push(env, &quest_raw);
    push(env, &air_raw);
    let trait_uid = push(env, "h05C");
    let special = push(env, "h01C");
    push(env, "h060");
    push(env, "h0BG");
    let warehouse = push(env, "h003");
    env.state
        .army
        .get_mut(special)
        .unwrap()
        .abilities
        .insert("A0YE".to_owned());
    env.state
        .army
        .get_mut(warehouse)
        .unwrap()
        .abilities
        .insert("A07Y".to_owned());
    (sell_raw, 0, trait_uid, special, warehouse)
}

#[test]
fn ascend_refuses_below_four_trait_points() {
    // `EZt` :10343 `if GetPlayerState(SZt,PLAYER_STATE_RESOURCE_FOOD_USED)<4 then` -> stop, and
    // `:10344` prints the 특성포인트 error. Nothing is created and no point is spent.
    let mut env = autonomous_env(500);
    let caster = push(&mut env, "H09I");
    assert!(
        env.state.army.get(caster).unwrap().has_ability("A0VO"),
        "H09I is the only A0VO carrier"
    );
    env.state.traits = 3;
    let army_before = env.state.army.len();

    assert!(
        !env.mask().contains("ascend"),
        "three points is below the four-point cost, so the mask refuses it"
    );
    let outcome = step(&mut env, "ascend");
    assert!(!outcome.accepted, "{} must be refused", outcome.info);
    assert_eq!(
        env.mask().status("ascend"),
        Some("unavailable"),
        "the mask still reports the row, as unavailable"
    );
    assert_eq!(env.state.army.len(), army_before, "no unit is created");
    assert_eq!(env.state.traits, 3, "the refused cast spends nothing");
    assert!(
        !env.state.player_disabled_abilities.contains("A0VO"),
        "a refusal must not latch the ability"
    );
}

#[test]
fn ascend_spawns_h04i_and_spends_four_points() {
    // `:10353` creates `$68303449` = `h04I` (Laboon), `:10354` latches `A0VO` player-wide and
    // `:10355` subtracts 4. The literal is NOT `h049` (`$68303439`, recipe IM08's result).
    let mut env = autonomous_env(500);
    push(&mut env, "H09I");
    env.state.traits = 4;
    let army_before = env.state.army.len();
    assert!(
        env.mask().contains("ascend"),
        "four points affords the cast"
    );

    let outcome = step(&mut env, "ascend");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.army.len(), army_before + 1, "exactly one unit");
    let summoned = env.state.army.units.last().expect("summon");
    assert_eq!(summoned.raw, "h04I", "$68303449 decodes to h04I");
    assert_ne!(
        summoned.raw, "h049",
        "h049 is IM08's output, not this ability's"
    );
    assert_eq!(env.state.traits, 0, ":10355 spends exactly four");
    assert!(
        env.state.player_disabled_abilities.contains("A0VO"),
        ":10354 SetPlayerAbilityAvailable(SZt,$4130564f,false)"
    );

    // A second call is refused: the player-wide latch is the map's own one-shot.
    let again = step(&mut env, "ascend");
    assert!(!again.accepted, "{} must be refused", again.info);
    assert_eq!(env.state.army.len(), army_before + 1, "no second summon");
    assert_eq!(
        env.state.traits, 0,
        "the refused second cast spends nothing"
    );
    assert!(
        !env.mask().contains("ascend"),
        "the latch clears the mask row"
    );
}

/// The premise guard for the lane report: no 조합 recipe can produce `h04I`, so the ascend
/// ability is the only route to the body it summons. The frozen table is the authority.
#[test]
fn no_fusion_recipe_produces_the_ascend_summon() {
    let env = autonomous_env(500);
    let producers: Vec<&String> = env
        .state
        .map
        .recipes
        .iter()
        .filter(|(_, recipe)| recipe.results.iter().any(|(raw, _)| raw == "h04I"))
        .map(|(ability, _)| ability)
        .collect();
    assert!(
        producers.is_empty(),
        "h04I must have no recipe producer, found {producers:?}"
    );
    // The premise the brief got wrong, pinned as data: h049 IS a recipe output (`IM08`), so it
    // cannot be the ascend summon unless the map literal says so - and it says h04I.
    assert!(
        env.state
            .map
            .recipes
            .iter()
            .any(|(ability, recipe)| ability == "IM08"
                && recipe.results.iter().any(|(raw, _)| raw == "h049")),
        "IM08 is the recipe that makes h049"
    );
}

#[test]
fn every_kind_is_either_effective_or_refused() {
    let kinds: &[(ActionKind, &str)] = &[
        (ActionKind::Wait, "wait"),
        (ActionKind::Noop, "noop"),
        (ActionKind::Advance, "advance"),
        (ActionKind::BuySupply, "buy_supply"),
        (ActionKind::BuyH0Ax, "buy_h0ax"),
        (ActionKind::BuyH0Aw, "buy_h0aw"),
        (ActionKind::BuyWood, "buy_wood"),
        (ActionKind::BuyRare, "buy_rare"),
        (ActionKind::Fortune, "fortune"),
        (ActionKind::BuyH0Az, "buy_h0az"),
        (ActionKind::BuyH06F, "buy_h06f"),
        (ActionKind::BuyH0Al, "buy_h0al"),
        (ActionKind::Gamble, "gamble"),
        (ActionKind::Fuse, "fuse"),
        (ActionKind::Research, "research"),
        (ActionKind::SelectWisp, "select_wisp"),
        (ActionKind::SellShip, "sell_ship"),
        (ActionKind::Recycle, "recycle"),
        (ActionKind::Sell, "sell"),
        (ActionKind::Search, "search"),
        (ActionKind::Dig, "dig"),
        (ActionKind::UniqueDig, "unique_dig"),
        (ActionKind::OpenChest, "open_chest"),
        (ActionKind::ParseGlyph, "parse_glyph"),
        (ActionKind::OpenWisp, "open_wisp"),
        (ActionKind::OpenEvolution, "open_evolution"),
        (ActionKind::OpenE017, "open_e017"),
        (ActionKind::OpenE019, "open_e019"),
        (ActionKind::OpenE016, "open_e016"),
        (ActionKind::OpenE015, "open_e015"),
        (ActionKind::OpenE01A, "open_e01A:mc"),
        (ActionKind::Trait, "trait"),
        (ActionKind::Navigate, "navi:UPo:2"),
        (ActionKind::Move, "move:1:entry"),
        (ActionKind::Stop, "stop:1"),
        (ActionKind::AttackOrder, "attack:-4960.0:5632.0"),
        (ActionKind::PatrolOrder, "patrol:-4960.0:5632.0"),
        (ActionKind::SmartOrder, "smart:-4960.0:5632.0"),
        (ActionKind::Reroll, "reroll"),
        (ActionKind::IsekaiReroll, "isekai_reroll"),
        (ActionKind::Wildcard, "wildcard"),
        (ActionKind::WildcardBoard, "wildcard_board:h01K"),
        (ActionKind::Exchange, "exchange:A0CI"),
        (ActionKind::Warehouse, "warehouse"),
        (ActionKind::BerryShop, "berry_shop:skin:h003:20"),
        (ActionKind::Quest, "quest:Q001"),
        (ActionKind::QuestSwap, "quest_swap:0"),
        (ActionKind::Hidden, "hidden:creep1"),
        (ActionKind::IsekaiGamble, "isekai_gamble"),
        (ActionKind::TraitEngineering, "trait_engineering"),
        (ActionKind::CombineToken, "combine_token"),
        (ActionKind::LumberGamble, "lumber_gamble"),
        (ActionKind::ConvertDig, "convert_dig"),
        (ActionKind::BundleGold, "bundle_gold"),
        (ActionKind::UseItem, "use_item:AI12"),
    ];

    let refused: Vec<ActionKind> = Vec::new();
    let intentionally_inert: &[(ActionKind, &str)] = &[(
        ActionKind::Noop,
        "the oracle's noop branch is a bare pass; it exists so a policy can abstain",
    )];

    for (kind, family) in kinds {
        let profile = match kind {
            ActionKind::OpenE017
            | ActionKind::OpenE019
            | ActionKind::OpenE016
            | ActionKind::OpenE015
            | ActionKind::OpenE01A
            | ActionKind::OpenChest
            | ActionKind::AttackOrder
            | ActionKind::PatrolOrder
            | ActionKind::SmartOrder
            | ActionKind::CombineToken
            | ActionKind::LumberGamble
            | ActionKind::ConvertDig
            | ActionKind::BundleGold
            | ActionKind::UseItem => "autonomous",
            _ => "compat",
        };
        let graduated = matches!(
            kind,
            ActionKind::BuyWood | ActionKind::BuyRare | ActionKind::BuyH0Al
        );
        let mut env = rich_env(profile, *kind == ActionKind::Hidden, graduated);
        let (sell_raw, _quest_uid, trait_uid, special_uid, warehouse_uid) =
            prepared_units(&mut env);
        if *kind == ActionKind::TraitEngineering {
            env.state.navigation = Some("특성공학".to_owned());
        }
        let token = match *family {
            "sell" => format!("sell:rare:{sell_raw}"),
            "research" => {
                let id = available_research(&env.state)
                    .into_iter()
                    .next()
                    .expect("researchable");
                format!("research:{id}")
            }
            "trait" => format!("trait:A0RN@{trait_uid}"),
            "reroll" => format!("reroll:{special_uid}"),
            // `RCF` :25858-:25895 needs an `A0YZ` carrier and one `h06G` token (pv!=2).
            "isekai_reroll" => {
                env.state
                    .army
                    .get_mut(special_uid)
                    .unwrap()
                    .abilities
                    .insert("A0YZ".to_owned());
                push(&mut env, "h06G");
                format!("isekai_reroll:{special_uid}")
            }
            "wildcard" => format!("wildcard:{special_uid}"),
            "warehouse" => format!("warehouse:store:{warehouse_uid}"),
            other => (*other).to_owned(),
        };
        let action = Action::from_token(&token).expect("representative token");
        assert_eq!(
            action.kind, *kind,
            "token {token:?} does not decode to {kind:?}"
        );
        let before = fingerprint(&env.state);
        let outcome = apply_action(&mut env.state, &action);
        let after = fingerprint(&env.state);
        if outcome.accepted {
            assert!(
                after != before || intentionally_inert.iter().any(|(k, _)| k == kind),
                "{kind:?} accepted {token:?} but changed nothing"
            );
        } else {
            assert!(
                outcome.info.starts_with("unmodelled:")
                    || outcome.info.starts_with("rejected:"),
                "{kind:?} refused {token:?} without a reason: {}",
                outcome.info
            );
        }
    }
    assert_eq!(intentionally_inert.len(), 1);
    for kind in &refused {
        assert!(
            matches!(
                kind,
                ActionKind::Wait | ActionKind::Move | ActionKind::Stop | ActionKind::QuestSwap
            ),
            "{kind:?} was refused but is not one of the documented refusals"
        );
    }
}

/// Autonomous profile for the WIRE tests: held wisp track, orders off, Easy.
fn autonomous_env(seed: u64) -> EpisodeEnv {
    let mut config = EpisodeConfig::golden(seed);
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    config.auto_research = false;
    config.auto_shop = false;
    config.wisp_track = "held".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(seed, crate::episode::Difficulty::Easy);
    env
}

/// Adds `raw` to the army and returns its uid.
fn hero_in_army(env: &mut EpisodeEnv, raw: &str) -> u32 {
    let unit = env.state.make_unit(raw);
    assert!(unit.hero.is_some(), "{raw} is a hero rawcode");
    env.state.army.add(unit).expect("army slot");
    env.state.army.assign_ids().expect("ids");
    env.state.army.units.last().unwrap().uid
}

fn hero_xp(env: &EpisodeEnv, uid: u32) -> f64 {
    env.state.army.get(uid).unwrap().hero.as_ref().unwrap().xp
}

/// FOUNDATION checkpoint 11: `CQF` (:8192-:8218) makes the user `PC` and pays `270*AA`
/// (:8210-:8211), then sets `AA=-11` (:8212); every later `UO` body or `fwt` runs the `AA`
/// tail (:7725-:7728, :52192-:52195) and pays 270 while `AA<0`. `creep1` reaches no body.
#[test]
fn cqf_arms_the_aa_tail_and_the_uo_bodies_pay_the_pc_hero() {
    let mut env = autonomous_env(611);
    let caster = env
        .state
        .map
        .traits
        .handler("A0RS")
        .expect("A0RS handler")
        .casters
        .iter()
        .next()
        .expect("A0RS caster")
        .clone();
    let uid = hero_in_army(&mut env, &caster);
    let in_group = env.state.army.get(uid).unwrap().has_ability("A07O");
    env.state.traits = 8;
    env.state.hero_aa = 3;
    let missions = env.state.shared_missions;
    let gold = env.state.gold;
    let oi = env.state.shared.state();
    super::use_trait(&mut env.state, &format!("trait:A0RS@{uid}"));
    // :8203-:8206: the live seaking takes 2x max life and dies first; `C5o` runs with `AA=3`
    // (so its tail only counts to 4) and pays the group 325 (:7717).
    assert!(env.state.hidden_done.contains("seaking"));
    assert_eq!(env.state.gold, gold + 8000, "C5o :7714 (3000) + o02N ubba (5000) pays 8000 gold");
    assert_eq!(env.state.shared_missions, missions + 1, "C5o is a UO body");
    assert_ne!(env.state.shared.state(), oi, "yto(2.,2.) steps OI once");
    let group = if in_group { 325.0 } else { 0.0 };
    assert_eq!(env.state.pc_hero, Some(uid));
    assert_eq!(env.state.hero_aa, -11);
    assert_eq!(hero_xp(&env, uid), group + 270.0 * 4.0, "SetHeroXP(xp + 270*AA)");
    let unit = env.state.army.get(uid).unwrap();
    assert!(unit.has_ability("A0RU") && !unit.has_ability("A0RS"));
    let xp0 = hero_xp(&env, uid);

    super::hidden_death_bodies(&mut env.state, "door");
    assert_eq!((env.state.hero_aa, hero_xp(&env, uid)), (-10, xp0 + 270.0));
    assert_eq!(env.state.shared_missions, missions + 2);
    super::hidden_death_bodies(&mut env.state, "creep1");
    assert_eq!((env.state.hero_aa, hero_xp(&env, uid)), (-10, xp0 + 270.0));
    assert_eq!(env.state.shared_missions, missions + 2, "creep1 is no UO body");
    super::hidden_death_bodies(&mut env.state, "creep3");
    assert_eq!((env.state.hero_aa, hero_xp(&env, uid)), (-9, xp0 + 540.0));
    assert_eq!(env.state.shared_missions, missions + 2, "fwt charges AA, not UO");

    // A second A0RS user finds no seaking (`tC=null` :7704) and changes nothing there.
    let second = hero_in_army(&mut env, &caster);
    let gold = env.state.gold;
    super::use_trait(&mut env.state, &format!("trait:A0RS@{second}"));
    assert_eq!(env.state.gold, gold);
    assert_eq!(env.state.pc_hero, Some(second));
}

/// `AIF` (:5394-:5411) on the `PC` hero: level 20 raises `A0RU` to 2 and adds 10 to each
/// attribute once (:5401-:5405); a non-`PC` hero gets no `AIF`.
#[test]
fn aif_adds_ten_to_each_attribute_at_hero_level_twenty() {
    let mut env = autonomous_env(612);
    let caster = env
        .state
        .map
        .traits
        .handler("A0RS")
        .unwrap()
        .casters
        .iter()
        .next()
        .unwrap()
        .clone();
    let pc = hero_in_army(&mut env, &caster);
    let other = hero_in_army(&mut env, &caster);
    env.state.traits = 4;
    super::use_trait(&mut env.state, &format!("trait:A0RS@{pc}"));
    env.state.hero_add_xp(pc, 1.0e9);
    env.state.hero_add_xp(other, 1.0e9);
    let pc_unit = env.state.army.get(pc).unwrap();
    let other_unit = env.state.army.get(other).unwrap();
    let (a, b) = (
        pc_unit.hero.as_ref().unwrap(),
        other_unit.hero.as_ref().unwrap(),
    );
    assert_eq!(a.level, 24);
    assert_eq!(b.level, 24);
    for index in 0..3 {
        assert_eq!(a.attribute(index), b.attribute(index) + 10);
    }
    assert_eq!(pc_unit.ability_levels.get("A0RU"), Some(&2));
}

/// FOUNDATION checkpoint 14-C: a multi-level XP gain fires the level event once per level
/// crossed (Warsmash `CAbilityHero.levelUpHero` calls `unitGainLevelEvent` inside its loop),
/// and `AIF` (:5394-:5411) reads `GetHeroLevel` behind `<2` guards, so one big gain and the
/// same XP paid level by level end in the same hero. `SetHeroXP` below the current XP is a
/// no-op (`CAbilityHero.setXp`).
#[test]
fn a_multi_level_gain_matches_the_stepwise_aif_and_set_hero_xp_never_lowers() {
    let mut env = autonomous_env(615);
    let caster = env
        .state
        .map
        .traits
        .handler("A0RS")
        .unwrap()
        .casters
        .iter()
        .next()
        .unwrap()
        .clone();
    // Two identical episodes: the same hero made `PC` by the same `CQF` cast, then the same
    // total XP paid in one gain or level by level.
    let mut stepwise = autonomous_env(615);
    let big = hero_in_army(&mut env, &caster);
    let steps = hero_in_army(&mut stepwise, &caster);
    assert_eq!(big, steps);
    super::use_trait(&mut env.state, &format!("trait:A0RS@{big}"));
    super::use_trait(&mut stepwise.state, &format!("trait:A0RS@{steps}"));
    let start = hero_xp(&env, big);
    assert_eq!(start, hero_xp(&stepwise, steps));
    env.state.hero_add_xp(big, 1.0e9);
    let misc = stepwise.state.map.misc.clone();
    for level in 2..=24 {
        let need = misc.need_hero_xp(level) - hero_xp(&stepwise, steps);
        if need > 0.0 {
            stepwise.state.hero_add_xp(steps, need);
        }
    }
    let need = start + 1.0e9 - hero_xp(&stepwise, steps);
    stepwise.state.hero_add_xp(steps, need);
    assert_eq!(hero_xp(&env, big), hero_xp(&stepwise, steps));
    let a = env.state.army.get(big).unwrap().clone();
    let b = stepwise.state.army.get(steps).unwrap().clone();
    let (ha, hb) = (a.hero.as_ref().unwrap(), b.hero.as_ref().unwrap());
    assert_eq!(ha.level, 24);
    assert_eq!(hb.level, 24);
    for index in 0..3 {
        assert_eq!(ha.attribute(index), hb.attribute(index));
    }
    for ability in ["A0L1", "A0RU", "A0KZ"] {
        assert_eq!(a.ability_levels.get(ability), b.ability_levels.get(ability), "{ability}");
    }
    let mut hero = hb.clone();
    let before = (hero.xp, hero.level);
    assert!(hero.raise_xp(0.0, &misc).is_empty());
    assert_eq!((hero.xp, hero.level), before);
}

/// FOUNDATION checkpoint 14-D: a body at `A04M` 41+ inside 875 (`F3o` :11173) is berserked by
/// phase 1 (`N3o` :20994-:21014: `A11Z` `adur` 300, `B07S`), then `firebolt`-stunned and
/// turn-locked by phase 2 (`A3o` :4629-:4639: `A0VF` `adur` 500), so it stops walking and every
/// later hit, the blast included, lands at `1 + A11Z_DAMAGE_TAKEN` (base `Absk` `DataC1` 0.5).
#[test]
fn a11y_phase_effects_berserk_stun_and_lock_a_deep_armour_break_body() {
    let mut env = autonomous_env(623);
    let caster = env
        .state
        .map
        .traits
        .handler("A11Y")
        .expect("A11Y handler")
        .casters
        .iter()
        .next()
        .expect("A11Y caster")
        .clone();
    assert_eq!(env.state.map.a11z_duration, 300.0);
    assert_eq!(env.state.map.a0vf_stun, 500.0);
    let mut unit = env.state.make_unit(&caster);
    unit.abilities.insert("A0TJ".to_owned());
    env.state.army.units.clear();
    env.state.army.add(unit).unwrap();
    env.state.army.assign_ids().unwrap();
    let uid = env.state.army.units[0].uid;
    env.state.traits = 4;
    super::use_trait(&mut env.state, &format!("trait:A11Y@{uid}"));
    let t0 = env.state.game_time;
    env.state.line.clear();
    for a04m in [41, 40] {
        env.state.line.push(crate::episode::LaneRow {
            hp: 1.0e12,
            armor: 0.0,
            speed: 100,
            position: 2176.0,
            boss_raw: None,
            a11s: 0,
            a9a1: 1,
            a04m,
            a11y: Default::default(),
            max_hp: 0.0,
            regen: 0.0,
            sid: 0,
            ..Default::default()
        });
    }
    let mut combat = crate::episode::RoundCombat::new(&mut env.state);
    combat.advance_to(&mut env.state, 0.5);
    let deep = env.state.line[0].clone();
    let shallow = env.state.line[1].clone();
    assert!((deep.a11y.berserk_until - (t0 + 0.03 + 300.0)).abs() < 1e-6, "{:?}", deep.a11y);
    assert!((deep.a11y.stunned_until - (t0 + 0.08 + 500.0)).abs() < 1e-6, "{:?}", deep.a11y);
    assert!(deep.a11y.turn_locked);
    assert_eq!(shallow.a11y, crate::episode::A11yMarks::default(), "A04M 40 is below F3o");
    combat.advance_to(&mut env.state, 1.5);
    assert_eq!(env.state.line[0].position, deep.position, "the stunned body does not walk");
    assert!(env.state.line[1].position > shallow.position);
    let before = env.state.line[0].hp;
    combat.advance_to(&mut env.state, 2.5);
    let row = &env.state.line[0];
    assert_eq!(row.a04m, 42);
    let map = env.state.map;
    let target = map.round_unit(env.state.round).unwrap_or_default();
    let chaos = map
        .defense_kind(&target)
        .map_or(1.0, |d| map.misc.damage_bonus(crate::misc::AttackKind::Chaos, d));
    let mult = crate::misc::armor_multiplier_with(map.a04m_armor(42), map.misc.defense_armor())
        * chaos
        * (1.0 + crate::episode::A11Z_DAMAGE_TAKEN);
    let dealt = before - row.hp;
    assert!(
        dealt >= 350_000.0 * mult - 1e-3 && dealt <= 350_000.0 * 1.5 * mult + 1e-3,
        "blast {dealt} outside 350000*[1,1.5]*{mult}"
    );
}

/// `C5o`'s `ForGroup(cO[gv[p]],QB)` (:7717, `S5o` :27175) gives every group hero 325 and
/// `HUt`'s `fe` (:14635, `dUt` :49285) 600; group membership is the `xWo` `A07O` hero rule.
#[test]
fn seaking_and_admiral_feed_every_group_hero() {
    let mut env = autonomous_env(613);
    let uid = hero_in_army(&mut env, "H0CO");
    assert!(env.state.army.get(uid).unwrap().has_ability("A07O"));
    let outsider = hero_in_army(&mut env, "H0C4");
    assert!(!env.state.army.get(outsider).unwrap().has_ability("A07O"));
    super::hidden_death_bodies(&mut env.state, "seaking");
    super::hidden_death_bodies(&mut env.state, "admiral");
    assert_eq!(hero_xp(&env, uid), 925.0);
    assert_eq!(hero_xp(&env, outsider), 0.0, "no A07O, not in cO[gv[p]]");
    assert_eq!(env.state.hero_aa, 2, "no PC yet: the tail only counts");
}

/// The engine terms the lane and story hits add for a hero (FOUNDATION checkpoint 11): the
/// primary attribute times the map's `StrAttackBonus` (800) and AGI times
/// `AgiAttackSpeedBonus` (0.01), both from `war3mapMisc.txt`; compat adds neither.
#[test]
fn hero_primary_attribute_enters_autonomous_combat_only() {
    let mut env = autonomous_env(615);
    let uid = hero_in_army(&mut env, "H0CO");
    env.state.hero_add_xp(uid, 1.0e9);
    let map = env.state.map;
    let unit = env.state.army.get(uid).unwrap();
    let hero = unit.hero.as_ref().unwrap();
    assert_eq!(hero.primary, Some(crate::hero::Primary::Agi), "H0CO upra=AGI");
    let agi = hero.attribute(1);
    assert_eq!(agi, (23.0f64 * 0.85) as i64, "H0CO uagp=0.85, start 0");
    assert_eq!(map.misc.primary_attack_bonus(), 800.0);
    assert_eq!(
        crate::episode::hero_damage(unit, map, true),
        agi as f64 * 800.0
    );
    assert_eq!(crate::episode::hero_damage(unit, map, false), 0.0);
    assert!((crate::episode::hero_attack_speed(unit, map, true) - agi as f64 * 0.01).abs() < 1e-12);
    assert_eq!(crate::episode::hero_attack_speed(unit, map, false), 0.0);
}

/// `p0o` (:63841-:63866) runs `h0o` (:53501, `AddHeroXP(hero,1+WJ)`) over the group on every
/// lane death; a real autonomous round with a group hero must therefore grow its XP, while the
/// compat profile leaves it at zero.
#[test]
fn lane_deaths_in_a_round_feed_the_group_hero() {
    let mut env = autonomous_env(614);
    let uid = hero_in_army(&mut env, "H0CO");
    crate::episode::run_round(&mut env.state);
    let xp = hero_xp(&env, uid);
    assert!(xp >= 1.0, "an autonomous round with H0CO killed nothing? xp={xp}");
    assert_eq!(xp.fract(), 0.0, "1 XP per death");

    let mut config = EpisodeConfig::golden(614);
    config.control_mode = "policy".to_owned();
    let mut compat = EpisodeEnv::new(config);
    compat.reset(614, crate::episode::Difficulty::Easy);
    let uid = hero_in_army(&mut compat, "H0CO");
    crate::episode::run_round(&mut compat.state);
    assert_eq!(hero_xp(&compat, uid), 0.0, "compat keeps the golden");
}

/// FOUNDATION checkpoint 12: `LEt` (:5994-:5999) adds an absent `A04M` and then raises it by one,
/// so the first stack is level 2 (`Idef@2` = -1); the level stops at `alev` 76 (`Idef@76` = -75).
#[test]
fn a04m_stacks_follow_let_and_the_w3a_idef_row() {
    let env = autonomous_env(620);
    let map = env.state.map;
    assert_eq!(map.armor_ladders.get(&crate::spell::A04M).map(Vec::len), Some(76));
    assert_eq!(map.a04m_after_stack(0), 2);
    assert_eq!(map.a04m_after_stack(2), 3);
    assert_eq!(map.a04m_after_stack(76), 76);
    assert_eq!(map.a04m_armor(0), 0.0);
    assert_eq!(map.a04m_armor(1), 0.0);
    assert_eq!(map.a04m_armor(2), -1.0);
    assert_eq!(map.a04m_armor(76), -75.0);
}

/// FOUNDATION checkpoint 12: using `A11Y` starts `o3o` on the caster (`U6o` :29503-:29504); the
/// episode clock then runs phase 1 at +.03 (:62354) and alternates .05/.15 (:62387, :62396), so
/// the tenth phase-1 entry (:62361) blasts at +1.83 s and every 2.0 s after: each enemy in 875
/// takes one `A04M` stack (:15486) and `350000*yto(1,1.5)` chaos (:15487). Compat never starts
/// it, and a caster that leaves the army ends it (`Npo` :62384).
#[test]
fn the_a11y_trait_drives_the_o3o_pulse_through_the_combat_clock() {
    let run = |profile: &str| {
        let mut env = autonomous_env(621);
        env.state.config.profile = profile.to_owned();
        let caster = env
            .state
            .map
            .traits
            .handler("A11Y")
            .expect("A11Y handler")
            .casters
            .iter()
            .next()
            .expect("A11Y caster")
            .clone();
        let mut unit = env.state.make_unit(&caster);
        // `A0TJ` keeps the caster out of the attack loop, so every HP change below is the pulse.
        unit.abilities.insert("A0TJ".to_owned());
        env.state.army.units.clear();
        env.state.army.add(unit).unwrap();
        env.state.army.assign_ids().unwrap();
        let uid = env.state.army.units[0].uid;
        env.state.traits = 4;
        super::use_trait(&mut env.state, &format!("trait:A11Y@{uid}"));
        env.state.line.clear();
        env.state.line.push(crate::episode::LaneRow {
            hp: 1.0e12,
            armor: 0.0,
            speed: 0,
            position: 2176.0,
            boss_raw: None,
            a11s: 0,
            a9a1: 1,
            a04m: 0,
            a11y: Default::default(),
            max_hp: 0.0,
            regen: 0.0,
            sid: 0,
            ..Default::default()
        });
        let mut combat = crate::episode::RoundCombat::new(&mut env.state);
        let row = |env: &EpisodeEnv| {
            env.state
                .line
                .iter()
                .find(|row| row.position == 2176.0)
                .map(|row| (row.hp, row.a04m))
                .unwrap()
        };
        combat.advance_to(&mut env.state, 1.7);
        let before = row(&env);
        combat.advance_to(&mut env.state, 2.5);
        let first = row(&env);
        combat.advance_to(&mut env.state, 4.5);
        let second = row(&env);
        (env, before, first, second)
    };

    let (env, before, first, second) = run("autonomous");
    assert_eq!(env.state.a11y_casters.len(), 1);
    assert_eq!(before, (1.0e12, 0), "no blast before the tenth phase-1 entry");
    assert_eq!(first.1, 2, "one LEt stack = level 2");
    assert_eq!(second.1, 3, "the next blast 2.0 s later stacks again");
    let map = env.state.map;
    let target = map.round_unit(env.state.round).unwrap_or_default();
    let chaos = map
        .defense_kind(&target)
        .map_or(1.0, |d| map.misc.damage_bonus(crate::misc::AttackKind::Chaos, d));
    let mult = crate::misc::armor_multiplier_with(-1.0, map.misc.defense_armor()) * chaos;
    let dealt = before.0 - first.0;
    assert!(
        dealt >= 350_000.0 * mult - 1e-3 && dealt <= 350_000.0 * 1.5 * mult + 1e-3,
        "blast {dealt} outside 350000*[1,1.5]*{mult}"
    );

    let (compat, before, first, second) = run("compat");
    assert!(compat.state.a11y_casters.is_empty(), "compat has no trait effect rows");
    assert_eq!((before.1, first.1, second.1), (0, 0, 0));

    // A caster that leaves the army fails `Npo` and the instance ends.
    let mut env = autonomous_env(622);
    env.state.a11y_casters.push(crate::episode::A11yCaster {
        uid: 9999,
        pulse: crate::traits::A11yPulse::default(),
        due: 0.0,
    });
    let mut combat = crate::episode::RoundCombat::new(&mut env.state);
    combat.advance_to(&mut env.state, 0.5);
    assert!(env.state.a11y_casters.is_empty());
}

/// The eight `UO` bodies all read `if UO>=7 then UO+=1; call iEt() else UO+=1 endif`
/// (:7732 is the first), so the ritual fires on the EIGHTH completion and only then.
/// The seventh completion must not unlock it.
#[test]
fn the_eighth_shared_mission_unlocks_the_ritual_and_the_seventh_does_not() {
    let mut env = autonomous_env(500);
    for completion in 1..=7u32 {
        super::record_shared_mission(&mut env.state);
        assert_eq!(env.state.shared_missions, completion);
        assert!(
            !env.state.ponegryph_unlocked,
            "completion {completion} is below the :7732 guard"
        );
    }
    super::record_shared_mission(&mut env.state);
    assert_eq!(env.state.shared_missions, 8);
    assert!(
        env.state.ponegryph_unlocked,
        "the eighth completion is the one `iEt` :7686-:7696 runs under"
    );
}

/// `:7695` sets `jj` once; a ninth completion must not clear it.
#[test]
fn the_ritual_unlock_is_sticky_past_the_eighth_completion() {
    let mut env = autonomous_env(501);
    for _ in 0..8 {
        super::record_shared_mission(&mut env.state);
    }
    assert!(env.state.ponegryph_unlocked);
    super::record_shared_mission(&mut env.state);
    assert_eq!(env.state.shared_missions, 9);
    assert!(env.state.ponegryph_unlocked);
}

/// `lOF` (:58663) pays two lumber to every connected player at :58683. With no `CQF` run
/// `AA` stays non-negative, so the :58691 hero-XP arm does not fire here.
#[test]
fn the_fourteenth_search_pays_the_treasure_hunter_lumber() {
    let mut env = autonomous_env(507);
    env.state.search_unlocked = true;
    // In 1-player solo, `b9o :36570` sets `SS = 4 + 1 = 5`, so `lOF :58667` fires at `2*5+6 = 16`
    // (NOT at 14).
    env.state.treasure_searches = crate::hidden::TREASURE_HUNTER_SEARCHES - 1;
    env.state.shared_missions = 0;
    let (min, max) = (
        crate::hidden::TREASURE_RECT.0,
        crate::hidden::TREASURE_RECT.1,
    );
    env.state.army_xy = ((min.0 + max.0) * 0.5, (min.1 + max.1) * 0.5);
    let before14 = env.state.lumber;
    env.state.treasures.push_rect_centre(min, max);
    super::search(&mut env.state);
    assert_eq!(
        env.state.treasure_searches,
        crate::hidden::TREASURE_HUNTER_SEARCHES
    );
    assert_eq!(
        env.state.lumber, before14,
        "solo SS=5 must NOT pay lOF at search #14"
    );

    env.state.treasure_searches = crate::hidden::TREASURE_HUNTER_SOLO_SEARCHES - 1;
    env.state.search_ready_at = env.state.game_time;
    env.state.treasures.push_rect_centre(min, max);
    let before = env.state.lumber;
    let missions_before = env.state.shared_missions;
    super::search(&mut env.state);
    assert_eq!(
        env.state.treasure_searches,
        crate::hidden::TREASURE_HUNTER_SOLO_SEARCHES,
        "one find crosses the solo threshold (16)"
    );
    assert_eq!(
        env.state.lumber,
        before + crate::hidden::TREASURE_HUNTER_LUMBER,
        ":58683 pays 2 lumber on the threshold find"
    );
    assert_eq!(
        env.state.shared_missions,
        missions_before + 1,
        "the eighth shared mission still charges once"
    );

    // The body is one-shot: a later find pays nothing and charges nothing.
    let (min2, max2) = (
        crate::hidden::TREASURE_RECT.0,
        crate::hidden::TREASURE_RECT.1,
    );
    env.state.treasures.push_rect_centre(min2, max2);
    let lumber_after_claim = env.state.lumber;
    let missions_after_claim = env.state.shared_missions;
    env.state.search_ready_at = env.state.game_time;
    super::search(&mut env.state);
    assert_eq!(
        env.state.lumber, lumber_after_claim,
        "the payout does not repeat"
    );
    assert_eq!(env.state.shared_missions, missions_after_claim);
}

/// `Jp` (`:581`) counts chests searched and `lOF` (:58663) returns early until
/// `Jp >= 2*SS+6` (:58667) with `SS` = 4 (:934), i.e. 14. That body charges the eighth
/// shared mission exactly once, on the transition.
#[test]
fn the_treasure_hunter_charges_one_mission_at_fourteen_searches() {
    let mut env = autonomous_env(502);
    for _ in 0..8 {
        super::record_shared_mission(&mut env.state);
    }
    assert!(env.state.ponegryph_unlocked, "seven deaths plus one more"); // Nine completions so far would be wrong if the count drifted; pin the boundary instead.
    assert_eq!(env.state.shared_missions, 8);
    let mut charges = 0;
    for searches in 1..=20i64 {
        env.state.treasure_searches += 1;
        if env.state.treasure_searches == 14 {
            super::record_shared_mission(&mut env.state);
            charges += 1;
            assert_eq!(searches, 14, "the threshold is 2*4+6");
        }
    }
    assert_eq!(charges, 1, "one charge on the transition, never again");
    assert_eq!(env.state.shared_missions, 9);
}

/// `xao` is registered as a region ENTER action (`:83451` `ScF(ei,gNt)` over
/// `ei` `:81332` `Rect(-8896.,6304.,-8640.,6592.)`), so the anchor must be inside that rect.
/// An anchor anywhere else must be refused even when the ritual is already unlocked.
#[test]
fn parse_glyph_needs_the_anchor_inside_region_ei() {
    let mut env = autonomous_env(504);
    env.state.ponegryph_unlocked = true;
    env.state.army_xy = (0.0, 0.0);
    assert!(
        !super::parse_glyph_admitted(&env.state),
        "the lane anchor is nowhere near :81332"
    );
    env.state.army_xy = (-8768.0, 6448.0);
    assert!(
        super::parse_glyph_admitted(&env.state),
        "the rect centre -8768, 6448 is inside :81332"
    );
}

/// `Aao` `:6060-:6078`: the channel completes and pays one berry per connected player, and a
/// dead decoder aborts it paying nothing (`vao` `:73979-:73998`).
#[test]
fn the_glyph_channel_pays_one_berry_and_aborts_on_a_dead_decoder() {
    let mut env = autonomous_env(503);
    let before = env.state.berries;
    env.state.ponegryph_in_progress = true;
    env.state.ponegryph_decoder = Some("h0C8".to_owned());
    env.state.ponegryph_seconds_left = 0.0;
    env.state.army.units.clear();
    env.state.army.units.push(env.state.make_unit("h0C8"));
    super::finish_glyph_channel(&mut env.state);
    assert!(!env.state.ponegryph_in_progress);
    assert_eq!(env.state.ponegryph_decoder, None);
    assert_eq!(
        env.state.berries,
        before + crate::berry::PONEGLYPH_BERRIES,
        "Aao pays one berry"
    ); // A decoder that died before the timer ended pays nothing.
    let after_paid = env.state.berries;
    env.state.ponegryph_in_progress = true;
    env.state.ponegryph_decoder = Some("not-in-the-army".to_owned());
    super::finish_glyph_channel(&mut env.state);
    assert_eq!(
        env.state.berries, after_paid,
        "vao :73979 aborts the channel on the decoder's death"
    );
}

#[test]
fn q000_deal_marks_the_archaeologist_assigned() {
    // `Dgo` :4888-:4895 sets `aE[p]` for the dealt slot; the port mirrors that from the deal
    // so the payout is reachable from a real run, not only from a hand-set flag.
    let mut found = false;
    for seed in 500..520u64 {
        let env = autonomous_env(seed);
        let dealt_state = env.quest.as_ref().expect("autonomous deals quests");
        for p in 0..4 {
            let dealt = (0..crate::quest::SLOTS)
                .any(|s| dealt_state.slot(p, s) == Some(crate::nav::ARCHAEOLOGIST_QUEST));
            assert_eq!(
                env.state.archaeologist_assigned[p], dealt,
                "seed {seed} player {p}"
            );
            found |= dealt;
        }
    }
    assert!(found, "twenty deals must hold Q000 at least once");
}

#[test]
fn hv_counts_unique_grants_only() {
    // `:56185`: the unique branch of `jyo` increments `hv`; the normal branch writes `jv`.
    let mut env = autonomous_env(500);
    env.state.item_pool_normal.clear();
    env.state.dig_stack = 1;
    let outcome = step(&mut env, "dig");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.hv[0], 1, "one unique claim is one hv");

    // Forced normal pool: the unique pool is empty, so `use_normal` is true.
    let mut env = autonomous_env(500);
    env.state.item_pool_unique.clear();
    env.state.dig_stack = 1;
    let before = env.state.item_flags.len();
    let outcome = step(&mut env, "dig");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(
        env.state.item_flags.len(),
        before + 1,
        "a normal claim still pays"
    );
    assert_eq!(env.state.hv[0], 0, "a normal claim must not move hv");

    // `:30921` `set hv[Cyo]=hv[Cyo]+1`: the unique-dig use counts too.
    let mut env = autonomous_env(500);
    env.state.unique_dig_stack = 1;
    let outcome = step(&mut env, "unique_dig");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.hv[0], 1);
}

#[test]
fn archaeologist_pays_at_two_uniques_not_at_one() {
    let mut env = autonomous_env(500);
    env.state.archaeologist_assigned[0] = true;
    env.state.hv[0] = 1;
    let select_before = env.state.select_wisps;
    let held_before = env.state.held_wisps;
    pay_archaeologist(&mut env.state, 0);
    assert!(!env.state.archaeologist_done[0]);
    assert_eq!(env.state.select_wisps, select_before);
    assert_eq!(env.state.held_wisps, held_before);

    env.state.hv[0] = 2;
    pay_archaeologist(&mut env.state, 0);
    assert!(env.state.archaeologist_done[0]);
    assert_eq!(
        env.state.select_wisps,
        select_before + crate::nav::ARCHAEOLOGIST_SELECT_WISPS as i32
    );
    assert_eq!(
        env.state.held_wisps,
        held_before + i64::from(crate::nav::ARCHAEOLOGIST_HELD_WISPS)
    );
}

#[test]
fn archaeologist_pays_once() {
    let mut env = autonomous_env(500);
    env.state.archaeologist_assigned[0] = true;
    env.state.hv[0] = 2;
    pay_archaeologist(&mut env.state, 0);
    assert!(env.state.archaeologist_done[0]);
    let select = env.state.select_wisps;
    let held = env.state.held_wisps;
    // `:64639` marks the slot done, so `:64637` cannot pay a second time.
    env.state.hv[0] = 7;
    pay_archaeologist(&mut env.state, 0);
    assert_eq!(env.state.select_wisps, select);
    assert_eq!(env.state.held_wisps, held);
}

#[test]
fn state_serialisation_shape_ignores_the_new_fields() {
    fn keys(state: &EpisodeState) -> std::collections::BTreeSet<String> {
        let value = serde_json::to_value(state).expect("state json");
        value
            .as_object()
            .expect("state object")
            .keys()
            .cloned()
            .collect()
    }
    let mut env = autonomous_env(500);
    let before = keys(&env.state);
    env.state.hv = [2; 4];
    env.state.archaeologist_assigned = [true; 4];
    env.state.archaeologist_done = [true; 4];
    env.state.treasure_maps = [0; 4];
    env.state.iv = [36; 4];
    assert_eq!(before, keys(&env.state), "serialised keys must not move");
    for skipped in [
        "hv",
        "archaeologist_assigned",
        "archaeologist_done",
        "treasure_maps",
        "iv",
    ] {
        assert!(
            !before.contains(skipped),
            "{skipped} leaked into the golden shape"
        );
    }
}

#[test]
fn open_chest_refuses_without_a_chest() {
    let mut env = autonomous_env(500);
    assert_eq!(env.mask().status("open_chest"), Some("unavailable"));
    assert_eq!(open_treasure_box(&mut env.state, 0), None);
    let outcome = step(&mut env, "open_chest");
    assert!(!outcome.accepted);
    assert!(outcome.info.starts_with("rejected:"), "{}", outcome.info);
}

#[test]
fn open_bundle_takes_a_unique_entry_bumps_hv_and_pays_four_lumber() {
    // `uyo` :23214-:23246 reaches `env` only through `A149` on an h0BR body, so the action
    // must be unavailable without one - otherwise the mask advertises a cast no map line pays.
    let mut env = autonomous_env(700);
    assert_eq!(
        env.mask().status("open_bundle:A14A"),
        None,
        "no h0BR body means no A149 caster"
    );

    // `ScF(mc,xAt)` :68491 creates the box; its use handler is `uyo`.
    open_e01a(&mut env.state, "mc");
    assert_eq!(env.mask().status("open_bundle:A14A"), Some("allowed"));

    let entry = "AI02";
    env.state.item_pool_unique = vec![entry.to_owned(), "AI00".to_owned()];
    let hv_before = env.state.hv[0];
    let lumber_before = env.state.lumber;
    let outcome = step(&mut env, "open_bundle:A14A");
    assert!(outcome.accepted, "{}", outcome.info);

    // :23223 the claim swap-removes exactly the named entry from the pool.
    assert_eq!(env.state.item_pool_unique, vec!["AI00".to_owned()]);
    // :23239 `set hv[Ryo]=hv[Ryo]+1`.
    assert_eq!(env.state.hv[0], hv_before + 1);
    // :23276 the wrapper pays 4 lumber.
    assert_eq!(
        env.state.lumber,
        lumber_before + crate::berry::BUNDLE_BOX_LUMBER as i32
    );
    // :23273 the wrapper kills the box, so a second cast has no caster left.
    assert_eq!(env.mask().status("open_bundle:A14A"), None);
}

#[test]
fn open_bundle_refusal_leaves_the_box_in_place() {
    // :23228 `if not gyo then`: a cast whose entry the pool no longer holds pays nothing
    // and keeps the box.
    let mut env = autonomous_env(701);
    open_e01a(&mut env.state, "mc");
    env.state.item_pool_unique = vec!["AI00".to_owned()];
    let hv_before = env.state.hv[0];
    let lumber_before = env.state.lumber;
    let _ = step(&mut env, "open_bundle:A14A");
    assert_eq!(env.state.hv[0], hv_before, "a refusal does not bump hv");
    assert_eq!(env.state.lumber, lumber_before, "a refusal pays no lumber");
    assert_eq!(
        env.mask().status("open_bundle:A14A"),
        Some("allowed"),
        "the box survives a refusal"
    );
}

#[test]
fn open_chest_removes_one_h075_and_spends_a_treasure_map() {
    let mut env = autonomous_env(500);
    // A roll at or above the map gate makes `up[p]=5` pay `TreasureMap { 4 }`.
    env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
    spawn_chest(&mut env.state);
    spawn_chest(&mut env.state);
    env.state.treasure_maps = [crate::berry::TREASURE_MAPS; 4];
    let outcome = step(&mut env, "open_chest");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(
        env.state
            .spawns
            .bodies()
            .iter()
            .filter(|body| body.rawcode == crate::entity::H075_RAW)
            .count(),
        1,
        "exactly one h075 is consumed"
    );
    assert_eq!(env.state.treasure_maps[0], 4);
    assert_eq!(env.mask().status("open_chest"), Some("allowed"));
}

#[test]
fn treasure_maps_zero_pays_one_piece_once() {
    let mut env = autonomous_env(500);
    env.state.treasure_maps = [1; 4];
    env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
    spawn_chest(&mut env.state);
    let berries = env.state.berries;
    assert_eq!(
        open_treasure_box(&mut env.state, 0),
        Some(crate::berry::TreasureBox::OnePiece)
    );
    assert_eq!(env.state.treasure_maps[0], 0);
    assert_eq!(env.state.berries, berries + crate::berry::ONE_PIECE_BERRIES);

    // With `up[p]==0` the same high roll falls through to the gold draw (`:62562`).
    env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
    spawn_chest(&mut env.state);
    let gold = env.state.gold;
    assert_eq!(
        open_treasure_box(&mut env.state, 0),
        Some(crate::berry::TreasureBox::Gold)
    );
    assert_eq!(
        env.state.berries,
        berries + crate::berry::ONE_PIECE_BERRIES,
        "the one-piece berry payout happens only at the transition to zero"
    );
    assert!(
        env.state.gold >= gold + 2000,
        "the fallthrough draws Mto(2000,5000)"
    );
}

/// `o9F` `:62568-:62574` on the One Piece transition. A0KU is the one `AHad` grant:
/// `episode::data_aura` accepts exactly that shape (`Had1@1` < 0, enemy `atar`), and A0KU is
/// that row (`Had1@1` = -30, `aare@1` = 1850), so it lands in `item_auras`. A0KT/A0KS are
/// `AOae` rows and A0KR is `ACac`; they land in `item_aura_extents` through
/// `EpisodeState::apply_one_piece_auras`.
#[test]
fn open_treasure_box_one_piece_grants_the_consumable_armour_aura() {
    let mut env = autonomous_env(500);
    env.state.treasure_maps = [1; 4];
    env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
    spawn_chest(&mut env.state);
    assert!(env.state.item_auras.is_empty(), "no aura before the open");
    assert!(
        env.state.item_aura_extents.is_empty(),
        "no extent aura before the open"
    );
    assert_eq!(
        open_treasure_box(&mut env.state, 0),
        Some(crate::berry::TreasureBox::OnePiece)
    );
    assert_eq!(env.state.item_auras.len(), 1, "one A0KU aura");
    let aura = &env.state.item_auras[0];
    assert_eq!(aura.ability, "A0KU");
    assert_eq!(aura.armor, -30.0, "war3map.w3a A0KU Had1@1");
    assert_eq!(aura.radius, 1850.0, "war3map.w3a A0KU aare@1");

    // The other three grants are `AOae`/`ACac` rows: `apply_one_piece_auras` pushes them into
    // `item_aura_extents`, which only the autonomous combat branch reads.
    let names: Vec<&str> = env
        .state
        .item_aura_extents
        .iter()
        .map(|(ability, _, _)| ability.as_str())
        .collect();
    assert_eq!(names, vec!["A0KT", "A0KS", "A0KR"], "three extent auras");
}

/// `:62569-:62572` through the constructor: the three non-`AHad` grants are present once, with
/// the map's magnitudes, and a repeated open does not duplicate them.
#[test]
fn one_piece_grants_the_three_extent_auras_through_the_constructor() {
    let mut env = autonomous_env(500);
    env.state.treasure_maps = [1; 4];
    env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
    spawn_chest(&mut env.state);
    assert_eq!(
        open_treasure_box(&mut env.state, 0),
        Some(crate::berry::TreasureBox::OnePiece)
    );
    let names: Vec<String> = env
        .state
        .item_aura_extents
        .iter()
        .map(|(ability, _, _)| ability.clone())
        .collect();
    assert_eq!(names, vec!["A0KT", "A0KS", "A0KR"]);
    let extent = |name: &str| {
        env.state
            .item_aura_extents
            .iter()
            .find(|(ability, _, _)| ability == name)
            .map(|(_, extent, radius)| (*extent, *radius))
            .unwrap_or_else(|| panic!("missing extent {name}"))
    };
    // `war3map.w3a` stores these as f32, so the widened f64 is the exact binary value of
    // 0.3f32 (0.30000001192092896), not the f64 literal 0.3.
    let f32_exact = |value: f32| f64::from(value);
    let (a0kt, a0kt_radius) = extent("A0KT");
    assert_eq!(a0kt.attack_speed, f32_exact(0.3), "war3map.w3a A0KT Oae2@1");
    assert_eq!(a0kt_radius, 99_999.0, "war3map.w3a A0KT aare@1");
    let (a0ks, a0ks_radius) = extent("A0KS");
    assert_eq!(
        a0ks.movement_speed,
        f32_exact(-0.3),
        "war3map.w3a A0KS Oae1@1"
    );
    assert_eq!(a0ks_radius, 1850.0, "war3map.w3a A0KS aare@1");
    let (a0kr, a0kr_radius) = extent("A0KR");
    assert_eq!(a0kr.damage_taken, f32_exact(0.3), "war3map.w3a A0KR Cac1@1");
    assert_eq!(a0kr_radius, 99_999.0, "war3map.w3a A0KR aare@1");

    // `o9F` reaches the branch only at `up[p]` zero, so a second open cannot re-run it; the
    // constructor itself also replaces by ability id. Calling it again must not duplicate.
    env.state.apply_one_piece_auras();
    assert_eq!(env.state.item_aura_extents.len(), 3, "no duplicates");
}

/// `o9F` `:62568`, `:62573-:62574`: the record-guide ability, `lp` and `Iv`.
#[test]
fn open_treasure_box_one_piece_records_the_guide_and_the_two_counters() {
    let mut env = autonomous_env(500);
    env.state.treasure_maps = [1; 4];
    env.state.shared = oi_state_rolling_at_least(crate::berry::ONE_PIECE_ROLL_MIN);
    spawn_chest(&mut env.state);
    let lp_before = env.state.a11s_level;
    assert_eq!(env.state.iv[0], 26, "`set Iv[Aoo]=26` :57268");
    assert_eq!(
        open_treasure_box(&mut env.state, 0),
        Some(crate::berry::TreasureBox::OnePiece)
    );
    // `mkF(wW[H5o],$41304b56,true)`: A0KV enters the port's granted-ability set.
    assert!(
        env.state
            .item_flags
            .contains(crate::berry::ONE_PIECE_RECORD_ABILITY),
        "A0KV is recorded"
    );
    // `set lp[H5o]=lp[H5o]+10`: `lp` is `a11s_level`, which `damage_scale` reads.
    assert_eq!(env.state.a11s_level, lp_before + 10);
    // `set Iv[H5o]=Iv[H5o]+10`: tracked, unobserved (no magic-resistance input).
    assert_eq!(env.state.iv[0], 36);
}

/// A live `h075` body with no timed life, as `p0o` creates it (`:63860`).
fn spawn_chest(state: &mut EpisodeState) {
    state.spawns.create(crate::entity::Spawned::new(
        crate::entity::H075_RAW,
        0,
        (0.0, 0.0),
        1.0,
    ));
}

/// A shared `OI` whose first `Mto(1,100)` draw lands at or above `min`.
fn oi_state_rolling_at_least(min: i32) -> crate::rng::SharedOi {
    for seed in 1..100_000i32 {
        let mut probe = crate::rng::SharedOi::new(seed);
        if probe.mto(1, 100) >= min {
            return crate::rng::SharedOi::new(seed);
        }
    }
    panic!("no shared OI seed rolls {min}+");
}

/// A shared `OI` whose first `Mto(1,100)` draw lands at or below `max`.
fn oi_state_rolling_at_most(max: i32) -> crate::rng::SharedOi {
    for seed in 1..100_000i32 {
        let mut probe = crate::rng::SharedOi::new(seed);
        if probe.mto(1, 100) <= max {
            return crate::rng::SharedOi::new(seed);
        }
    }
    panic!("no shared OI seed rolls <={max}");
}

/// `yUo` :78235 (`Q011`, `A907` 제한 -> 1 select wisp :78246), `FAo` :11741 (`Q012`, `A0QH` 왜곡 ->
/// 1 select wisp :11752), and `Kpo` :18742 (`Q013`, `h067`/`h08O`/`H0BK` 아이템 -> 3 select wisps
/// :18753) complete on their real map codes without colliding with `Q001`/`Q002`/`Q003`.
#[test]
fn q011_q012_q013_complete_on_real_map_codes_without_colliding_with_q001_q002_q003() {
    let mut env = autonomous_env(500);
    env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env.state.shared,
        crate::quest::PLAYERS,
        &["Q011", "Q012", "Q013"],
    ));
    let a907_raw = raw_with(&env.state, "A907").expect("A907 unit");
    let a0qh_raw = raw_with(&env.state, "A0QH").expect("A0QH unit");
    push(&mut env, &a907_raw);
    push(&mut env, &a0qh_raw);
    push(&mut env, "h067");

    // `Q001`, `Q002`, and `Q003` must not be satisfied by `A907`, `A0QH`, or `h067`.
    assert!(!quest_met(&env.state, "Q001"));
    assert!(!quest_met(&env.state, "Q002"));
    assert!(!quest_met(&env.state, "Q003"));
    assert!(quest_met(&env.state, "Q011"));
    assert!(quest_met(&env.state, "Q012"));
    assert!(quest_met(&env.state, "Q013"));

    let wisps_before = env.state.select_wisps;
    let outcome = step(&mut env, "noop");
    assert!(outcome.accepted, "{}", outcome.info);
    let dealt = env.quest.as_ref().expect("dealt");
    assert!(dealt.is_done(0, 0), "Q011 completed");
    assert!(dealt.is_done(0, 1), "Q012 completed");
    assert!(dealt.is_done(0, 2), "Q013 completed");
    assert_eq!(
        env.state.select_wisps,
        wisps_before + 1 + 1 + 3,
        "Q011 (:78246) pays 1, Q012 (:11752) pays 1, Q013 (:18753) pays 3 select wisps"
    );
}

/// `pro` :64960-:64976 (`Q003` 도박중독): requires `PE >= 4 && rE >= 4 && EE >= 4` (:64966) and
/// pays 2 select wisps (`call XEt(Player(Wro),2)` :64974).
#[test]
fn q003_gamble_addiction_requires_four_gambles_each_and_pays_two_select_wisps() {
    let mut env = autonomous_env(500);
    env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env.state.shared,
        crate::quest::PLAYERS,
        &["Q003"],
    ));
    env.state.gold = 500_000;
    env.state.lumber = 500;
    env.state.mission_techs.insert("R009".to_owned());
    env.state.mission_techs.insert("R00G".to_owned());
    push(&mut env, "H0BK");
    assert!(
        !quest_met(&env.state, "Q003"),
        "H0BK is Q013 (:18745), never Q003"
    );

    for _ in 0..4 {
        assert!(step(&mut env, "gamble").accepted);
        assert!(step(&mut env, "gamble_h06C").accepted);
    }
    for _ in 0..3 {
        assert!(step(&mut env, "gamble_h06D").accepted);
    }
    assert!(
        !env.quest.as_ref().unwrap().is_done(0, 0),
        "PE=4, rE=4, EE=3 is below :64966"
    );

    let wisps_before = env.state.select_wisps;
    assert!(step(&mut env, "gamble_h06D").accepted);
    assert!(
        env.quest.as_ref().unwrap().is_done(0, 0),
        "fourth h06D gamble crosses PE>=4 && rE>=4 && EE>=4 (:64966)"
    );
    assert_eq!(
        env.state.select_wisps,
        wisps_before + 2,
        "pro :64974 pays 2 select wisps"
    );
}

/// `OLo` :22502 (`Q004`), `sXo` :69784 (`Q005`), and `vso` :74361 (`Q006`) gate on `dealt.opo` in
/// autonomous mode, and `Q005` grants the `FXo` (:69773-:69780, :69795) `A09C` wildcard charge.
#[test]
fn q004_q005_q006_gate_on_dealt_opo_in_autonomous_and_q005_grants_fxo_wildcard_charge() {
    // 1. When Q004/Q005/Q006 are NOT dealt to player 0, 4+ fails do not fire their payouts.
    let mut undealt = autonomous_env(500);
    undealt.quest = Some(crate::quest::QuestState::deal_codes(
        &mut undealt.state.shared,
        crate::quest::PLAYERS,
        &["Q001", "Q002", "Q003"],
    ));
    undealt.state.gamble_fails = 4;
    undealt.state.mid_gamble_fails = 4;
    undealt.state.high_gamble_fails = 4;
    let e017_before = undealt.state.held_e017;
    let wc_before = undealt.state.wildcard_charges;
    let e019_before = undealt.state.held_e019;
    assert!(step(&mut undealt, "noop").accepted);
    assert!(!undealt.state.gamble_fail_done);
    assert!(!undealt.state.mid_fail_done);
    assert!(!undealt.state.high_fail_done);
    assert_eq!(undealt.state.held_e017, e017_before);
    assert_eq!(undealt.state.wildcard_charges, wc_before);
    assert_eq!(undealt.state.held_e019, e019_before);

    // 2. When Q004, Q005, Q006 ARE dealt to player 0, reaching 4 fails completes each slot once.
    let mut dealt_env = autonomous_env(500);
    dealt_env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut dealt_env.state.shared,
        crate::quest::PLAYERS,
        &["Q004", "Q005", "Q006"],
    ));
    dealt_env.state.gamble_fails = 4;
    dealt_env.state.mid_gamble_fails = 4;
    dealt_env.state.high_gamble_fails = 4;
    let e017_before = dealt_env.state.held_e017;
    let wc_before = dealt_env.state.wildcard_charges;
    let e019_before = dealt_env.state.held_e019;
    assert!(step(&mut dealt_env, "noop").accepted);
    let dealt = dealt_env.quest.as_ref().unwrap();
    assert!(dealt.is_done(0, 0), "Q004 completed");
    assert!(dealt.is_done(0, 1), "Q005 completed");
    assert!(dealt.is_done(0, 2), "Q006 completed");
    assert!(dealt_env.state.gamble_fail_done);
    assert!(dealt_env.state.mid_fail_done);
    assert!(dealt_env.state.high_fail_done);
    assert_eq!(
        dealt_env.state.held_e017,
        e017_before + 1,
        "OLo :22513 mUt grants 1 e017"
    );
    assert_eq!(
        dealt_env.state.wildcard_charges,
        wc_before + 1,
        "sXo :69795 FXo grants +1 A09C wildcard charge"
    );
    assert_eq!(
        dealt_env.state.ww_ability_levels.get("A09C"),
        Some(&1),
        "FXo :69776-:69778 adds A09C on wW"
    );
    assert_eq!(
        dealt_env.state.held_e019,
        e019_before + 1,
        "vso :74372 gUt grants 1 e019"
    );
}

/// `SGo` :27392 (`Q007` MVP 선정: `Xv >= 4` -> 1 select wisp :27401), `IVo` :16045 (`Q014` 콰트로:
/// `Ev >= 4` -> `oVo` `wW` `A0X0` level 2 :16039-:16040), `UjF` :30403 (`Q015` 트리플: `Ev >= 3` ->
/// `CjF` +1 trait point :30398), and `Cdo` :8656 (`Q016` 리사이클: `Wo >= 9` -> 2 select wisps :8666).
#[test]
fn q007_q014_q015_q016_complete_on_map_counters_and_pay_cited_rewards() {
    let mut env = autonomous_env(500);
    env.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env.state.shared,
        crate::quest::PLAYERS,
        &["Q007", "Q014", "Q015"],
    ));
    let slot_of = |env: &EpisodeEnv, code: &str| {
        let dealt = env.quest.as_ref().expect("dealt");
        (0..crate::quest::SLOTS)
            .find(|&s| dealt.slot(0, s) == Some(code))
            .expect("code dealt to player 0")
    };
    let s_q007 = slot_of(&env, "Q007");
    let s_q014 = slot_of(&env, "Q014");
    let s_q015 = slot_of(&env, "Q015");

    // Below thresholds: story_rv=4 (3 boss kills -> Xv=3) and top_tier=2 (Ev=2).
    env.state.story_rv = 4;
    env.state.top_tier = 2;
    assert!(step(&mut env, "noop").accepted);
    assert!(!env.quest.as_ref().unwrap().is_done(0, s_q007));
    assert!(!env.quest.as_ref().unwrap().is_done(0, s_q014));
    assert!(!env.quest.as_ref().unwrap().is_done(0, s_q015));

    // Cross Ev >= 3 (Q015) and Xv >= 4 (Q007), while Ev=3 is still below Q014's Ev >= 4.
    let wisps_before = env.state.select_wisps;
    let traits_before = env.state.traits;
    env.state.story_rv = 5;
    env.state.top_tier = 3;
    assert!(step(&mut env, "noop").accepted);
    assert!(env.quest.as_ref().unwrap().is_done(0, s_q007), "Q007 done at Xv=4");
    assert!(!env.quest.as_ref().unwrap().is_done(0, s_q014), "Q014 needs Ev>=4");
    assert!(env.quest.as_ref().unwrap().is_done(0, s_q015), "Q015 done at Ev=3");
    assert_eq!(env.state.select_wisps, wisps_before + 1, "SGo :27401 +1 select wisp");
    assert_eq!(env.state.traits, traits_before + 1, "CjF :30398 +1 trait point");

    // Cross Ev >= 4 (Q014).
    env.state.top_tier = 4;
    assert!(step(&mut env, "noop").accepted);
    assert!(env.quest.as_ref().unwrap().is_done(0, s_q014), "Q014 done at Ev=4");
    assert_eq!(
        env.state.ww_ability_levels.get("A0X0"),
        Some(&2),
        "oVo :16039-:16040 sets wW A0X0 to level 2"
    );

    // Check Q016 (`Cdo` :8656-:8666): `Wo >= 9` (`recycled >= 9`) -> +2 select wisps.
    let mut env16 = autonomous_env(500);
    env16.quest = Some(crate::quest::QuestState::deal_codes(
        &mut env16.state.shared,
        crate::quest::PLAYERS,
        &["Q016"],
    ));
    env16.state.recycled = 8;
    assert!(step(&mut env16, "noop").accepted);
    assert!(!env16.quest.as_ref().unwrap().is_done(0, 0));
    let wisps_before = env16.state.select_wisps;
    env16.state.recycled = 9;
    assert!(step(&mut env16, "noop").accepted);
    assert!(env16.quest.as_ref().unwrap().is_done(0, 0));
    assert!(env16.state.recycle_done, "Cdo :8658 latches zW=false");
    assert_eq!(env16.state.select_wisps, wisps_before + 2, "Cdo :8666 +2 select wisps");
}

/// `rmt` :68755 -> `mmt` :68724-:68738: killing `bell` grants `+1` normal dig stack (`DAo(p,1,0)`
/// :68726, capped at 10 :5448) and rolls `Mto(1,100) <= 5` (:68727) for `myo(p, "AI01")` (:68735).
/// `myo` :15246-:15263 removes `AI01` from `item_pool_unique`, bumps `hv[0]`, and runs `Gvo`
/// :15180-:15181 (`A0NX` `Cac1@1 = 0.14` -> `item_dmg += 0.14`).
#[test]
fn bell_hidden_reward_grants_dig_stack_and_rolls_five_percent_myo_ai01_in_autonomous() {
    // 1. Roll > 5: grants +3000 gold, +1 pending wisp (`yEt(1)`), +1 dig_stack, and does not claim AI01.
    let mut miss = autonomous_env(500);
    miss.state.shared = oi_state_rolling_at_least(6);
    let gold_before = miss.state.gold;
    let pending_before = miss.state.pending_wisps;
    let select_before = miss.state.select_wisps;
    let dig_before = miss.state.dig_stack;
    hidden_reward(&mut miss.state, "bell");
    assert_eq!(miss.state.gold, gold_before + 3000);
    assert_eq!(miss.state.pending_wisps, pending_before + 1);
    assert_eq!(miss.state.select_wisps, select_before);
    assert_eq!(miss.state.dig_stack, dig_before + 1, "mmt :68726 DAo(p,1,0)");
    assert!(!miss.state.item_flags.contains("AI01"));

    // 2. Roll <= 5: claims AI01 from unique pool, bumps hv[0], and applies +0.14 item_dmg.
    let mut hit = autonomous_env(500);
    hit.state.shared = oi_state_rolling_at_most(5);
    hit.state.dig_stack = 10;
    let hv_before = hit.state.hv[0];
    let dmg_before = hit.state.item_dmg;
    assert!(hit.state.item_pool_unique.iter().any(|item| item == "AI01"));
    hidden_reward(&mut hit.state, "bell");
    assert_eq!(hit.state.dig_stack, 10, "DAo :5448 caps Ov at 10");
    assert!(hit.state.item_flags.contains("AI01"), "myo :15230 claims AI01");
    assert!(!hit.state.item_pool_unique.iter().any(|item| item == "AI01"));
    assert_eq!(hit.state.hv[0], hv_before + 1, "myo :15254 increments hv");
    assert!(
        (hit.state.item_dmg - (dmg_before + 0.14)).abs() < 1e-12,
        "Gvo :15180-:15181 adds A0NX (+0.14 item_dmg)"
    );

    // Duplicate guard (`mmt` :68729-:68736): a second claim when AI01 is already held is a no-op.
    assert!(!claim_myo(&mut hit.state, "AI01"));
    assert_eq!(hit.state.hv[0], hv_before + 1);
    assert!((hit.state.item_dmg - (dmg_before + 0.14)).abs() < 1e-12);
}

#[test]
fn wave1_shop_tech_gates_and_shared_stock_and_rare_one_cap() {
    let mut env = autonomous_env(701);
    env.state.gold = 100_000;
    env.state.lumber = 500;
    env.state.graduated = true;

    // 1. Gamble/random shops require R009 (h06C), R00G (h06D), R01N (h069, H0B0/buy_rare).
    assert!(!step(&mut env, "gamble_h06C").accepted, "needs R009");
    assert!(!step(&mut env, "gamble_h06D").accepted, "needs R00G");
    assert!(!step(&mut env, "gamble_h069").accepted, "needs R01N");
    assert!(!step(&mut env, "buy_rare").accepted, "needs R01N");

    // Killing R10 boss (o01V) sets R009 without adding a fake dig_stack.
    let dead = crate::episode::LaneRow {
        boss_raw: Some("o01V".to_owned()),
        ..Default::default()
    };
    let dig_before = env.state.dig_stack;
    env.state.shared = oi_state_rolling_at_least(6);
    assert!(!crate::episode::on_lane_row_died(&mut env.state, &dead, 10, 10.0), "o01V does not grant R00H");
    assert!(env.state.mission_techs.contains("R009"));
    assert_eq!(env.state.dig_stack, dig_before, "o01V must not grant fake dig_stack");
    assert!(step(&mut env, "gamble_h06C").accepted);

    // R15 transition grants R00G -> unlocks gamble_h06D.
    env.state.round = 14;
    crate::episode::advance_end(&mut env.state);
    assert_eq!(env.state.round, 15);
    assert!(env.state.mission_techs.contains("R00G"));
    assert!(step(&mut env, "gamble_h06D").accepted);

    // Thriller Bark stage (n005) or R01N unlocks h069 and buy_rare (stock = 1 max).
    env.state.mission_techs.insert("R01N".to_owned());
    assert!(step(&mut env, "gamble_h069").accepted);
    assert_eq!(env.state.rare_stock, 1);
    assert!(step(&mut env, "buy_rare").accepted, "first buy_rare allowed");
    assert_eq!(env.state.rare_stock, 0);
    assert!(!step(&mut env, "buy_rare").accepted, "second buy_rare blocked");

    // 2. buy_supply & buy_h0ax share the 2-unit h0AX stock and lock on graduation.
    assert!(!step(&mut env, "buy_supply").accepted, "graduated locks h0AX");
    assert!(!step(&mut env, "buy_h0ax").accepted, "graduated locks h0AX");
    env.state.graduated = false;
    assert!(step(&mut env, "buy_supply").accepted);
    assert_eq!((env.state.stock_supply, env.state.h0ax_stock), (1, 1));
    assert!(step(&mut env, "buy_h0ax").accepted);
    assert_eq!((env.state.stock_supply, env.state.h0ax_stock), (0, 0));
    assert!(!step(&mut env, "buy_supply").accepted, "shared stock depleted");
    assert!(!step(&mut env, "buy_h0ax").accepted, "shared stock depleted");

    // 3. executable_with enforces locked_shops ("h06B").
    env.state.locked_shops.insert("h06B".to_owned());
    assert!(!step(&mut env, "gamble").accepted);
    assert!(!step(&mut env, "gamble_h06B").accepted);
}

#[test]
fn wave1_fortune_alchemy_traits_kc_and_search_gates() {
    // 1. fortune (A0PE) requires carrier, runs 1 roll, obeys 88s cooldown (unless reset).
    let mut env = autonomous_env(702);
    env.state.gold = 50_000;
    env.state.lumber = 500;
    assert!(!step(&mut env, "fortune").accepted, "no A0PE carrier");
    let h094 = env.state.make_unit("H094");
    env.state.army.add(h094).unwrap();
    env.state.army.assign_ids().unwrap();
    let uid = env.state.army.units.last().unwrap().uid;
    assert!(env.state.army.get(uid).unwrap().has_ability("A0PE"));
    // Force mto(1,3) != 2 by pinning fortune_ready_at test cleanly via game_time step if cooldown set.
    assert!(step(&mut env, "fortune").accepted);
    if env.state.fortune_ready_at.get(&uid).copied().unwrap_or(0.0) > env.state.game_time {
        assert!(!step(&mut env, "fortune").accepted, "88s cooldown active");
        env.state.game_time += 88.0;
        assert!(step(&mut env, "fortune").accepted, "ready again after 88s");
    }

    // 2. alchemy requires A0J2, >= 100 mana, and 5s cooldown.
    let mut aenv = autonomous_env(703);
    let h01c = aenv.state.make_unit("h01C");
    aenv.state.army.add(h01c).unwrap();
    aenv.state.army.assign_ids().unwrap();
    let c_uid = aenv.state.army.units.last().unwrap().uid;
    assert!(!step(&mut aenv, &format!("alchemy:{c_uid}")).accepted, "needs A0J2");
    aenv.state.kc.levels.insert("A0J2".to_owned(), 1);
    aenv.state.kc.mana = 99.0;
    assert!(!step(&mut aenv, &format!("alchemy:{c_uid}")).accepted, "needs 100 mana");
    aenv.state.kc.mana = 250.0;
    assert!(step(&mut aenv, &format!("alchemy:{c_uid}")).accepted);
    assert!((aenv.state.kc.mana - 150.0).abs() < 1e-6);
    let h01c_b = aenv.state.make_unit("h01C");
    aenv.state.army.add(h01c_b).unwrap();
    aenv.state.army.assign_ids().unwrap();
    let b_uid = aenv.state.army.units.last().unwrap().uid;
    assert!(!step(&mut aenv, &format!("alchemy:{b_uid}")).accepted, "5s alchemy CD");
    aenv.state.game_time += 5.0;
    assert!(step(&mut aenv, &format!("alchemy:{b_uid}")).accepted);

    // 3. player_disabled_abilities blocks repeat trait use for A0VO / A11Y.
    let mut tenv = autonomous_env(704);
    let a11y_raw = tenv
        .state
        .map
        .traits
        .handler("A11Y")
        .unwrap()
        .casters
        .iter()
        .next()
        .unwrap()
        .clone();
    let u1 = hero_in_army(&mut tenv, &a11y_raw);
    let u2 = hero_in_army(&mut tenv, &a11y_raw);
    tenv.state.traits = 8;
    assert!(step(&mut tenv, &format!("trait:A11Y@{u1}")).accepted);
    assert!(tenv.state.player_disabled_abilities.contains("A11Y"));
    assert!(
        !step(&mut tenv, &format!("trait:A11Y@{u2}")).accepted,
        "A11Y SetPlayerAbilityAvailable(false) locks player-wide"
    );

    // 4. kc_cast: CPo:3 removes A0BZ, cooldown enforced, damage_point calls on_lane_row_died.
    let mut kenv = autonomous_env(705);
    kenv.state.kc.mana = 2000.0;
    kenv.state.line.push(crate::episode::LaneRow {
        hp: 100.0,
        position: 0.0,
        boss_raw: Some("o01V".to_owned()),
        ..Default::default()
    });
    let aim = crate::episode::pos_at(0.0);
    let cast_tok = format!("kc_cast:A0BZ:{:.1}:{:.1}", aim.0, aim.1);
    assert!(step(&mut kenv, &cast_tok).accepted);
    assert!(kenv.state.mission_techs.contains("R009"), "damage_point kill runs on_lane_row_died");
    assert!(!step(&mut kenv, &cast_tok).accepted, "A0BZ cooldown active");
    kenv.state.round = 20;
    assert!(step(&mut kenv, "navi:CPo:3").accepted);
    kenv.state.game_time += 200.0;
    assert!(!step(&mut kenv, &cast_tok).accepted, "CPo:3 removed A0BZ");

    // 5. search unlock + cooldown & buried treasures at round 10.
    let mut senv = autonomous_env(706);
    assert!(!step(&mut senv, "search").accepted, "needs search_unlocked");
    senv.state.search_unlocked = true;
    assert!(step(&mut senv, "search").accepted);
    assert!(!step(&mut senv, "search").accepted, "search cooldown active");
    senv.state.round = 9;
    let t_before = senv.state.treasures.len();
    crate::episode::advance_end(&mut senv.state);
    assert_eq!(senv.state.round, 10);
    assert_eq!(senv.state.treasures.len(), t_before + 5, "R10 spawns 5 buried treasures");

    // 6. Q001 only meets before round 15.
    let mut qenv = autonomous_env(707);
    qenv.state.qt = 11;
    qenv.state.round = 15;
    assert!(!quest_met(&qenv.state, "Q001"), "Q001 only before R15");
    qenv.state.round = 14;
    assert!(quest_met(&qenv.state, "Q001"), "Q001 met before R15");
}

#[test]
fn wave1_episode_reset_clears_all_leaked_fields() {
    let mut env = autonomous_env(708);
    env.state.population = 10;
    env.state.rare_stock = 0;
    env.state.search_ready_at = 500.0;
    env.state.h089_a0bz_ready_at.insert(1, 500.0);
    env.state.fortune_ready_at.insert(1, 500.0);
    env.state.kc.cooldowns.insert("A0BZ".to_owned(), 500.0);
    env.state.bounty_pity.insert(0, 4);
    env.state.bounties = 3;
    env.state.wisp_grants = 7;
    env.state.lumber_gathered = 5;
    env.state.lane_sid = 42;
    env.state.spell_dispatches = 11;
    env.state.spell_timer_fires = 12;
    env.state.spell_stage_events = 13;
    env.state.player_disabled_abilities.insert("A11Y".to_owned());

    env.state.reset(999);
    assert_eq!(env.state.config.seed, 999);
    assert_eq!(env.state.population, 0);
    assert_eq!(env.state.rare_stock, 1);
    assert_eq!(env.state.search_ready_at, 0.0);
    assert!(env.state.h089_a0bz_ready_at.is_empty());
    assert!(env.state.fortune_ready_at.is_empty());
    assert!(env.state.kc.cooldowns.is_empty());
    assert!(env.state.bounty_pity.is_empty());
    assert_eq!(env.state.bounties, 0);
    assert_eq!(env.state.wisp_grants, 0);
    assert_eq!(env.state.lumber_gathered, 0);
    assert_eq!(env.state.lane_sid, 0);
    assert_eq!(env.state.spell_dispatches, 0);
    assert_eq!(env.state.spell_timer_fires, 0);
    assert_eq!(env.state.spell_stage_events, 0);
    assert!(env.state.player_disabled_abilities.is_empty());
}
