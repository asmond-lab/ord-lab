//! Requirement (2), source-quest half: the pool swap-remove, the 3-slot deal, the reroll matrix and
//! `opo`, pinned against traces produced by `ordr/quest_source.py`.
//!
//! Every number below was produced by running the frozen oracle:
//!
//! ```text
//! QuestState(RollState(1))       -> ba Q000 Q003 Q008 Q005 Q015 Q016 Q004 Q001 Q002 Q013 Q010 Q012
//!                                   es Q017 Q007 Q009 Q006 Q011 Q014, OI 947661237
//! swap(slot=1, round=9)          -> slot0 becomes Q009, es ... Q003 pushed back, OI 859870961
//! QuestState(RollState(1), 17 codes, no Q017)
//!                                -> ba Q000 Q003 Q007 Q005 Q014 Q015 Q004 Q001 Q009 Q012 Q008 Q002
//! ```
//!
//! The map rules those traces exercise: `x5t` :4898-:4905 (`Mto(0,Ts-1)`, take, tail into the hole,
//! `Ts--`), `t5t` :4906-:4913, `A5t` :5190-:5195, `B1t` :6636-:6660, `opo` :8649-:8651.

use or_ordr_core::quest::{
    autonomous_action_rows, QuestState, POOL, POOL_CITED, SLOTS, SWAP_DEADLINE,
};
use or_ordr_core::rng::SharedOi;

fn slots(state: &QuestState, player: usize) -> [Option<&'static str>; SLOTS] {
    state.slots(player)
}

#[test]
fn the_deal_is_the_oracle_four_player_sequence() {
    // `QuestState(RollState(1))`: player-major, slot 0..2 inside each player (:5193/:4911).
    let mut roll = SharedOi::new(1);
    let state = QuestState::deal(&mut roll, 4);
    assert_eq!(slots(&state, 0), [Some("Q000"), Some("Q003"), Some("Q008")]);
    assert_eq!(slots(&state, 1), [Some("Q005"), Some("Q015"), Some("Q016")]);
    assert_eq!(slots(&state, 2), [Some("Q004"), Some("Q001"), Some("Q002")]);
    assert_eq!(slots(&state, 3), [Some("Q013"), Some("Q010"), Some("Q012")]);
    assert_eq!(
        state.pool(),
        ["Q017", "Q007", "Q009", "Q006", "Q011", "Q014"],
        "the six codes the 12 draws left in es[0..Ts]"
    );
    assert_eq!(roll.state(), 947_661_237, "OI after 12 deal draws");
}

#[test]
fn the_pool_swap_remove_matches_the_hand_trace() {
    // The 12 draws are Mto(0,17), Mto(0,16), ...; their indices for seed 1 are
    // [0,3,8,5,8,3,4,1,2,8,1,3] (oracle probe). Replaying them by hand over
    // Q000..Q017 yields exactly the slots above and the six-code pool: the tail element moves
    // into the drawn hole each time (`set es[I5t]=es[Q5t]`, :4902), never a duplicate.
    let mut roll = SharedOi::new(1);
    let state = QuestState::deal(&mut roll, 4);
    let mut dealt: Vec<&str> = Vec::new();
    for player in 0..4 {
        for slot in 0..SLOTS {
            dealt.push(state.slot(player, slot).expect("dealt"));
        }
    }
    assert_eq!(dealt.len(), 12);
    let mut seen: Vec<&str> = dealt.clone();
    seen.extend(state.pool().iter().copied());
    seen.sort_unstable();
    let mut expected: Vec<&str> = POOL.to_vec();
    expected.sort_unstable();
    assert_eq!(seen, expected, "12 dealt + 6 pooled are the 18 codes");
    let unique: std::collections::BTreeSet<&str> = dealt.iter().copied().collect();
    assert_eq!(unique.len(), 12, "no duplicate codes in the deal");
}

#[test]
fn the_map_pool_omits_q017_unless_isekai() {
    // `if rp[2]then` :4966 appends Q017; without it the deal is the 17-code pool.
    let mut roll = SharedOi::new(1);
    let state = QuestState::deal_cited(&mut roll, 4, false);
    assert_eq!(slots(&state, 0), [Some("Q000"), Some("Q003"), Some("Q007")]);
    assert_eq!(slots(&state, 1), [Some("Q005"), Some("Q014"), Some("Q015")]);
    assert_eq!(slots(&state, 2), [Some("Q004"), Some("Q001"), Some("Q009")]);
    assert_eq!(slots(&state, 3), [Some("Q012"), Some("Q008"), Some("Q002")]);
    assert_eq!(state.pool(), ["Q016", "Q006", "Q013", "Q011", "Q010"]);
    assert_eq!(roll.state(), 947_661_237);
    assert_eq!(POOL_CITED.len(), 17);

    let mut roll = SharedOi::new(1);
    let isekai = QuestState::deal_cited(&mut roll, 4, true);
    assert_eq!(
        slots(&isekai, 0),
        slots(&QuestState::deal(&mut SharedOi::new(1), 4), 0)
    );
}

