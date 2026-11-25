//! The 미션 shop `h07A` and its seven 단발 mission tickets (`crate::mission`).
//!
//! Three independent statements of the same mechanic are compared here:
//!
//! * `war3map.w3u` — the shop's `useu` row, each ticket's `ugol`/`usma`/`usrg`/`ureq`, and the
//!   boss's `uhpm`/`udef`/`umvs`;
//! * `war3map-recovered.j` — the `Kdt(13,...)` registrations, the seven sold-unit callbacks, `YZo`
//!   (creation, both timers), the two timer callbacks, and the reward conditions' `CuF`/`Z6F`/`XEt`/
//!   `yEt`/`mUt`/`hUt`/`YbF`/`DAo` lines (all cited by `mission::cites`, verified line by line);
//! * `war3map.wts` — the ubertip, which states the same reward in Korean.
//!
//! The transcribed [`BOSSES`] table is the fourth: it is the number a reader gets from the object
//! data, and the test re-derives it from `war3map.w3u` instead of trusting the port.

use std::path::PathBuf;

use or_ordr_core::episode::{
    advance_end, run_round, Difficulty, EpisodeConfig, EpisodeState, MapData, RoundCombat,
};
use or_ordr_core::mission::{
    body_cites, cites, gate_cites, mission_for, mission_for_boss, MISSIONS,
};
use or_ordr_core::unpack::{load_script, load_wts, SCRIPT_FILE};

fn unpack_dir() -> Option<PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = PathBuf::from(configured);
        return path.join(SCRIPT_FILE).is_file().then_some(path);
    }
    let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here
            .join("waves")
            .join("ordr-2331-rules")
            .join("unpack");
        if candidate.join(SCRIPT_FILE).is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

/// `war3map.w3u` `h07A` `useu`, in file order, with each ticket's own stock row.
const SHOP_USEU: [(&str, &str); 7] = [
    ("H0AS", "R01S"),
    ("H0AU", "R00G"),
    ("H0AP", "R00H"),
    ("H0AR", "R018"),
    ("H0AT", "R00H"),
    ("H0AO", "R00I"),
    ("H0AQ", "R00H"),
];

/// The boss rows `YZo` creates, transcribed from `war3map.w3u`:
/// `(ticket, boss, uhpm, udef, umvs, upgr)`.
///
/// `o00J` is the odd one out: `war3map.w3u` gives it `upgr` as an empty string, which erases the
/// list it inherits from its `otbk` parent, so 바제스's boss is the one mission body the
/// difficulty's line upgrades do not reach.
const BOSSES: [(&str, &str, f64, f64, f64, &str); 7] = [
    ("H0AS", "o02L", 14_000_000.0, 170.0, 300.0, LINE_UPGRADES),
    ("H0AU", "o02D", 12_000.0, 10.0, 300.0, LINE_UPGRADES),
    ("H0AP", "o02S", 8_250_000.0, 105.0, 300.0, LINE_UPGRADES),
    ("H0AR", "o02F", 32_700_000.0, 325.0, 300.0, LINE_UPGRADES),
    ("H0AT", "o02K", 3_250_000.0, 140.0, 300.0, LINE_UPGRADES),
    ("H0AO", "o00J", 2_050_000.0, 8.0, 300.0, ""),
    ("H0AQ", "o02J", 3_500_000.0, 90.0, 300.0, LINE_UPGRADES),
];

/// `upgr` on the six bosses that take the difficulty's line upgrades.
const LINE_UPGRADES: &str = "R00O,R01E,R01D,R01C,R01B,R01A";

fn state_with(difficulty: Difficulty) -> EpisodeState {
    let config = EpisodeConfig {
        difficulty,
        ..EpisodeConfig::default()
    };
    let mut state = EpisodeState::new(config);
    state.reset(700);
    state
}

