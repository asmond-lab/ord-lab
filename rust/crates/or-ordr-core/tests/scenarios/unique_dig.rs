//! Requirement (2), 유니크 아이템 발굴 half: the `Uyo` use action.
//!
//! The map registers `Kdt(12,AG20..AG30)` at `:83311-:83321`; `AG20` (`$41473230`) is the
//! zero-stack sentinel (`:30904`), and every other level runs the same body (`:30910-:30931`):
//!
//! ```text
//! :30911 set Syo=pN[Cyo]              # per-player unique pool size
//! :30915 set Syo=Mto(0,Syo-1)         # shared-OI index draw
//! :30916 set Eyo=Vvo(Cyo,Syo,1)       # swap-remove the entry
//! :30918 call UnitRemoveAbility(wW[Cyo],LoadInteger(vN,1,Jv[Cyo]))
//! :30919 set Jv[Cyo]=Jv[Cyo]-1        # one stack spent
//! :30920 call UnitAddAbility(wW[Cyo],LoadInteger(vN,1,Jv[Cyo]))
//! :30921 set hv[Cyo]=hv[Cyo]+1        # use counter
//! ```
//!
//! The pool is `nN[]` `:85736-:85755` (ten raws) copied into `AN[player*500+i]` at `:72413`.
//!
//! The oracle has no action token for this rule yet, so `unique_dig` is a SIMULATOR CHOICE of name;
//! the gate stays byte-identical because the key is only inserted under `profile == "autonomous"`
//! and is always `unavailable` in the compat profile the golden layers pin.
use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};
use or_ordr_core::nav::{
    unique_dig_legal, unique_pool_take, UNIQUE_DIG_FAILURE, UNIQUE_DIG_STACK_MAX, UNIQUE_DIG_USES,
    UNIQUE_ITEM_POOL,
};

fn autonomous(seed: u64) -> EpisodeEnv {
    let config = EpisodeConfig {
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
        story_track: "cited-route".to_owned(),
        seed,
        ..EpisodeConfig::default()
    };
    let mut env = EpisodeEnv::new(config);
    env.reset(seed, Difficulty::Easy);
    env
}

fn compat(seed: u64) -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(seed));
    env.reset(seed, Difficulty::Easy);
    env
}

#[test]
fn the_unique_pool_is_the_ten_decoded_raws() {
    // `nN[]` :85736-:85755: exactly ten `set nN[kN]=` rows, each followed by `set kN=kN+1`.
    assert_eq!(
        UNIQUE_ITEM_POOL,
        ["AI00", "AI01", "AI02", "AI03", "AI16", "AI17", "AI18", "AI19", "AI20", "AI21"]
    );
    // `:85701` `call SaveInteger(vN,1,0,$41473230)` is level 0, the failure sentinel.
    assert_eq!(UNIQUE_DIG_FAILURE, "AG20");
    assert_eq!(UNIQUE_DIG_USES[0], UNIQUE_DIG_FAILURE);
    assert_eq!(UNIQUE_DIG_STACK_MAX, 10);
    // The live state starts with that same ten-entry pool (`pN == 10`).
    let env = autonomous(700);
    assert_eq!(env.state.item_pool_unique, UNIQUE_ITEM_POOL.to_vec());
}

#[test]
fn swap_remove_takes_from_the_tail_and_shrinks_the_pool() {
    // `Vvo` :15169-:15172 (`Dvo==1`): `set lvo=pN[yvo]-1` / `set avo=AN[yvo*$1f4+wvo]` /
    // `set AN[yvo*$1f4+wvo]=AN[yvo*$1f4+lvo]` / `set pN[yvo]=lvo`.
    let mut pool: Vec<String> = ["AI00", "AI01", "AI02"]
        .iter()
        .map(|raw| (*raw).to_owned())
        .collect();
    let taken = unique_pool_take(&mut pool, 0).expect("in band");
    assert_eq!(taken, "AI00", "the drawn index is returned");
    assert_eq!(
        pool,
        vec!["AI02".to_owned(), "AI01".to_owned()],
        "the tail replaces the hole and the size shrinks by one"
    );
    assert_eq!(unique_pool_take(&mut pool, 1).as_deref(), Some("AI01"));
    assert_eq!(unique_pool_take(&mut pool, 0).as_deref(), Some("AI02"));
    assert_eq!(
        unique_pool_take(&mut pool, 0),
        None,
        "an exhausted pool takes nothing (:30911-:30913)"
    );
}

#[test]
fn legality_needs_a_stack_and_an_entry() {
    assert!(!unique_dig_legal(0, 10), "AG20 sentinel state: no stack");
    assert!(!unique_dig_legal(1, 0), "empty pN: the cast pays nothing");
    assert!(unique_dig_legal(1, 1));
    assert!(unique_dig_legal(10, 10));
}

#[test]
fn the_mask_offers_the_action_only_while_a_stack_and_an_entry_remain() {
    let mut env = autonomous(700);
    assert_eq!(
        env.mask().status("unique_dig"),
        Some("unavailable"),
        "Jv starts at 0 (only A0BV/CPo:3 raise it), so AG20 is the only level"
    );

    env.state.unique_dig_stack = 1;
    assert_eq!(env.mask().status("unique_dig"), Some("allowed"));

    // A zero stack is the `AG20` branch and is never a legal action.
    env.state.unique_dig_stack = 0;
    assert_eq!(env.mask().status("unique_dig"), Some("unavailable"));

    // Ten uses exhaust `pN`; the action must then close even with stacks left.
    env.state.unique_dig_stack = 5;
    env.state.item_pool_unique.clear();
    assert_eq!(
        env.mask().status("unique_dig"),
        Some("unavailable"),
        "empty pool -> no item to grant"
    );
}

