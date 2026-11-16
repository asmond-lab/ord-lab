//! The `e015` payout path: each held `e015` wisp opens into exactly one `cW` member (`Cho` `:8683-:8704`,
//! `PlaceRandomUnit(cW,...)` at `:8699`), and `cW` is the pool whose `h02W`/`h03B` carry the `-45`
//! armour-reduction aura `A09J`/`A06H` (`:83606-:83666`). The fortune ladder that grants `e015` is
//! gated on an `A0P5` carrier, and the map marks both carriers 미출시 at `:26796`, so this test drives
//! the held stock directly instead of casting.

use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn opening_e015_places_a_cw_member() {
    let mut env = EpisodeEnv::new(EpisodeConfig {
        seed: 601,
        ..EpisodeConfig::default()
    });
    env.reset(601, Difficulty::Normal);
    env.state.held_e015 = 40;
    let cw = env.state.map.pool("cW");
    let action = Action::from_token("open_e015").expect("token");
    for _ in 0..40 {
        let before = env.state.army.len();
        assert!(env.legal(&action), "open_e015 must be legal while held");
        env.step(&action);
        assert_eq!(
            env.state.army.len(),
            before + 1,
            "every e015 wisp becomes one army unit"
        );
    }
    let from_cw = env
        .state
        .army
        .units
        .iter()
        .filter(|unit| cw.iter().any(|raw| raw == &unit.raw))
        .count();
    assert_eq!(from_cw, 40, "every placed unit comes from the cW pool");
    assert_eq!(
        env.state.held_e015, 0,
        "opening all forty spends the whole stock"
    );
}
