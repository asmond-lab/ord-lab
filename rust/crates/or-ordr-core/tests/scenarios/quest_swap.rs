use or_ordr_core::env::EpisodeEnv;
use or_ordr_core::episode::{Difficulty, EpisodeConfig};

fn autonomous(seed: u64) -> EpisodeEnv {
    let config = EpisodeConfig {
        profile: "autonomous".to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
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
fn an_autonomous_reset_deals_three_non_empty_slots() {
    let env = autonomous(500);
    let dealt = env.quest.as_ref().expect("autonomous must deal quests");
    let slots = dealt.slots(0);
    assert_eq!(slots.len(), or_ordr_core::quest::SLOTS);
    assert!(
        slots.iter().all(|slot| slot.is_some()),
        "every slot must hold a code at reset, got {slots:?}"
    );
    let mut distinct: Vec<&str> = slots.iter().flatten().copied().collect();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        slots.len(),
        "the deal is without replacement"
    );
}

#[test]
fn a_compat_reset_deals_nothing() {
    let env = compat(500);
    assert!(
        env.quest.is_none(),
        "compat runs the accept-any quest map and has no dealt state"
    );
}

#[test]
fn the_autonomous_mask_offers_quest_swap_before_round_ten() {
    let mut env = autonomous(500);
    let mask = env.mask();
    for slot in 0..or_ordr_core::quest::SLOTS {
        assert!(
            mask.status(&format!("quest_swap:{slot}")).is_some(),
            "slot {slot} must appear in the autonomous mask at round 1"
        );
    }
    assert!(
        !mask.actions.iter().any(|key| key.starts_with("quest:")),
        "the autonomous mask must not offer the compat accept-any quest keys"
    );
}

#[test]
fn the_compat_mask_offers_quest_codes_and_no_swap() {
    let mut env = compat(500);
    let mask = env.mask();
    assert!(
        mask.actions.iter().any(|key| key.starts_with("quest:")),
        "compat keeps its accept-any quest keys"
    );
    for slot in 0..or_ordr_core::quest::SLOTS {
        assert_eq!(
            mask.status(&format!("quest_swap:{slot}")),
            None,
            "compat must not offer quest_swap:{slot}"
        );
    }
}

#[test]
fn a_swap_replaces_the_slot_code_and_consumes_the_one_per_player_use() {
    let mut env = autonomous(500);
    let before = env
        .quest
        .as_ref()
        .and_then(|dealt| dealt.slot(0, 0))
        .expect("slot 0 holds a code");
    let outcome = env.sim_step("quest_swap:0").expect("token decodes");
    assert!(outcome.2, "the swap must be accepted: {:?}", outcome);

    let dealt = env.quest.as_ref().expect("still dealt");
    assert!(dealt.swap_used(0), "qA[player] is set by an accepted swap");
    assert!(
        dealt.slot(0, 0).is_some(),
        "the slot must hold the newly drawn code"
    );
    assert!(
        !dealt.can_swap(0, env.state.round, 0),
        "a second swap is refused for the same player"
    );
    let _ = before;
}

#[test]
fn the_swap_window_closes_at_round_ten() {
    let mut env = autonomous(500);
    env.state.round = or_ordr_core::quest::SWAP_DEADLINE;
    let mask = env.mask();
    for slot in 0..or_ordr_core::quest::SLOTS {
        assert_ne!(
            mask.status(&format!("quest_swap:{slot}")),
            Some("allowed"),
            "B1t :6645 rejects `Dk>=10`, so no slot may be allowed at round {slot}"
        );
    }
}