#[test]
fn compat_never_sees_the_key_so_the_golden_layers_cannot_move() {
    // The two golden commands replay the compat profile; the mask there must not gain a row.
    let mut env = compat(500);
    env.state.unique_dig_stack = 3;
    let mask = env.mask();
    assert_eq!(
        mask.status("unique_dig"),
        None,
        "compat inserts no unique_dig row at all, so layer3/layer4 cannot move"
    );
    assert!(!mask.contains("unique_dig"));
}

#[test]
fn one_use_spends_a_stack_and_grants_one_pool_entry() {
    let mut env = autonomous(700);
    env.state.unique_dig_stack = 1;
    let pool_before = env.state.item_pool_unique.len();
    let oi_before = env.state.shared.state();

    let action = Action::from_token("unique_dig").expect("token");
    let outcome = env.step(&action);
    assert!(outcome.accepted, "{}", outcome.info);

    assert_eq!(
        env.state.unique_dig_stack, 0,
        "Jv spent exactly one (:30919)"
    );
    assert_eq!(
        env.state.item_pool_unique.len(),
        pool_before - 1,
        "pN shrinks by one (:30916 Vvo)"
    );
    assert_ne!(
        env.state.shared.state(),
        oi_before,
        "the index draw is one shared-OI step (:30915 Mto)"
    );
    assert_eq!(
        env.state.item_flags.len(),
        1,
        "evo :15227 grants the drawn item to the player"
    );
    let granted = env.state.item_flags.iter().next().expect("granted").clone();
    assert!(
        UNIQUE_ITEM_POOL.contains(&granted.as_str()),
        "{granted} must be one of the ten nN entries; got {granted:?}"
    );
    assert!(
        !env.state
            .item_pool_unique
            .iter()
            .any(|item| item == &granted),
        "{granted} was swap-removed, so it cannot be drawn again"
    );
}

#[test]
fn the_draw_consumes_exactly_one_shared_oi_step() {
    let mut env = autonomous(700);
    env.state.unique_dig_stack = 1;
    let mut probe = env.state.shared;
    let expected = probe.mto(0, 9);
    env.state.unique_dig_stack = 1;
    let before = env.state.item_pool_unique.clone();
    let action = Action::from_token("unique_dig").expect("token");
    assert!(env.step(&action).accepted);
    assert_eq!(
        env.state.shared.state(),
        probe.state(),
        "Mto(0,pN-1) steps the shared OI once"
    );
    let granted = env
        .state
        .item_flags
        .iter()
        .next()
        .cloned()
        .expect("one item");
    assert_eq!(
        granted, before[expected as usize],
        "the drawn index is the shared-OI value at :30915"
    );
}

#[test]
fn a_zero_stack_cast_is_refused_and_changes_nothing() {
    let mut env = autonomous(700);
    assert_eq!(env.state.unique_dig_stack, 0);
    let pool_before = env.state.item_pool_unique.clone();
    let items_before = env.state.item_flags.clone();
    let action = Action::from_token("unique_dig").expect("token");
    let outcome = env.step(&action);
    assert!(!outcome.accepted, "zero stack is the AG20 failure branch");
    assert_eq!(env.state.item_pool_unique, pool_before);
    assert_eq!(env.state.item_flags, items_before);
    assert_eq!(env.state.unique_dig_stack, 0);
}

#[test]
fn an_empty_pool_spends_nothing() {
    let mut env = autonomous(700);
    env.state.unique_dig_stack = 2;
    env.state.item_pool_unique.clear();
    let action = Action::from_token("unique_dig").expect("token");
    let outcome = env.step(&action);
    assert!(!outcome.accepted, ":30911-:30913 grants nothing");
    assert_eq!(
        env.state.unique_dig_stack, 2,
        "an empty pool must not burn the stack the mask withholds"
    );
}

#[test]
fn ten_uses_exhaust_the_pool_and_then_go_unavailable() {
    let mut env = autonomous(700);
    env.state.unique_dig_stack = 10;
    for expected_remaining in (0..10).rev() {
        let action = Action::from_token("unique_dig").expect("token");
        let outcome = env.step(&action);
        assert!(outcome.accepted, "{}", outcome.info);
        assert_eq!(env.state.item_pool_unique.len(), expected_remaining);
    }
    assert_eq!(env.state.unique_dig_stack, 0);
    assert_eq!(
        env.state.item_flags.len(),
        10,
        "all ten distinct items landed"
    );
    assert_eq!(env.mask().status("unique_dig"), Some("unavailable"));
    let action = Action::from_token("unique_dig").expect("token");
    assert!(!env.step(&action).accepted);
}

#[test]
fn the_nav_dig_stack_is_a_different_counter_from_jv() {
    // `dig_stack` is `Ov` (kind 0, `A0JR` :2031 / `jyo` :56167); `unique_dig_stack` is `Jv`
    // (kind 1, `A0BV` / `CPo:3` :5561). `Uyo` spends `Jv`, so an ordinary dig must not touch it.
    let mut env = autonomous(700);
    env.state.dig_stack = 1;
    env.state.unique_dig_stack = 1;
    let before = env.state.unique_dig_stack;
    let action = Action::from_token("dig").expect("token");
    assert!(env.step(&action).accepted);
    assert_eq!(env.state.unique_dig_stack, before, "dig spends Ov, not Jv");
    assert_eq!(env.mask().status("unique_dig"), Some("allowed"));
}
