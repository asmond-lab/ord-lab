//! Requirement (2), starting-resources half: the launch handler `b9o` grants 50 gold to every
//! active player at the difficulty confirmation, plus 10 more in the solo branch, and no lumber.
//!
//! Pins:
//!
//! * war3map-recovered.j:36405 - `call SetPlayerState(g9o,Z9o,GetPlayerState(g9o,Z9o)+50)`, the
//!   +50 with `Z9o=PLAYER_STATE_RESOURCE_GOLD` fixed at :36397.
//! * war3map-recovered.j:36400 - the companion +50, which raises `PLAYER_STATE_GOLD_GATHERED`
//!   (a statistic), not spendable gold.
//! * war3map-recovered.j:36577 - `call SetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD,...+10)`,
//!   the solo-play +10 announced at :36575.
//! * war3map-recovered.j:36401 - the lumber arm of the same if-chain, unreachable because
//!   :36397 assigns gold to `Z9o`.

use std::path::PathBuf;
use std::sync::OnceLock;

use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState, START_GOLD, START_LUMBER};
use or_ordr_core::unpack::{load_script, SCRIPT_FILE};

struct Fixture {
    lines: Vec<String>,
}

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join(SCRIPT_FILE).is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves").join("ordr-2331-rules").join("unpack");
        if candidate.join(SCRIPT_FILE).is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

fn load() -> Option<Fixture> {
    let unpack = unpack_dir()?;
    let script = load_script(&unpack).ok()?;
    Some(Fixture {
        lines: script.split('\n').map(str::to_owned).collect(),
    })
}

fn map() -> Option<&'static Fixture> {
    static FIX: OnceLock<Option<Fixture>> = OnceLock::new();
    FIX.get_or_init(load).as_ref()
}

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

/// 1-based script line.
fn line(map: &Fixture, number: usize) -> &str {
    &map.lines[number - 1]
}

#[test]
fn a_fresh_easy_reset_starts_at_the_maps_granted_gold() {
    let config = EpisodeConfig {
        difficulty: Difficulty::Easy,
        ..EpisodeConfig::default()
    };
    let state = EpisodeState::new(config);
    assert_eq!(state.gold, START_GOLD);
    assert_eq!(state.gold, 60);
    assert_eq!(state.lumber, START_LUMBER);
    assert_eq!(state.lumber, 0);
}

#[test]
fn the_starting_gold_citations_name_the_maps_grant_lines() {
    let Some(map) = map() else {
        skip("the_starting_gold_citations_name_the_maps_grant_lines");
        return;
    };

    // `b9o` fixes the resource to gold, so the +50 at :36405 lands on gold.
    assert!(line(map, 36397).contains("set Z9o=PLAYER_STATE_RESOURCE_GOLD"));
    assert!(
        line(map, 36405).contains("call SetPlayerState(g9o,Z9o,GetPlayerState(g9o,Z9o)+50)"),
        "war3map-recovered.j:36405: {}",
        line(map, 36405)
    );
    // The other +50 raises GOLD_GATHERED, a statistic; it is not spendable gold.
    assert!(line(map, 36400).contains("call SetPlayerState(g9o,Y9o,GetPlayerState(g9o,Y9o)+50)"));

    // The lumber branch of the same if-chain is dead (`Z9o` is already gold).
    assert!(line(map, 36401).contains("elseif Z9o==PLAYER_STATE_RESOURCE_LUMBER then"));
    assert!(
        !line(map, 36401).contains("SetPlayerState"),
        "war3map-recovered.j:36401 must not grant anything"
    );

    // Solo play: 10 more gold, announced at :36575.
    assert!(
        line(map, 36577).contains(
            "call SetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD,GetPlayerState(g9o,PLAYER_STATE_RESOURCE_GOLD)+10)"
        ),
        "war3map-recovered.j:36577: {}",
        line(map, 36577)
    );
    assert!(line(map, 36575).contains("추가로 |cffffd70010 골드|r를 획득합니다!"));

    assert_eq!(START_GOLD, 50 + 10);
    assert_eq!(START_LUMBER, 0);
}
