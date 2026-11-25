//! The two module wirings `env.rs` used to duplicate: the source-quest reroll (`quest_swap`) and
//! the berry earn/spend call sites.
//!
//! Every pin names the map line the module encodes:
//!
//! ```text
//! :6645 if Dk>=10 or y1t<0 or y1t>=4 or w1t<0 or w1t>=3 or qA[y1t] or dA[l1t] or BA[l1t]==0 then
//! :6652 set V1t=Mto(0,a1t)
//! :6658 set qA[y1t]=true
//! :6074 set gE[Nao]=gE[Nao]+1
//! :56384 set gE[O9o]=gE[O9o]+cv[O9o]
//! :56386 set gE[O9o]=gE[O9o]+1
//! :56390 set gE[O9o]=gE[O9o]+1
//! :57266 set cv[Aoo]=1
//! ```

use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, StepOutcome};
use or_ordr_core::quest::{SLOTS, SWAP_DEADLINE};

fn autonomous() -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        difficulty: Difficulty::Easy,
        seed: 500,
        ..EpisodeConfig::default()
    });
    env.reset(500, Difficulty::Easy);
    env
}

fn compat() -> EpisodeEnv {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, Difficulty::Easy);
    env
}

fn step(env: &mut EpisodeEnv, token: &str) -> StepOutcome {
    let action = Action::from_token(token).expect("token");
    env.step(&action)
}

#[test]
fn autonomous_deals_three_quest_slots_per_player_from_the_shared_oi() {
    let env = autonomous();
    let dealt = env.quest.as_ref().expect("autonomous deal");
    for player in 0..or_ordr_core::quest::PLAYERS {
        for slot in 0..SLOTS {
            assert!(dealt.slot(player, slot).is_some(), "p{player} slot {slot}");
        }
    }
    // Twelve deals plus six codes left in `es` is the 18-code pool: no duplicate, nothing invented.
    let mut seen: Vec<&str> = (0..or_ordr_core::quest::PLAYERS)
        .flat_map(|player| dealt.slots(player).into_iter().flatten())
        .collect();
    seen.extend(dealt.pool().iter().copied());
    seen.sort_unstable();
    let mut want: Vec<&str> = or_ordr_core::quest::POOL
        .iter()
        .copied()
        .filter(|code| *code != "Q017")
        .collect();
    want.sort_unstable();
    assert_eq!(seen, want);
    // Isekai deals include Q017 (all 18 codes).
    let mut isekai = autonomous();
    let isekai_seed = isekai.state.config.seed;
    isekai.state.config.mode = "isekai".to_owned();
    isekai.reset(isekai_seed, Difficulty::Hell);
    let isekai_dealt = isekai.quest.as_ref().expect("isekai autonomous deal");
    let mut isekai_seen: Vec<&str> = (0..or_ordr_core::quest::PLAYERS)
        .flat_map(|player| isekai_dealt.slots(player).into_iter().flatten())
        .collect();
    isekai_seen.extend(isekai_dealt.pool().iter().copied());
    isekai_seen.sort_unstable();
    let mut isekai_want = or_ordr_core::quest::POOL.to_vec();
    isekai_want.sort_unstable();
    assert_eq!(isekai_seen, isekai_want);
    // Compat never deals (`env.quest_state is None` for that profile).
    assert!(compat().quest.is_none());
}

#[test]
fn autonomous_mask_emits_quest_swap_and_fail_closes_quest_codes() {
    let mut env = autonomous();
    let mask = env.mask();
    for slot in 0..SLOTS {
        assert_eq!(
            mask.status(&format!("quest_swap:{slot}")),
            Some("allowed"),
            "round 1 is inside the B1t `Dk<10` window"
        );
    }
    // `env.py:848-849`: the accept-any `quest:<code>` rows stay in the mask and are closed.
    for code in ["Q001", "Q002", "Q017"] {
        assert_eq!(mask.status(&format!("quest:{code}")), Some("unavailable"));
    }
    // Round 10 closes every reroll: `if Dk>=10 ... then` (:6645).
    env.state.round = SWAP_DEADLINE;
    let late = env.mask();
    for slot in 0..SLOTS {
        assert_eq!(
            late.status(&format!("quest_swap:{slot}")),
            Some("unavailable")
        );
    }
}

#[test]
fn compat_mask_keeps_quest_codes_and_has_no_swap_rows() {
    let mut env = compat();
    let mask = env.mask();
    assert!(
        !mask
            .entries
            .iter()
            .any(|(key, _)| key.starts_with("quest_swap:")),
        "compat is pinned by layer3/layer4: no quest_swap key may appear"
    );
    assert_eq!(mask.status("quest:Q001"), Some("allowed"));
    // The `quest:<code>` block still sits at its original position: after
    // `available_research`, before `hidden:creep1` (`env.py:807-812`).
    let keys: Vec<&str> = mask.entries.iter().map(|(key, _)| key.as_str()).collect();
    let research = keys.iter().position(|key| *key == "available_research");
    let quest = keys.iter().position(|key| *key == "quest:Q001");
    let hidden = keys.iter().position(|key| *key == "hidden:creep1");
    assert!(research < quest && quest < hidden, "quest block moved");
}