#[test]
fn the_reroll_draws_before_pushing_the_old_code_back() {
    // Oracle: swap(1, 9) on seed 1 -> Q009, es [Q017,Q007,Q014,Q006,Q011,Q003], OI 859870961.
    // `B1t` draws Mto(0,Ts-1) at :6652, swap-removes at :6653-:6655, then `set es[Ts]=D1t`
    // (:6656) and `Ts++` (:6657): the replaced code cannot be redrawn.
    let mut roll = SharedOi::new(1);
    let mut state = QuestState::deal(&mut roll, 4);
    let old = state.slot(0, 1);
    assert_eq!(old, Some("Q003"));
    assert!(state.swap(&mut roll, 1, 9, 0));
    assert_eq!(slots(&state, 0), [Some("Q000"), Some("Q009"), Some("Q008")]);
    assert_eq!(
        state.pool(),
        ["Q017", "Q007", "Q014", "Q006", "Q011", "Q003"]
    );
    assert_eq!(roll.state(), 859_870_961);
    assert!(state.swap_used(0));
    assert_eq!(state.slot_of("Q003", 0), None, "swapped-out code is gone");
}

#[test]
fn the_reroll_rejection_matrix_is_exact() {
    let round = 9;
    // Slot out of range: `w1t<0 or w1t>=3` (:6645). usize has no negative, so 3 is the edge.
    let mut roll = SharedOi::new(1);
    let mut state = QuestState::deal(&mut roll, 4);
    let before = roll.state();
    assert!(!state.swap(&mut roll, 3, round, 0));
    assert_eq!(roll.state(), before, "a rejection draws nothing");
    // Round 10: `Dk>=10` (:6645).
    assert!(!state.swap(&mut roll, 1, SWAP_DEADLINE, 0));
    assert_eq!(roll.state(), before);

    // A completed slot: `dA[l1t]` (:6645), set by the completion handler after `opo`.
    let code = state.slot(0, 2).expect("dealt");
    assert!(state.complete(code, 0));
    assert!(!state.swap(&mut roll, 2, round, 0));
    assert_eq!(roll.state(), before);

    // One reroll per player total: `qA[y1t]` (:6645/:6658), not per slot.
    assert!(state.swap(&mut roll, 1, round, 0));
    let after = roll.state();
    assert!(!state.swap(&mut roll, 0, round, 0));
    assert_eq!(roll.state(), after, "the second reroll consumes no OI step");
    // The per-player flag does not block player 1 (`qA[y1t]` indexes the player).
    assert!(state.swap(&mut roll, 0, round, 1));
}

#[test]
fn the_shared_oi_stream_yields_the_oracle_integers() {
    // `Mto` :4111-:4119. Seed 1, one draw each: the first six are also pinned by rng.rs.
    let mut roll = SharedOi::new(1);
    assert_eq!(roll.step(), 69_070);
    assert_eq!(roll.step(), 475_628_535);
    for _ in 0..10 {
        roll.step();
    }
    assert_eq!(roll.state(), 947_661_237, "the 12th step");
    assert_eq!(roll.step(), 859_870_961, "the 13th step (reroll)");
    // `Mto(0,16)` on the first state: R2I(69070/$7fffffff*17) = 0.
    let mut fresh = SharedOi::new(1);
    assert_eq!(fresh.mto(0, 16), 0);
    assert_eq!(fresh.state(), 69_070);
}

#[test]
fn completion_needs_the_code_in_its_own_slot_and_happens_once() {
    let mut roll = SharedOi::new(1);
    let mut state = QuestState::deal(&mut roll, 4);
    let assigned = state.slot(0, 0).expect("dealt");
    let pooled = state.pool()[0];
    assert!(state.complete(assigned, 0));
    assert!(!state.complete(assigned, 0), "already done");
    assert!(!state.complete(pooled, 0), "not assigned to player 0");
    // `opo` is slot-scoped: the code in slot 0 is not the code in slot 1.
    assert!(!state.opo(assigned, 0, 1));
    assert!(state.opo(assigned, 0, 0));
}

#[test]
fn the_autonomous_rows_are_the_oracle_keys() {
    let mut roll = SharedOi::new(1);
    let state = QuestState::deal(&mut roll, 4);
    let rows = autonomous_action_rows(false, 2, &[7], Some(&state), 1);
    let keys: Vec<&str> = rows.iter().map(|(key, _)| key.as_str()).collect();
    // The oracle block writes only the per-entity keys; the bare `select_wisp`/`recycle` keys are
    // rewritten in place by the caller (a Python dict keeps their original position).
    assert_eq!(
        &keys[..9],
        &[
            "select_wisp:h003",
            "select_wisp:h002",
            "select_wisp:h001",
            "select_wisp:h007",
            "select_wisp:h004",
            "select_wisp:h008",
            "select_wisp:h005",
            "select_wisp:h009",
            "select_wisp:h006",
        ]
    );
    assert_eq!(keys[9], "recycle:7");
    assert_eq!(
        &keys[10..13],
        &["quest_swap:0", "quest_swap:1", "quest_swap:2"]
    );
    assert_eq!(keys.len(), 13, "9 select rows + 1 uid + 3 slots");
    assert!(rows.iter().all(|(_, allowed)| *allowed));
    // Round 10 closes every quest_swap row but leaves select_wisp/recycle open.
    let late = autonomous_action_rows(false, 2, &[7], Some(&state), SWAP_DEADLINE);
    let status = |key: &str| late.iter().find(|(name, _)| name == key).map(|(_, ok)| *ok);
    assert_eq!(status("quest_swap:0"), Some(false));
    assert_eq!(status("select_wisp:h003"), Some(true));
    assert_eq!(status("recycle:7"), Some(true));
    // Terminated closes every per-entity row; no quest state means no quest_swap rows at all.
    assert!(autonomous_action_rows(true, 2, &[7], Some(&state), 1)
        .iter()
        .all(|(_, allowed)| !*allowed));
    assert!(!autonomous_action_rows(false, 2, &[7], None, 1)
        .iter()
        .any(|(key, _)| key.starts_with("quest_swap:")));
}
