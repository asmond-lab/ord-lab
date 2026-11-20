//! Spawned-object scenarios: the h0F5 summon, the h075 bounty chest and the `A0KQ` target.
//!
//! The map's numbers are cited at each assertion: `:26299-:26309` for `RNF`, `:63841-:63865`
//! for `p0o`, and `war3map.w3u` for `uhpm` / `uabi`.

use or_ordr_core::entity::{Spawned, Spawns, H075_RAW, H0F5_RAW, VJ_CENTRES};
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

fn body(raw: &str, life: Option<f64>) -> Spawned {
    Spawned {
        remaining_life: life,
        ..Spawned::new(raw, 0, (0.0, 0.0), 1.0)
    }
}

/// `UnitApplyTimedLife(rNF,$42487765,1.)` (`:26306`): the body is gone when its stated second is
/// reached, not before and not later.
#[test]
fn the_h0f5_body_expires_at_its_one_second_timed_life() {
    let mut spawns = Spawns::default();
    spawns.create(body(H0F5_RAW, Some(1.0)));

    for _ in 0..3 {
        spawns.tick(0.25);
    }
    assert!(
        spawns.find(H0F5_RAW).is_some(),
        "0.75 s is still inside the body's 1 s life (:26306)"
    );

    spawns.tick(0.25);
    assert!(
        spawns.find(H0F5_RAW).is_none(),
        "the body must be removed at exactly 1 s, like the engine timer (:26306)"
    );
    assert_eq!(spawns.len(), 0);
}

/// A successful bounty creates the chest without any timed life (`:63860` has no
/// `UnitApplyTimedLife`), so ticking can only ever remove it through the open.
#[test]
fn a_body_without_a_timed_life_never_expires() {
    let mut state = state_with("autonomous", 901);
    state
        .spawn_bounty_chest(0)
        .expect("autonomous creates the chest");
    let chest = state.chest_target().expect("the chest exists");

    assert_eq!(chest.remaining_life, None);
    state.spawns.tick(10_000.0);
    assert!(
        state.chest_target_available(),
        "no map statement gives h075 a timed life, so it cannot tick away"
    );
}

/// One timing body must not shorten or remove another: the tick charges each body's own life.
#[test]
fn ticking_one_body_leaves_a_different_spawn_alone() {
    let mut spawns = Spawns::default();
    spawns.create(body(H0F5_RAW, Some(1.0)));
    spawns.create(body(H0F5_RAW, Some(5.0)));

    spawns.tick(1.0);
    let bodies = spawns.bodies();
    assert_eq!(bodies.len(), 1, "only the 1 s body may expire");
    assert_eq!(
        bodies[0].remaining_life,
        Some(4.0),
        "the 5 s body keeps the second it just spent"
    );

    let mut no_life = Spawns::default();
    let plain = no_life.create(body(H075_RAW, None));
    no_life.tick(60.0);
    assert_eq!(no_life.len(), 1);
    assert_eq!(
        no_life.bodies()[plain].remaining_life,
        None,
        "an untimed body is never charged"
    );
}

