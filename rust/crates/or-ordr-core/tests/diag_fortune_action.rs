//! `fortune` (`Vso` `:31721-:31760`) is registered for `A0P5` (`Kdt(12,$41305045,u1)` `:82163`), and
//! the only units carrying `A0P5` are `H09A` and `H0AY` (`diag_fortune_ability.rs`). The map marks
//! both 미출시 at `:26796`, so the action must be absent from a normal army and present only once a
//! caster exists. `cW` is the pool that holds the only reachable armour reduction.

use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig, MapData};
use std::path::Path;

fn unpack() -> &'static str {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    )
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn fortune_needs_a_carrier_and_has_none_in_a_real_army() {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        seed: 600,
        ..EpisodeConfig::default()
    });
    env.reset(600, Difficulty::Normal);
    let action = Action::from_token("fortune").expect("token");
    assert_eq!(
        env.state
            .army
            .units
            .iter()
            .filter(|unit| unit.has_ability("A0P5"))
            .count(),
        0,
        "a fresh army carries no A0P5 caster"
    );
    assert!(
        !env.legal(&action),
        "fortune must be illegal without an A0P5 carrier"
    );
}

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn cw_pool_carries_the_only_reachable_armour_reduction() {
    let map = MapData::load(Path::new(unpack())).expect("unpack");
    let cw = map.pool("cW");
    assert_eq!(cw.len(), 61, "cW has 61 members at :83606-:83666");
    let mut best = 0.0f64;
    for raw in &cw {
        let Some(auras) = map.auras.get(raw) else {
            continue;
        };
        for aura in auras {
            let magnitude = aura
                .armor_levels
                .iter()
                .copied()
                .fold(aura.armor.abs(), |acc, value| acc.max(value.abs()));
            best = best.max(magnitude);
        }
    }
    assert_eq!(
        best, 45.0,
        "the strongest cW aura is -45 (h02W A09J, h03B A06H); no pool carries more"
    );
}
