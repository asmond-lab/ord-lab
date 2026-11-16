//! The 14 story completion rewards (`ordr/story_rewards.py::STAGES`).
//!
//! [`EXPECTED`] is transcribed row by row from `ordr/story_rewards.py` (the read-only source of
//! truth), not from `story.rs`. Two independent checks then run against it:
//!
//! * the Rust table must reproduce every field of [`EXPECTED`];
//! * every gold/lumber/wisp value must also re-derive from the handler line that
//!   `story.rs::reward_cites` cites (`SetPlayerState(...+$HEX)`, `XEt`, `mUt`, `yEt`, `DUt`), so a
//!   transposed digit in either side fails against the map as well.
//!
//! The Python payload totals are pinned too: 76,480 gold and 32 lumber across the `all` dicts,
//! plus 12,500 MVP gold for the 88,980 headline. `pay_story_reward` pays the `all` dict, the MVP
//! dict, the 11 thresholds, the item rolls, the six `IUt` tickets and (autonomous) the `n00A`
//! `h05Y` placement, each with a citation in [`bonus_cites`].

use std::path::PathBuf;

use or_ordr_core::episode::{Difficulty, EpisodeConfig, EpisodeState};
use or_ordr_core::story::{
    bonus_cites, pays_stage_table, reward_cites, threshold_sm, StoryReward, STORY_REWARDS,
};
use or_ordr_core::unpack::{load_script, SCRIPT_FILE};

/// One `story_rewards.py::STAGES` row, flattened for comparison.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    unit: &'static str,
    handler: &'static str,
    gold: i32,
    wood: i32,
    e018: i32,
    y_et: i32,
    e017: i32,
    e016: i32,
    e019: i32,
    e01a: i32,
    i_ut: i32,
    h05y: i32,
    threshold: Option<(&'static str, &'static str)>,
    mvp_gold: i32,
    mvp_e018: i32,
    mvp_y_et: i32,
    roll: Option<&'static str>,
}

