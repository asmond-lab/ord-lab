use or_ordr_core::episode::{run_round, EpisodeConfig, EpisodeState};

fn state_with(profile: &str, seed: u64) -> EpisodeState {
    let config = EpisodeConfig {
        profile: profile.to_owned(),
        control_mode: "policy".to_owned(),
        auto_research: false,
        auto_shop: false,
        wisp_track: "held".to_owned(),
        step_mode: "round".to_owned(),
        story_track: "cited-route".to_owned(),
        seed,
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(seed);
    state
}

/// `p0o` (:63842) reads `GetTriggerUnit()`, and `:8592-8593` stamps that tag on every spawned LANE
/// body at level `mZo+1`. So the bounty key comes from the DEAD row's `a9a1`, not from any player
/// unit: `LaneRow.a9a1` is exactly that stamp (lane + 1). Rows here carry tag 1, so the counter is
/// keyed at 1.
fn tick_killing(state: &mut EpisodeState, rounds: usize) {
    for _ in 0..rounds {
        for row in state.line.iter_mut() {
            row.hp = 1.0e12;
        }
        run_round(state);
    }
}

#[test]
fn a_full_round_kills_rows_and_rolls_the_bounty() {
    let mut state = state_with("autonomous", 801);
    state.vv = 2; // 바운티헌터 (`navi:gPo:2`), required by `p0o` :63857 `vv[N0o]==2`
    tick_killing(&mut state, 60);
    assert!(
        !state.bounty_pity.is_empty(),
        "a kill under 바운티헌터 (vv==2) must key the pity counter; the dead row carries a9a1=1"
    );
}

#[test]
fn non_bounty_hunter_navigations_never_roll_bounty_chests() {
    for vv in [0, 1, 3] {
        let mut state = state_with("autonomous", 805 + vv as u64);
        state.vv = vv;
        state
            .bounty_pity
            .insert(1, or_ordr_core::nav::BOUNTY_DENOMINATOR);
        tick_killing(&mut state, 20);
        assert_eq!(
            state.bounties, 0,
            "vv={vv} (not 바운티헌터) must never roll p0o bounty chests (:63857)"
        );
        assert!(
            !state.chest_target_available(),
            "vv={vv} must never spawn an h075 bounty chest"
        );
    }
}

#[test]
fn compat_never_records_a_bounty() {
    let mut state = state_with("compat", 802);
    tick_killing(&mut state, 60);
    assert_eq!(
        state.bounties, 0,
        "compat must not roll p0o; the oracle has no bounty and the golden replay pins it"
    );
    assert!(
        state.bounty_pity.is_empty(),
        "compat leaves the pity counter untouched"
    );
}

#[test]
fn the_pity_counter_advances_or_resets_only_by_the_cited_amounts() {
    let mut state = state_with("autonomous", 803);
    state.vv = 2;
    state.shared = or_ordr_core::rng::SharedOi::new(1);
    tick_killing(&mut state, 200);

    for (owner, pity) in state.bounty_pity.iter() {
        assert_eq!(
            *owner, 1,
            "every seeded row carries a9a1=1, so only that key may appear (:8593 mZo+1)"
        );
        assert!(
            *pity == 0 || pity % or_ordr_core::nav::BOUNTY_PITY_STEP == 0,
            "the counter only ever resets to 0 (:63859) or grows by BOUNTY_PITY_STEP (:63863); got {pity}"
        );
    }
}

#[test]
fn a_successful_roll_resets_the_pity_counter() {
    // A round rolls once per counted lane death, and the wisp opens now draw the same shared `OI`,
    // so the end-of-round counter reflects the round's LAST roll, not its first. That makes an
    // exact `== 0` unobservable from outside, but the reset is still decidable: start the counter at
    // exactly `BOUNTY_DENOMINATOR`, where `Mto(1,$2710) <= 1+Zp` holds for EVERY draw. Every roll in
    // the round then succeeds, so the counter must come back down; if the `:63859` reset branch were
    // missing the counter could only ever grow by 8 and would stay >= the seeded value.
    let mut state = state_with("autonomous", 804);
    state.vv = 2;
    state
        .bounty_pity
        .insert(1, or_ordr_core::nav::BOUNTY_DENOMINATOR);
    for row in state.line.iter_mut() {
        row.hp = 1.0e12;
    }
    let before = state.bounties;
    run_round(&mut state);
    let pity = state.bounty_pity.get(&1).copied().unwrap_or(0);
    assert!(
        state.bounties > before,
        "a guaranteed-success round must count at least one bounty"
    );
    assert!(
        pity < or_ordr_core::nav::BOUNTY_DENOMINATOR,
        "a success must reset Zp to 0 (:63859); without the reset branch the counter only climbs, \
         so it would stay >= the seeded {}",
        or_ordr_core::nav::BOUNTY_DENOMINATOR
    );
    assert_eq!(
        pity % or_ordr_core::nav::BOUNTY_PITY_STEP,
        0,
        "after a reset the counter can only hold whole BOUNTY_PITY_STEP increments (:63863); got {pity}"
    );
}