/// h0F5 keeps the abilities its w3u row and `RNF` give it, and `RNF` never strips Amov; h075
/// carries `A0KQ,Avul` and `p0o` removes Amov (`:63861`).
#[test]
fn the_h0f5_body_keeps_amov_and_the_chest_records_the_strip() {
    let mut state = state_with("autonomous", 902);
    let point = (-3200.0, 4096.0);
    state
        .spawn_h0f5(point)
        .expect("autonomous creates the summon");

    let summon = state.spawns.find(H0F5_RAW).expect("the summon exists");
    assert_eq!(
        summon.owner, 4,
        "RNF creates it for go = Player(4) (:78810)"
    );
    assert_eq!(
        summon.position, point,
        "it appears at the spell target (:26302)"
    );
    assert_eq!(
        summon.remaining_life,
        Some(1.0),
        "UnitApplyTimedLife(rNF,$42487765,1.) (:26306)"
    );
    assert_eq!(summon.hp, 20.0, "war3map.w3u h0F5 uhpm");
    assert_eq!(
        summon.abilities,
        vec!["Amrf", "Avul", "Aloc", "A0JW"],
        "war3map.w3u h0F5 uabi plus UnitAddAbility(rNF,$41304a57) (:26303)"
    );
    assert_eq!(
        summon.amov_stripped, None,
        "RNF has no UnitRemoveAbility(...,Amov): h0F5 keeps its movement ability"
    );

    state
        .spawn_bounty_chest(0)
        .expect("autonomous creates the chest");
    let chest = state.chest_target().expect("the chest exists");
    assert_eq!(chest.rawcode, "h075");
    assert_eq!(chest.owner, 0, "Player(N0o) with N0o = 0 (:63860)");
    assert_eq!(chest.position, VJ_CENTRES[0], "GetRectCenterX/Y(vj[N0o])");
    assert_eq!(chest.hp, 10.0, "war3map.w3u h075 uhpm");
    assert_eq!(
        chest.abilities,
        vec!["A0KQ", "Avul"],
        "war3map.w3u h075 uabi; A0KQ is the chest interaction"
    );
    assert_eq!(
        chest.amov_stripped,
        Some(true),
        "UnitRemoveAbility(bj_lastCreatedUnit,$416d6f76) (:63861)"
    );
    assert!(state.chest_target_available());
}

/// The golden round snapshots are scalars; the spawned bodies must add no key and move no byte
/// of the serialised state, or `golden-episodes` changes shape.
#[test]
fn the_spawn_model_is_invisible_to_the_serialised_state() {
    let mut state = state_with("autonomous", 903);
    let before = serde_json::to_value(&state).expect("state serialises");
    state.spawn_h0f5((-3200.0, 4096.0));
    state.spawn_bounty_chest(0);
    assert_eq!(state.spawns.len(), 2);
    let after = serde_json::to_value(&state).expect("state serialises");

    assert_eq!(
        before, after,
        "creating bodies must not change the serialised state at all"
    );
    assert!(after.get("spawns").is_none(), "no spawns key may appear");
}

/// Compat is the golden replay profile: it must never create a body.
#[test]
fn compat_never_carries_a_spawned_body() {
    let mut state = state_with("compat", 904);
    assert!(state.spawn_h0f5((0.0, 0.0)).is_none());
    assert!(state.spawn_bounty_chest(0).is_none());
    assert!(state.spawns.is_empty());
    assert!(!state.chest_target_available());
}

/// `p0o` succeeds on a lane death and creates the body at the dead row's player rect
/// (`:63858-:63860`), which is the only way an `A0KQ` chest can exist.
#[test]
fn a_bounty_success_creates_the_chest_at_its_rect_centre() {
    let mut state = state_with("autonomous", 905);
    state.vv = 2; // 바운티헌터 (`navi:gPo:2`), required by `p0o` :63857 `vv[N0o]==2`
    // Pin the pity so the next roll is a success whichever number the shared stream draws:
    // `Mto(1,$2710)<=1+Zp` is true for every draw once Zp is $2710 (:63858). This tests the
    // branch, not the RNG.
    state.bounty_pity.insert(1, 10_000);
    for _ in 0..600 {
        for row in state.line.iter_mut() {
            row.hp = 1.0e12;
        }
        run_round(&mut state);
        if state.bounties > 0 {
            break;
        }
    }
    assert!(
        state.bounties > 0,
        "a lane death under a pinned pity must take the success branch (:63858)"
    );
    let chest = state
        .chest_target()
        .expect("a bounty success creates the h075 body (:63860)");
    assert_eq!(chest.rawcode, H075_RAW);
    assert_eq!(
        chest.owner, 0,
        "every seeded lane row carries a9a1=1, so N0o=0"
    );
    assert_eq!(chest.position, VJ_CENTRES[0]);
    assert!(state.chest_target_available());
}