/// `ordr/story_rewards.py::STAGES`, copied field by field in stage order.
const EXPECTED: [Row; 14] = [
    Row {
        unit: "n000",
        handler: "L7F",
        gold: 180,
        wood: 0,
        e018: 3,
        y_et: 1,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: None,
        mvp_gold: 500,
        mvp_e018: 0,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n002",
        handler: "s1F",
        gold: 800,
        wood: 0,
        e018: 3,
        y_et: 1,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: None,
        mvp_gold: 1500,
        mvp_e018: 0,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n003",
        handler: "u1F",
        gold: 1000,
        wood: 0,
        e018: 4,
        y_et: 1,
        e017: 2,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: None,
        mvp_gold: 2500,
        mvp_e018: 0,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n004",
        handler: "v5F",
        gold: 2000,
        wood: 1,
        e018: 0,
        y_et: 0,
        e017: 1,
        e016: 2,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: Some(("yEt", "t5F :7570")),
        mvp_gold: 3000,
        mvp_e018: 0,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n005",
        handler: "H5F/T5F",
        gold: 3000,
        wood: 1,
        e018: 0,
        y_et: 0,
        e017: 2,
        e016: 2,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: Some(("yEt", "X5F :70483")),
        mvp_gold: 5000,
        mvp_e018: 0,
        mvp_y_et: 1,
        roll: Some("AI03"),
    },
    Row {
        unit: "n006",
        handler: "X9Q/h9Q",
        gold: 4000,
        wood: 3,
        e018: 0,
        y_et: 0,
        e017: 2,
        e016: 3,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: Some(("yEt", "k9Q :19968")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 0,
        roll: Some("AI00"),
    },
    Row {
        unit: "n007",
        handler: "NtQ",
        gold: 6000,
        wood: 4,
        e018: 0,
        y_et: 0,
        e017: 0,
        e016: 0,
        e019: 2,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: Some(("wood", ":23824")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 0,
        roll: None,
    },
    Row {
        unit: "n008",
        handler: "wtQ/gtQ",
        gold: 8000,
        wood: 4,
        e018: 0,
        y_et: 0,
        e017: 0,
        e016: 0,
        e019: 3,
        e01a: 0,
        i_ut: 1,
        h05y: 0,
        threshold: Some(("wood", ":15369")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 0,
        roll: Some("AI02"),
    },
    Row {
        unit: "n00A",
        handler: "EoQ",
        gold: 9000,
        wood: 5,
        e018: 1,
        y_et: 0,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 1,
        h05y: 1,
        threshold: Some(("wood", ":38345")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 0,
        roll: None,
    },
    Row {
        unit: "n001",
        handler: "r8F",
        gold: 10000,
        wood: 4,
        e018: 0,
        y_et: 2,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 1,
        i_ut: 1,
        h05y: 0,
        threshold: Some(("wood", ":71508")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n00C",
        handler: "I4F",
        gold: 12500,
        wood: 4,
        e018: 3,
        y_et: 0,
        e017: 2,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 1,
        h05y: 0,
        threshold: Some(("wood", ":4837")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n00D",
        handler: "Z4F",
        gold: 10000,
        wood: 3,
        e018: 3,
        y_et: 0,
        e017: 0,
        e016: 2,
        e019: 0,
        e01a: 0,
        i_ut: 1,
        h05y: 0,
        threshold: Some(("wood", ":28333")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n00B",
        handler: "W2F",
        gold: 5000,
        wood: 3,
        e018: 2,
        y_et: 0,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 1,
        h05y: 0,
        threshold: Some(("wood", ":29428")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 1,
        roll: None,
    },
    Row {
        unit: "n009",
        handler: "a2F",
        gold: 5000,
        wood: 0,
        e018: 0,
        y_et: 0,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: Some(("yEt", "Y2F :65113")),
        mvp_gold: 0,
        mvp_e018: 1,
        mvp_y_et: 0,
        roll: None,
    },
];

fn flattened(row: &StoryReward) -> Row {
    Row {
        unit: row.unit,
        handler: row.handler,
        gold: row.all.gold,
        wood: row.all.wood,
        e018: row.all.e018,
        y_et: row.all.y_et,
        e017: row.all.e017,
        e016: row.all.e016,
        e019: row.all.e019,
        e01a: row.all.e01a,
        i_ut: row.all.i_ut,
        h05y: row.all.h05y,
        threshold: row.threshold.map(|t| (t.gauge, t.cite)),
        mvp_gold: row.mvp.gold,
        mvp_e018: row.mvp.e018,
        mvp_y_et: row.mvp.y_et,
        roll: row.roll,
    }
}

#[test]
fn all_fourteen_rows_match_the_python_table() {
    assert_eq!(STORY_REWARDS.len(), 14, "story_rewards.STAGES has 14 rows");
    for (index, expected) in EXPECTED.iter().enumerate() {
        assert_eq!(flattened(&STORY_REWARDS[index]), *expected, "row {index}");
    }
}

#[test]
fn the_python_totals_are_76_480_gold_and_32_lumber() {
    let mut all = Row {
        unit: "",
        handler: "",
        gold: 0,
        wood: 0,
        e018: 0,
        y_et: 0,
        e017: 0,
        e016: 0,
        e019: 0,
        e01a: 0,
        i_ut: 0,
        h05y: 0,
        threshold: None,
        mvp_gold: 0,
        mvp_e018: 0,
        mvp_y_et: 0,
        roll: None,
    };
    for row in STORY_REWARDS.iter().map(flattened) {
        all.gold += row.gold;
        all.wood += row.wood;
        all.e018 += row.e018;
        all.y_et += row.y_et;
        all.e017 += row.e017;
        all.e016 += row.e016;
        all.e019 += row.e019;
        all.e01a += row.e01a;
        all.i_ut += row.i_ut;
        all.h05y += row.h05y;
        all.mvp_gold += row.mvp_gold;
        all.mvp_e018 += row.mvp_e018;
        all.mvp_y_et += row.mvp_y_et;
    }
    assert_eq!(all.gold, 76_480, "the `all` gold total");
    assert_eq!(all.wood, 32, "the `all` lumber total");
    assert_eq!(all.e018, 19);
    assert_eq!(all.y_et, 5);
    assert_eq!(all.e017, 9);
    assert_eq!(all.e016, 9);
    assert_eq!(all.e019, 5);
    assert_eq!(all.e01a, 1);
    assert_eq!(all.i_ut, 6);
    assert_eq!(all.h05y, 1);
    assert_eq!(all.mvp_gold, 12_500, "the MVP gold total");
    assert_eq!(all.gold + all.mvp_gold, 88_980, "the headline total");
}

// ---------------------------------------------------------------------------
// Independent derivation from the map lines the table cites.
// ---------------------------------------------------------------------------

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join(SCRIPT_FILE).is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves/ordr-2331-rules/unpack");
        if candidate.join(SCRIPT_FILE).is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

/// The number that follows `marker` on `line`: hex after `)+$`, decimal otherwise.
fn value_after(line: &str, marker: &str, radix: u32) -> Option<i64> {
    let rest = &line[line.find(marker)? + marker.len()..];
    let digits: String = rest
        .chars()
        .take_while(|c| {
            if radix == 16 {
                c.is_ascii_hexdigit()
            } else {
                c.is_ascii_digit()
            }
        })
        .collect();
    i64::from_str_radix(&digits, radix).ok()
}

/// The count that follows `rawcode,` inside a `DUt(...)` call.
fn d_ut_count(line: &str, rawcode: &str) -> Option<i64> {
    let rest = &line[line.find(rawcode)? + rawcode.len()..];
    let digits: String = rest
        .trim_start_matches(',')
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The integer argument that ends a helper call, e.g. `3` in `call XEt(Player(U7F),3)`.
fn count_arg(line: &str, call: &str) -> Option<i64> {
    let rest = &line[line.find(call)? + call.len()..];
    let close = rest.find("),")? + 2;
    let digits: String = rest[close..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[test]
fn every_paid_value_re_derives_from_its_cited_map_line() {
    let Some(unpack) = unpack_dir() else {
        eprintln!("SKIP every_paid_value_re_derives_from_its_cited_map_line: unpack missing");
        return;
    };
    let script = load_script(&unpack).expect("script");
    let lines: Vec<&str> = script.split('\n').collect();
    let groups: std::collections::BTreeMap<&str, Vec<or_ordr_core::Cite>> =
        reward_cites().into_iter().collect();

    for (index, row) in STORY_REWARDS.iter().enumerate() {
        let cites = groups
            .get(row.unit)
            .unwrap_or_else(|| panic!("{} has no citation group", row.unit));
        let mut gold = 0i32;
        let mut wood = 0i32;
        let mut e018 = 0i32;
        let mut y_et = 0i32;
        let mut e017 = 0i32;
        let mut e016 = 0i32;
        let mut e019 = 0i32;
        let mut e01a = 0i32;
        for cite in cites {
            cite.verify(&script)
                .unwrap_or_else(|error| panic!("{} cite: {error}", row.unit));
            let line = lines[cite.line as usize - 1];
            if let Some(value) = value_after(line, "PLAYER_STATE_RESOURCE_GOLD)+$", 16) {
                gold = value as i32;
            } else if let Some(value) = value_after(line, "PLAYER_STATE_RESOURCE_LUMBER)+", 10) {
                wood = value as i32;
            } else if let Some(value) = count_arg(line, "call XEt(") {
                e018 = value as i32;
            } else if let Some(value) = count_arg(line, "call yEt(") {
                y_et = value as i32;
            } else if let Some(value) = count_arg(line, "call mUt(") {
                e017 = value as i32;
            } else if let Some(value) = d_ut_count(line, "$65303136") {
                e016 = value as i32;
            } else if let Some(value) = d_ut_count(line, "$65303139") {
                e019 = value as i32;
            } else if let Some(value) = d_ut_count(line, "$65303141") {
                e01a = value as i32;
            } else if line.starts_with("function ")
                || line.starts_with("call n7F()")
                || line.starts_with("call H7F()")
                || line.starts_with("call c1F()")
            {
                // The handler entry line names the body; the `yEt` helper call line names the
                // all-player wisp helper. Neither carries a numeric grant of its own.
            } else {
                panic!(
                    "{}: cited line {} carries no grant: {line}",
                    row.unit, cite.line
                );
            }
        }
        assert_eq!(
            (gold, wood, e018, y_et, e017, e016, e019, e01a),
            (
                row.all.gold,
                row.all.wood,
                row.all.e018,
                row.all.y_et,
                row.all.e017,
                row.all.e016,
                row.all.e019,
                row.all.e01a
            ),
            "row {index} ({}) must match its handler lines",
            row.unit
        );
    }
}

// ---------------------------------------------------------------------------
// Payout behaviour.
// ---------------------------------------------------------------------------

fn story_state(difficulty: Difficulty, profile: &str, wisp_track: &str) -> EpisodeState {
    let config = EpisodeConfig {
        difficulty,
        profile: profile.to_owned(),
        story_track: "cited-route".to_owned(),
        wisp_track: wisp_track.to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(37);
    state
}

#[test]
fn a_full_clear_pays_the_all_and_mvp_rows() {
    let mut state = story_state(Difficulty::Easy, "autonomous", "held");
    let gold = state.gold;
    let lumber = state.lumber;
    let select = state.select_wisps;
    let army = state.army.units.len();
    for index in 0..14 {
        assert!(state.pay_story_reward(index), "row {index} must pay");
    }
    // `all` 76,480 + `mvp` 12,500 = the oracle's 88,980 headline (`ordr/episode.py:108`).
    assert_eq!(state.gold - gold, 88_980);
    assert_eq!(state.lumber - lumber, 32, "credit 0: no threshold is met");
    assert_eq!(state.select_wisps - select, 28, "all e018 19 + mvp e018 9");
    assert_eq!(
        state.pending_wisps, 14,
        "all yEt 5 + mvp yEt 9 goes to the pending batch"
    );
    assert_eq!(state.held_e016, 9);
    assert_eq!(state.held_e017, 9);
    assert_eq!(state.held_e019, 5);
    assert_eq!(state.held_e01a, 1);
    assert_eq!(state.h0aw_tickets, 6, "six IUt call sites");
    assert_eq!(state.army.units.len() - army, 1, "n00A places one h05Y");
    assert!(!state.pay_story_reward(14), "there is no fifteenth row");
}

#[test]
fn a_credited_clear_also_pays_every_threshold() {
    let mut state = story_state(Difficulty::Easy, "autonomous", "held");
    let gold = state.gold;
    let lumber = state.lumber;
    let pending = state.pending_wisps;
    for index in 0..14 {
        // The map credits raw damage and clamps it to max life (`b7F` :36286-36301), so a
        // completion always stands at 100% credit for the single active player.
        state.story_credit = state.story_stats(index).0;
        assert!(state.pay_story_reward(index), "row {index} must pay");
    }
    assert_eq!(state.gold - gold, 88_980, "thresholds pay no gold");
    // Seven wood thresholds (n007, n008, n00A, n001, n00C, n00D, n00B) on top of the 32 `all` wood.
    assert_eq!(state.lumber - lumber, 39);
    // Four yEt thresholds (n004, n005, n006, n009) on top of all+mvp pending.
    assert_eq!(state.pending_wisps - pending, 18);
}

#[test]
fn a_sub_threshold_credit_does_not_pay_the_threshold() {
    let mut state = story_state(Difficulty::Easy, "autonomous", "held");
    // `threshold_sm(1)` is 20, so 19.9% misses the gate (:7617). n004's `all` row also pays
    // 1 lumber and its `mvp` row pays 1 yEt, so only the threshold grant is in question.
    state.story_credit = state.story_stats(3).0 * 0.199;
    let lumber = state.lumber;
    let pending = state.pending_wisps;
    assert!(state.pay_story_reward(3), "n004");
    assert_eq!(state.lumber - lumber, 1, "n004 all wood, no yEt threshold");
    assert_eq!(state.pending_wisps - pending, 1, "mvp yEt only");

    let mut state = story_state(Difficulty::Easy, "autonomous", "held");
    state.story_credit = state.story_stats(6).0 * 0.199;
    let lumber = state.lumber;
    assert!(state.pay_story_reward(6), "n007");
    assert_eq!(state.lumber - lumber, 4, "19.9% misses the wood threshold");

    let mut state = story_state(Difficulty::Easy, "autonomous", "held");
    state.story_credit = state.story_stats(6).0 * 0.20;
    let lumber = state.lumber;
    assert!(state.pay_story_reward(6), "n007");
    assert_eq!(state.lumber - lumber, 5, "equality passes (:7624)");
}

#[test]
fn a_winning_roll_grants_the_story_item_and_a_failed_roll_does_not() {
    // The roll is `Mto(1,100)<=5` (:70466). `reset` spends five starting-wisp draws first, so
    // scan seeds for both observable outcomes instead of assuming a seed's first draw.
    let mut saw_hit = false;
    let mut saw_miss = false;
    for seed in 0..1_000u64 {
        let config = EpisodeConfig {
            difficulty: Difficulty::Easy,
            profile: "autonomous".to_owned(),
            story_track: "cited-route".to_owned(),
            wisp_track: "held".to_owned(),
            ..EpisodeConfig::default()
        };
        let mut state = EpisodeState::new(config);
        state.reset(seed);
        assert!(state.pay_story_reward(4), "n005 rolls AI03");
        if state.item_flags.contains("AI03") {
            assert_eq!(state.item_auras.len(), 1, "AI03 is the A0O0 attack aura");
            saw_hit = true;
        } else {
            assert!(state.item_auras.is_empty());
            saw_miss = true;
        }
        if saw_hit && saw_miss {
            break;
        }
    }
    assert!(saw_hit, "a 5% roll must land in 1,000 seeds");
    assert!(saw_miss, "a 5% roll must also miss");
}

#[test]
fn the_threshold_table_is_the_maps_three_value_rule() {
    assert_eq!(threshold_sm(1), 20.0);
    assert_eq!(threshold_sm(2), 30.0);
    assert_eq!(threshold_sm(3), 25.0);
    assert_eq!(threshold_sm(4), 20.0);
}

#[test]
fn the_mvp_gold_rows_sum_to_twelve_thousand_five_hundred() {
    let mvp_gold: i32 = STORY_REWARDS.iter().map(|row| row.mvp.gold).sum();
    assert_eq!(mvp_gold, 12_500);
    let paid_rows = STORY_REWARDS.iter().filter(|row| row.mvp.gold > 0).count();
    assert_eq!(paid_rows, 5, "n000, n002, n003, n004, n005");
}

#[test]
fn story_off_pays_nothing() {
    let config = EpisodeConfig {
        story_track: "off".to_owned(),
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(37);
    let before = (
        state.gold,
        state.lumber,
        state.select_wisps,
        state.pending_wisps,
        state.held_e016,
        state.held_e017,
        state.held_e019,
        state.held_e01a,
    );
    for index in 0..14 {
        assert!(!state.pay_story_reward(index), "row {index}");
    }
    assert_eq!(
        (
            state.gold,
            state.lumber,
            state.select_wisps,
            state.pending_wisps,
            state.held_e016,
            state.held_e017,
            state.held_e019,
            state.held_e01a
        ),
        before
    );
}

#[test]
fn every_difficulty_pays_the_same_row() {
    for difficulty in Difficulty::ALL {
        let mut state = story_state(difficulty, "autonomous", "held");
        let gold = state.gold;
        let lumber = state.lumber;
        assert!(state.pay_story_reward(3), "{difficulty:?}");
        // n004 `all` 2,000 + `mvp` 3,000; credit 0 leaves the threshold unpaid.
        assert_eq!(state.gold - gold, 5_000, "{difficulty:?}");
        assert_eq!(state.lumber - lumber, 1, "{difficulty:?}");
    }
}

#[test]
fn the_legacy_track_does_not_pay_the_cited_table() {
    assert!(pays_stage_table("cited-route"));
    assert!(!pays_stage_table("off"));
    // `episode.story_payout_table` returns STAGES for cited-route only; the legacy tuple is not
    // ported, so an enabled legacy track must not silently pay the cited rows instead.
    assert!(!pays_stage_table("optimistic-zero-travel"));
}

#[test]
fn compat_does_not_place_h05y() {
    // The Python oracle has no `h05Y` branch, so compat must not silently create the unit.
    let mut state = story_state(Difficulty::Easy, "compat", "auto-open");
    let army = state.army.units.len();
    assert!(state.pay_story_reward(8), "n00A");
    assert_eq!(state.army.units.len(), army);
}

#[test]
fn the_h0aw_ticket_counter_is_the_shop_stock_not_a_saturated_one() {
    // `IUt` :4645-:4650 passes `Hx` as `AddUnitToStock`'s current stock; the 16 is the native's
    // `stockMax` (`war3map.w3u H0AW usma=16`), the ceiling the shop replenishes to, so the counter
    // itself is not clamped. (Step47 corrected the earlier reading that saturated at 16.)
    let mut state = story_state(Difficulty::Easy, "autonomous", "held");
    state.h0aw_tickets = 16;
    assert!(state.pay_story_reward(7), "n008 carries one IUt");
    assert_eq!(
        state.h0aw_tickets, 17,
        "the grant adds to Hx instead of saturating at usma"
    );
    // `pv==1` is the 카지노 항법 (`PPo` :5580): `if pv[FUt]==1 then set QUt=QUt+1` grants two.
    state.pv = 1;
    let before = state.h0aw_tickets;
    assert!(state.pay_story_reward(7), "n008 again");
    assert_eq!(state.h0aw_tickets, before + 2, "카지노 doubles one IUt");
}

#[test]
fn compat_and_autonomous_pay_the_same_mvp_and_threshold() {
    // The oracle pays `res['gold']`/`res['wood']` for the MVP and threshold parts before the
    // profile split, so a compat run must see the same resource delta.
    let mut autonomous = story_state(Difficulty::Easy, "autonomous", "held");
    let mut compat = story_state(Difficulty::Easy, "compat", "auto-open");
    autonomous.story_credit = autonomous.story_stats(6).0;
    compat.story_credit = compat.story_stats(6).0;
    let (ag, al) = (autonomous.gold, autonomous.lumber);
    let (cg, cl) = (compat.gold, compat.lumber);
    assert!(autonomous.pay_story_reward(6), "n007");
    assert!(compat.pay_story_reward(6), "n007");
    assert_eq!(autonomous.gold - ag, compat.gold - cg);
    assert_eq!(autonomous.lumber - al, compat.lumber - cl);
}

#[test]
fn compat_draws_pool_units_instead_of_holding_them() {
    let mut state = story_state(Difficulty::Easy, "compat", "auto-open");
    let army = state.army.units.len();
    assert!(state.pay_story_reward(3), "n004: e017 1 + e016 2");
    assert_eq!(state.army.units.len() - army, 3, "KE x1 and oS x2");
    assert_eq!(state.held_e016, 0);
    assert_eq!(state.held_e017, 0);
}

fn bonus_group<'a>(
    groups: &'a std::collections::BTreeMap<(&'static str, &'static str), Vec<or_ordr_core::Cite>>,
    unit: &'static str,
    field: &'static str,
) -> &'a Vec<or_ordr_core::Cite> {
    groups
        .get(&(unit, field))
        .unwrap_or_else(|| panic!("{unit} has no {field} citations"))
}

#[test]
fn every_bonus_citation_verifies_and_rederives_the_row() {
    let Some(unpack) = unpack_dir() else {
        eprintln!("SKIP every_bonus_citation_verifies_and_rederives_the_row: unpack missing");
        return;
    };
    let script = load_script(&unpack).expect("script");
    let lines: Vec<&str> = script.split('\n').collect();
    let groups: std::collections::BTreeMap<(&'static str, &'static str), Vec<or_ordr_core::Cite>> =
        bonus_cites()
            .into_iter()
            .map(|(unit, field, cites)| ((unit, field), cites))
            .collect();

    for ((unit, field), cites) in &groups {
        assert!(!cites.is_empty(), "{unit}/{field} has no citations");
        for cite in cites {
            cite.verify(&script)
                .unwrap_or_else(|error| panic!("{unit}/{field}: {error}"));
        }
    }

    // MVP: re-read each CuF `$hex`, yEt count and XEt count from the cited lines.
    for row in STORY_REWARDS {
        let cites = bonus_group(&groups, row.unit, "mvp");
        let mut gold = 0i32;
        let mut e018 = 0i32;
        let mut y_et = 0i32;
        for cite in cites {
            let line = lines[cite.line as usize - 1];
            if let Some(value) = value_after(line, "),$", 16) {
                gold = value as i32;
            }
            if let Some(value) = count_arg(line, "call XEt(") {
                e018 = value as i32;
            }
            if let Some(value) = count_arg(line, "call yEt(") {
                y_et = value as i32;
            }
        }
        assert_eq!(
            (gold, e018, y_et),
            (row.mvp.gold, row.mvp.e018, row.mvp.y_et),
            "{} mvp",
            row.unit
        );
    }

    // Threshold: the cited gate names the row's gauge (`yEt` or lumber +1).
    let mut thresholds = 0usize;
    for row in STORY_REWARDS {
        let Some(threshold) = row.threshold else {
            continue;
        };
        thresholds += 1;
        let cites = bonus_group(&groups, row.unit, "threshold");
        let grant = lines[cites.last().expect("threshold grant").line as usize - 1];
        match threshold.gauge {
            "yEt" => assert!(
                grant.contains("call yEt("),
                "{} threshold must grant yEt: {grant}",
                row.unit
            ),
            "wood" => assert!(
                grant.contains("PLAYER_STATE_RESOURCE_LUMBER)+1)"),
                "{} threshold must grant one lumber: {grant}",
                row.unit
            ),
            gauge => panic!("unknown threshold gauge {gauge}"),
        }
    }
    assert_eq!(thresholds, 11, "eleven stages carry a threshold");

    // Roll: the gate is the 5% check and the grant is the row's `myo` rawcode.
    let rawcode = |roll: &str| match roll {
        "AI00" => "$41493030",
        "AI02" => "$41493032",
        "AI03" => "$41493033",
        other => panic!("unknown roll {other}"),
    };
    for row in STORY_REWARDS {
        let Some(roll) = row.roll else {
            continue;
        };
        let cites = bonus_group(&groups, row.unit, "roll");
        assert!(
            lines[cites[0].line as usize - 1].contains("if Mto(1,$64)<=5 then"),
            "{} roll gate",
            row.unit
        );
        assert!(
            lines[cites[1].line as usize - 1].contains(rawcode(roll)),
            "{} must roll {roll}",
            row.unit
        );
    }

    // Tickets: six per-stage `IUt` calls plus the 16-stock cap.
    let ticket_total: i32 = STORY_REWARDS.iter().map(|row| row.all.i_ut).sum();
    assert_eq!(ticket_total, 6);
    let i_ut = bonus_group(&groups, "all", "i_ut");
    assert_eq!(i_ut.len(), 8, "two definition lines plus six calls");
    assert!(lines[i_ut[1].line as usize - 1].contains(",Hx[FUt],16)"));

    // h05Y: the one placement row creates `$68303559` at the start location.
    let h05y = bonus_group(&groups, "all", "h05y");
    assert_eq!(h05y.len(), 1);
    let placement = lines[h05y[0].line as usize - 1];
    assert!(placement.contains("CreateUnit(CoQ,$68303559"));
    assert_eq!(STORY_REWARDS.iter().map(|row| row.all.h05y).sum::<i32>(), 1);
}
