use or_ordr_core::env::{Action, EpisodeEnv};
use or_ordr_core::episode::{Difficulty, EpisodeConfig};

fn env(seed: u64) -> EpisodeEnv {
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

#[test]
fn an_owned_special_unit_is_a_legal_alchemy_target() {
    let mut env = env(500);
    env.state.kc.levels.insert("A0J2".to_owned(), 1);
    env.state.kc.mana = 100.0;
    let unit = env.state.make_unit("h01C");
    env.state.army.add(unit).expect("army slot");
    let mask = env.mask();
    let keys: Vec<&str> = mask
        .actions
        .iter()
        .filter(|key| key.starts_with("alchemy:"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys.len(),
        1,
        "exactly the one h01C is legal at :63198; got {keys:?}"
    );
}

#[test]
fn a_plain_common_unit_is_not_an_alchemy_target() {
    let mut env = env(500);
    let before = env
        .mask()
        .actions
        .iter()
        .filter(|key| key.starts_with("alchemy:"))
        .count();
    let unit = env.state.make_unit("h001");
    env.state.army.add(unit).expect("army slot");
    let after = env
        .mask()
        .actions
        .iter()
        .filter(|key| key.starts_with("alchemy:"))
        .count();
    assert_eq!(
        after, before,
        "a common carries neither A0BA nor A0B9 and is not h01C/h015"
    );
}

#[test]
fn alchemy_consumes_the_target_and_returns_its_ingredients() {
    let mut env = env(500);
    env.state.kc.levels.insert("A0J2".to_owned(), 1);
    env.state.kc.mana = 100.0;
    let unit = env.state.make_unit("h01C");
    env.state.army.add(unit).expect("army slot");
    let token = env
        .mask()
        .actions
        .into_iter()
        .find(|key| key.starts_with("alchemy:"))
        .expect("the h01C offers an alchemy key");
    let uid: u32 = token["alchemy:".len()..].parse().expect("uid");
    let before = env.state.army.units.len();

    let ingredients = {
        let recipes: Vec<&or_ordr_core::fusion::Recipe> =
            env.state.map.recipes.iter().map(|(_, r)| r).collect();
        or_ordr_core::nav::alchemy_ingredients("h01C", &recipes)
    };
    assert!(
        !ingredients.is_empty(),
        "h01C must feed at least one recipe for this test to mean anything"
    );

    let outcome = env.sim_step(&token).expect("token");
    assert!(outcome.2, "the cast must be accepted: {outcome:?}");

    assert!(
        !env.state.army.units.iter().any(|u| u.uid == uid),
        "the target is destroyed at :63206-:63207"
    );
    let expected: i64 = ingredients.iter().map(|(_, count)| *count).sum();
    assert_eq!(
        env.state.army.units.len() as i64,
        before as i64 - 1 + expected,
        "one unit removed, {expected} ingredient copies added"
    );
    for (raw, _) in &ingredients {
        assert!(
            env.state.army.units.iter().any(|u| &u.raw == raw),
            "{raw} must be present after the decomposition"
        );
    }
}

#[test]
fn a_compat_mask_never_offers_alchemy() {
    let mut env = EpisodeEnv::new(EpisodeConfig::golden(500));
    env.reset(500, Difficulty::Easy);
    let unit = env.state.make_unit("h01C");
    env.state.army.add(unit).expect("army slot");
    let mask = env.mask();
    assert!(
        !mask.actions.iter().any(|key| key.starts_with("alchemy:")),
        "the key is autonomous-only so the compat goldens cannot move"
    );
}

#[test]
fn the_token_decodes_to_the_alchemy_kind() {
    let action = Action::from_token("alchemy:7").expect("token decodes");
    assert_eq!(action.kind, or_ordr_core::env::ActionKind::Alchemy);
}