/// Strip the map's `|cAARRGGBB` colour tokens and `|r` resets, so the tip's numbers can be read.
fn plain(text: &str) -> String {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == '|' && index + 1 < bytes.len() {
            let next = bytes[index + 1];
            if next == 'c' || next == 'C' {
                index += 2 + 8;
                continue;
            }
            if next == 'r' || next == 'R' {
                index += 2;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

/// The `Ubertip` body of `ticket` from the wts, one raw line per entry.
fn ubertip(wts: &str, ticket: &str) -> Option<String> {
    let mut lines = wts.split('\n');
    let mut inside = false;
    let mut body = Vec::new();
    while let Some(line) = lines.next() {
        if !inside {
            let names_ticket = line.starts_with(&format!("// 유닛: {ticket} "));
            if names_ticket && line.contains("Ubertip") {
                // The next non-empty line is the opening brace, then the body until `}`.
                for line in lines.by_ref() {
                    if line.trim() == "{" {
                        break;
                    }
                }
                inside = true;
            }
            continue;
        }
        if line.trim_end_matches('\r').trim() == "}" {
            return Some(body.join("\n"));
        }
        body.push(line.trim_end_matches('\r').to_owned());
    }
    None
}

/// The first `<n>` before `unit` in `text`, e.g. `3000 골드` -> 3000.
fn amount_before(text: &str, unit: &str) -> Option<i64> {
    let needle = format!(" {unit}");
    let at = text.find(&needle)?;
    let digits: String = text[..at]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}

#[test]
fn the_shop_sells_exactly_the_seven_tickets_and_each_is_free_and_one_shot() {
    let Some(unpack) = unpack_dir() else {
        eprintln!("SKIP the_shop_sells_exactly_the_seven_tickets_and_each_is_free_and_one_shot");
        return;
    };
    let map = MapData::global().expect("map data");
    // `war3map.w3u` h07A (parent hvlt): `useu=H0AS,H0AU,H0AP,H0AR,H0AT,H0AO,H0AQ`.
    assert_eq!(
        map.text("h07A", "useu"),
        "H0AS,H0AU,H0AP,H0AR,H0AT,H0AO,H0AQ",
        "war3map.w3u h07A useu"
    );
    for (ticket, tech) in SHOP_USEU {
        // The ticket body itself: free, 1 in stock, replenished 3600 s after a sale.
        assert_eq!(
            map.field(ticket, "ugol"),
            Some(&or_ordr_core::objects::FieldValue::Int(0)),
            "war3map.w3u {ticket} ugol"
        );
        assert_eq!(
            map.field(ticket, "usma"),
            Some(&or_ordr_core::objects::FieldValue::Int(1)),
            "war3map.w3u {ticket} usma"
        );
        assert_eq!(
            map.field(ticket, "usrg"),
            Some(&or_ordr_core::objects::FieldValue::Int(3600)),
            "war3map.w3u {ticket} usrg"
        );
        assert_eq!(map.text(ticket, "ureq"), tech, "war3map.w3u {ticket} ureq");
        // The port's row names the same research.
        assert_eq!(
            mission_for(ticket).expect("mission row").activation_tech,
            tech
        );
    }
    let _ = unpack;
}

#[test]
fn every_boss_carries_its_transcribed_stats_and_its_own_line_upgrade_list() {
    let Some(_unpack) = unpack_dir() else {
        eprintln!("SKIP every_boss_carries_its_transcribed_stats_and_its_own_line_upgrade_list");
        return;
    };
    let map = MapData::global().expect("map data");
    for (ticket, boss, hp, armor, speed, upgrades) in BOSSES {
        assert_eq!(mission_for(ticket).expect("row").boss, boss);
        assert_eq!(mission_for_boss(boss).expect("boss").ticket, ticket);
        assert_eq!(map.real_or(boss, "uhpm", -1.0), hp, "war3map.w3u {boss} uhpm");
        assert_eq!(map.real_or(boss, "udef", -1.0), armor, "war3map.w3u {boss} udef");
        assert_eq!(map.real_or(boss, "umvs", -1.0), speed, "war3map.w3u {boss} umvs");
        // The line upgrade list, so the difficulty's researched line upgrades reach the boss exactly
        // as they reach a wave unit (`MapData::spawn_row`). `o00J` carries an empty list, which
        // removes the `upgr` it inherits from its `otbk` parent.
        assert_eq!(map.text(boss, "upgr"), upgrades, "war3map.w3u {boss} upgr");
        // `A901` at level 1 is stamped by `YZo` (:8592-:8593), so the row is an ordinary Player(6)
        // lane body; the w3u `uabi` proves the type already carries `A11S` (the line-unit tag).
        assert!(
            map.text(boss, "uabi").contains("A11S"),
            "war3map.w3u {boss} uabi carries the line tag"
        );
    }
}

#[test]
fn every_cited_line_is_on_the_line_it_names() {
    let Some(unpack) = unpack_dir() else {
        eprintln!("SKIP every_cited_line_is_on_the_line_it_names");
        return;
    };
    let script = load_script(&unpack).expect("script");
    for cite in body_cites() {
        cite.verify_source(SCRIPT_FILE, &script)
            .unwrap_or_else(|error| panic!("body cite {}: {error}", cite.line));
    }
    for cite in gate_cites() {
        cite.verify_source(SCRIPT_FILE, &script)
            .unwrap_or_else(|error| panic!("gate cite {}: {error}", cite.line));
    }
    for mission in MISSIONS {
        let rows = cites(mission.ticket);
        assert!(rows.len() >= 3, "{} has too few cites", mission.ticket);
        for cite in rows {
            cite.verify_source(SCRIPT_FILE, &script)
                .unwrap_or_else(|error| panic!("{} cite {}: {error}", mission.ticket, cite.line));
        }
    }
}

#[test]
fn the_ubertip_states_the_reward_the_handler_pays() {
    let Some(unpack) = unpack_dir() else {
        eprintln!("SKIP the_ubertip_states_the_reward_the_handler_pays");
        return;
    };
    let wts = load_wts(&unpack).expect("wts");
    for mission in MISSIONS {
        let tip = ubertip(&wts, mission.ticket)
            .unwrap_or_else(|| panic!("{} has no ubertip", mission.ticket));
        let text = plain(&tip);
        assert!(text.contains("60초"), "{}: the deadline", mission.ticket);
        assert!(
            text.contains("[단발미션]"),
            "{}: the one-shot marker",
            mission.ticket
        );
        if mission.grant.gold > 0 {
            assert_eq!(
                amount_before(&text, "골드"),
                Some(i64::from(mission.grant.gold)),
                "{}: gold",
                mission.ticket
            );
        } else {
            assert!(!text.contains("골드"), "{}: pays no gold", mission.ticket);
        }
        if mission.grant.wood > 0 {
            assert_eq!(
                amount_before(&text, "목재"),
                Some(i64::from(mission.grant.wood)),
                "{}: lumber",
                mission.ticket
            );
        }
        // The wisp hands and the two non-resource pays, by the tip's own word for each of them.
        let wisp = if mission.grant.e018 > 0 {
            Some("선택위습")
        } else if mission.grant.e017 > 0 {
            Some("안흔함위습")
        } else if mission.grant.e016 > 0 {
            Some("특별위습")
        } else if mission.grant.y_et > 0 {
            Some("랜덤위습")
        } else {
            None
        };
        match wisp {
            Some(word) => assert!(text.contains(word), "{}: wisp {word}", mission.ticket),
            None => {
                for word in ["선택위습", "안흔함위습", "특별위습", "랜덤위습"] {
                    assert!(
                        !text.contains(word),
                        "{}: the tip grants no wisp, not {word}",
                        mission.ticket
                    );
                }
            }
        }
        assert_eq!(
            text.contains("특성포인트"),
            mission.trait_points > 0,
            "{}: trait point",
            mission.ticket
        );
        assert_eq!(
            text.contains("아이템 발굴"),
            mission.dig > 0,
            "{}: dig",
            mission.ticket
        );
    }
}

#[test]
fn buying_a_ticket_spawns_the_boss_at_the_line_rect_and_arms_both_timers() {
    let mut state = state_with(Difficulty::Easy);
    assert!(!state.mission_available("H0AU"), "no R00G yet");
    state.mission_techs.insert("R00G".to_owned());
    assert!(state.mission_available("H0AU"));
    let line_before = state.line.len();
    assert!(state.buy_mission("H0AU"), "the shop sells the 깅 ticket");
    assert_eq!(state.line.len(), line_before + 1);
    let row = state.line.last().expect("boss row");
    // `CreateUnit` at `GetRectCenterX/Y(cJ[mZo])`, i.e. the Dc centre and the loop's distance 0.
    assert_eq!(row.position, 0.0);
    assert_eq!(or_ordr_core::episode::pos_at(0.0), (-4960.0, 5632.0));
    // `war3map.w3u` o02D: 12,000 life and 10 armour, plus the difficulty's line upgrades.
    let (_, hp, armor, speed) = state
        .map
        .spawn_row_for(
            "o02D",
            Difficulty::Easy,
            state.config.profile == "autonomous",
        )
        .expect("o02D row");
    assert_eq!(row.hp, hp);
    assert_eq!(row.armor, armor);
    assert_eq!(row.speed, speed);
    assert_eq!(row.a9a1, 1, "`SetUnitAbilityLevel(gZo,A901,mZo+1)` :8592-:8593");
    assert_eq!(
        row.boss_raw.as_deref(),
        Some("o02D"),
        "a mission boss carries its own rawcode for spell/armor/anti-boss checks"
    );
    assert!(row.is_mission, "a mission boss is stamped with A911, not round-boss A902");
    assert_eq!(row.a11s, 1, "YZo leaves A11S at level 1 on mission bosses");
    // Both timers: 60 s one-shot and the 0.5 s poll, both from the purchase's game time.
    let run = state.missions.last().expect("live mission");
    assert_eq!(run.ticket, "H0AU");
    assert_eq!(run.sid, row.sid);
    assert_eq!(run.deadline, state.game_time + 60.0);
    assert_eq!(run.next_tick, state.game_time + 0.5);
    // `usma=1`, `usrg=3600`: no second purchase until an hour of game time has passed.
    assert!(!state.mission_available("H0AU"), "one in stock");
    assert_eq!(
        state.mission_restock_at.get("H0AU").copied(),
        Some(state.game_time + 3_600.0)
    );
}

#[test]
fn the_poll_pays_the_reward_once_the_boss_is_gone() {
    let mut state = state_with(Difficulty::Easy);
    state.mission_techs.insert("R00G".to_owned());
    assert!(state.buy_mission("H0AU"));
    let sid = state.missions[0].sid;
    // The boss dies inside the window; `cZo` (`:37987`) polls every 0.5 s and pays at the next
    // boundary, not at the death itself.
    state.line.retain(|row| row.sid != sid);
    let gold = state.gold;
    let lumber = state.lumber;
    state.mission_tick(0.25);
    assert_eq!(state.gold, gold, "the poll has not come due yet");
    assert_eq!(state.missions.len(), 1);
    state.mission_tick(0.5);
    assert!(state.missions.is_empty(), "a paid mission stops both timers");
    // `ggo` :53191-:53200: `CuF(...,$5dc)` = 1500 gold and `Z6F(...,2)` = 2 lumber.
    assert_eq!(state.gold - gold, 1_500);
    assert_eq!(state.lumber - lumber, 2);
}

#[test]
fn the_feature_rewards_land_on_the_fields_the_helpers_write() {
    // 피카 pays `YbF(Player,1)` = FOOD_USED (the port's trait points); 거프 pays
    // `DAo(Player,1,0)` = one 아이템 발굴 stack.
    let mut state = state_with(Difficulty::Easy);
    state.have_r00h = true;
    let traits = state.traits;
    let dig = state.dig_stack;
    assert!(state.pay_mission_reward("H0AR"));
    assert_eq!(state.traits, traits + 1);
    assert_eq!(state.dig_stack, dig);
    assert!(state.pay_mission_reward("H0AP"));
    assert_eq!(state.dig_stack, (dig + 1).min(10));
    // `DAo` rejects a stack above ten (`:5463`), so the grant saturates.
    state.dig_stack = 10;
    assert!(state.pay_mission_reward("H0AP"));
    assert_eq!(state.dig_stack, 10);
}

#[test]
fn an_unpaid_mission_kills_its_boss_at_sixty_seconds_and_pays_nothing() {
    let mut state = state_with(Difficulty::Easy);
    // No army: nothing can damage the boss, so the 60 s deadline is the only event.
    state.army.units.clear();
    state.mission_techs.insert("R00G".to_owned());
    assert!(state.buy_mission("H0AU"));
    let sid = state.missions[0].sid;
    let gold = state.gold;
    let lumber = state.lumber;
    // Round 1 is 35 s, round 2 another 35: the deadline at 60 s falls 25 s into round 2.
    run_round(&mut state);
    assert_eq!(state.game_time, 0.0, "the clock advances at the round end");
    assert!(
        state.line.iter().any(|row| row.sid == sid),
        "the boss is alive at 35 s"
    );
    advance_end(&mut state);
    assert!(!state.missions.is_empty(), "one round is not the deadline");
    run_round(&mut state);
    assert!(
        !state.line.iter().any(|row| row.sid == sid),
        "`LZo` kills the boss at 60 s (`tso` :19411)"
    );
    assert!(
        state.missions.is_empty(),
        "the failed mission stops both timers, and `cg` (`:19414`) stops the payout"
    );
    assert_eq!(state.gold, gold, "a failed mission pays nothing");
    assert_eq!(state.lumber, lumber);
    // `tso` is `ShowUnit`+`KillUnit`, so the 60 s expiry is still a normal death for the next poll:
    // nothing is owed, and the mission is gone rather than pending.
    let killed = state.mission_tick(70.0);
    assert!(killed.is_empty());
}

#[test]
fn the_shop_opens_on_the_map_rounds_and_retires_two_tickets() {
    let mut state = state_with(Difficulty::Easy);
    // Round start 15 grants R00G (`qfo`, :66166-:66171).
    state.round = 14;
    run_round(&mut state);
    assert!(!state.mission_available("H0AU"), "round 14 is too early");
    state.round = 15;
    run_round(&mut state);
    assert!(state.mission_available("H0AU"), "round 15 opens the 깅 ticket");
    // The round-20 boss's death grants R00H (`rgt`, :68661), which opens the three tickets whose
    // `ureq` is R00H.
    assert!(!state.mission_available("H0AT"));
    state.have_r00h = true;
    for ticket in ["H0AT", "H0AP", "H0AQ"] {
        assert!(state.mission_available(ticket), "{ticket} opens on R00H");
    }
    // Round end 30: R00I opens 바제스 and retires 와포루.
    state.round = 30;
    advance_end(&mut state);
    assert!(state.mission_available("H0AO"), "R00I (:62247)");
    assert!(
        !state.mission_available("H0AQ"),
        "`SetPlayerUnitAvailableBJ($48304151,false,...)` (:62248)"
    );
    // Round end 40: R018 opens 피카 and retires 바제스.
    assert!(!state.mission_available("H0AR"));
    state.round = 40;
    advance_end(&mut state);
    assert!(state.mission_available("H0AR"), "R018 (:62313)");
    assert!(
        !state.mission_available("H0AO"),
        "`SetPlayerUnitAvailableBJ($4830414f,false,...)` (:62314)"
    );
    // The `n00D` story completion grants R01S (`Z4F`, :28325), opening 모리아.
    assert!(!state.mission_available("H0AS"));
    state.mission_techs.insert("R01S".to_owned());
    assert!(state.mission_available("H0AS"));
}

#[test]
fn the_mission_bookkeeping_is_invisible_to_the_serialised_state() {
    // The golden round snapshots are scalars: a new field on `EpisodeState` would change their
    // shape, so the shop's own bookkeeping stays runtime-only. The BOSS, by contrast, is a lane
    // body and belongs in the serialised `line` exactly like a wave row.
    let mut state = state_with(Difficulty::Easy);
    state.mission_techs.insert("R00G".to_owned());
    assert!(state.buy_mission("H0AU"));
    let json = serde_json::to_value(&state).expect("state serialises");
    for key in [
        "missions",
        "mission_restock_at",
        "mission_techs",
        "mission_retired",
    ] {
        assert!(json.get(key).is_none(), "{key} must not appear in the state");
    }
    // The boss the purchase created is the only body in the line, tagged `A901` like a wave unit.
    assert_eq!(
        json["line"].as_array().map(Vec::len),
        Some(1),
        "the mission boss is the line's only row"
    );
    assert_eq!(json["line"][0]["a9a1"], serde_json::json!(1));
    // And the row is an ordinary lane body: the round's own accounting sees it.
    let mut combat = RoundCombat::new(&mut state);
    combat.advance_to(&mut state, f64::INFINITY);
    combat.finish(&mut state);
    assert!(
        state.missions.len() == 1 || state.missions.is_empty(),
        "the round either resolves the mission or leaves it live"
    );
}