#[test]
fn quest_swap_draws_one_shared_oi_step_and_spends_the_players_reroll() {
    let mut env = autonomous();
    let before = env.state.shared.state();
    let dealt_before = env.quest.as_ref().expect("deal").slots(0);
    let outcome = step(&mut env, "quest_swap:1");
    assert!(outcome.accepted, "{}", outcome.info);
    // `B1t` :6652 draws `Mto(0,a1t)` exactly once; :6657 pushes the old code back with no draw.
    assert_ne!(
        env.state.shared.state(),
        before,
        "the swap must advance the shared OI"
    );
    let dealt = env.quest.as_ref().expect("deal");
    assert!(dealt.swap_used(0), ":6658 sets qA[player]=true");
    assert_ne!(dealt.slots(0), dealt_before, ":6659 assigns a new code");
    // One reroll per player: the second attempt is refused and draws nothing.
    let frozen = env.state.shared.state();
    let second = step(&mut env, "quest_swap:0");
    assert!(!second.accepted, "{}", second.info);
    assert_eq!(env.state.shared.state(), frozen);
    // Slot 3 is outside `w1t>=3` (:6645); the token is refused like the map's guard.
    assert!(!step(&mut env, "quest_swap:3").accepted);
}

#[test]
fn berry_search_grant_is_the_module_rule() {
    // `xjF` :22743-:22744: `(not Pp) and Mto(1,$3e8)<=25`; `search_gain` is the single source.
    assert_eq!(or_ordr_core::berry::search_gain(1, false), 1);
    assert_eq!(or_ordr_core::berry::search_gain(25, false), 1);
    assert_eq!(or_ordr_core::berry::search_gain(26, false), 0);
    assert_eq!(or_ordr_core::berry::search_gain(1, true), 0);
}

/// `k9o` :56384-:56391 drives the clear payout through `berry::clear_gain`. The env pays it on the
/// terminal transition of a won episode: `cv[p]` (2 on 악몽, :5134-:5137) plus the unit-count bonus
/// (:56385-:56386) and the three-personal-mission bonus (:56389-:56390).
#[test]
fn a_won_episode_pays_the_clear_berry_rule() {
    let mut env = compat();
    env.state.round = env.state.end_round() - 1;
    env.state.berries = 0;
    let outcome = step(&mut env, "advance");
    assert!(outcome.done, "round 41 clears on easy");
    assert_eq!(
        env.state.status,
        or_ordr_core::episode::EpisodeStatus::Cleared
    );
    // Easy is `Lp=1` (:25602), so `cv[p]=1` (:57266) and neither bonus can fire: the 악몽
    // unit-count bonus needs `Lp==6` (:56385) and compat deals no quest state, so `dA` is empty.
    assert_eq!(
        env.state.berries, 1,
        "k9o :56384 pays cv[p]=1 on an easy clear"
    );
}

/// A lost episode takes the `if bs then return` side of `k9o` only in the sense that the clear
/// handler never runs: the payout is on the won transition, so a defeat must pay nothing.
#[test]
fn a_lost_episode_pays_no_clear_berries() {
    let mut env = compat();
    env.state.round = env.state.end_round() - 1;
    env.state.berries = 0;
    env.state.deaths = 0;
    env.state.lost = true;
    assert!(
        !step(&mut env, "noop").accepted,
        "a lost episode refuses actions"
    );
    assert_eq!(env.state.berries, 0);
}

#[test]
fn berry_shop_spends_through_the_module_rule() {
    let mut env = compat();
    let unit = env.state.make_unit("h003");
    env.state.army.add(unit).expect("unit");
    env.state.berries = 50;
    let outcome = step(&mut env, "berry_shop:skin:h003:20");
    assert!(outcome.accepted, "{}", outcome.info);
    assert_eq!(env.state.berries, 0, "TDo :28441 spends Xto(20)=50");
    assert!(env.state.berry_unlocks.contains(&("h003".to_owned(), 20)));
    // A second purchase of the same skin is refused (`Dlo` marks it owned) and spends nothing.
    let again = step(&mut env, "berry_shop:skin:h003:20");
    assert!(!again.accepted, "{}", again.info);
    assert_eq!(env.state.berries, 0);
    // 42 costs 500 (`:84794`): refused at 499, allowed at 500.
    env.state.berries = 499;
    assert!(!step(&mut env, "berry_shop:title:42").accepted);
    assert_eq!(env.state.berries, 499);
    env.state.berries = 500;
    assert!(step(&mut env, "berry_shop:title:42").accepted);
    assert_eq!(env.state.berries, 0);
    assert!(env.state.berry_titles.contains(&42));
    // Kind 2 (`:15832-:15833`) is never purchasable.
    env.state.berries = 10_000;
    assert!(!step(&mut env, "berry_shop:title:41").accepted);
    assert_eq!(env.state.berries, 10_000);
}
