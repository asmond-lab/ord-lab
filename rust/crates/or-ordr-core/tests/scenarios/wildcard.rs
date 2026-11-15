//! Requirement (2), wildcard half: the 32-raw Hv board tuple and the `RcF` clone rule.
//!
//! Oracle `ordr/wildcard_board.py::BOARD`, mapped to `Hv[0..32]` at :13453-:13485 with `Hv[17]`
//! (`h010`) removed because it carries neither `A0BA` nor the `h015`/`h01C` exception at :26741.
//!
//! ```text
//! :29774 set WSF=33
//! :29790 call CreateUnit(sSF,Hv[pSF],nSF,CSF,bj_UNIT_FACING)
//! :26741 if GetUnitAbilityLevel(icF,$41304241)<=0 and GetUnitTypeId(icF)!=$68303143 and GetUnitTypeId(icF)!=$68303135 then
//! :26750 call IssueImmediateOrder(bj_lastCreatedUnit,"holdposition")
//! ```

use std::path::PathBuf;

use or_ordr_core::unpack::{h, load_script, SCRIPT_FILE};
use or_ordr_core::wildcard::{
    board_index, clone_at_start, is_board_target, BOARD, EXCLUDED_RAW, HV_BOARD, HV_SLOTS,
};

/// The full `Hv` array in the oracle's order: `BOARD` with `h010` inserted at index 17.
const HV: [&str; HV_SLOTS] = [
    "h01K", "h00Q", "h00B", "h00P", "h00S", "h00R", "h00W", "h00T", "h00U", "h017", "h016", "h015",
    "h014", "h013", "h01F", "h012", "h011", "h010", "h00Z", "h00Y", "h00X", "h018", "h019", "h01C",
    "h00V", "h01A", "h01B", "h01D", "h01E", "h01H", "h01G", "h01J", "h01I",
];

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

fn skip(test: &str) {
    eprintln!("SKIP {test}: map unpack not found (waves/ is local); set ORDR_UNPACK to run it");
}

#[test]
fn every_module_cite_verifies_on_its_cited_line() {
    let Some(unpack) = unpack_dir() else {
        return skip("every_module_cite_verifies_on_its_cited_line");
    };
    let Ok(script) = load_script(&unpack) else {
        return skip("every_module_cite_verifies_on_its_cited_line");
    };
    let mut cites = or_ordr_core::quest::cites();
    cites.extend(or_ordr_core::item_flags::cites());
    cites.extend(or_ordr_core::berry::cites());
    cites.extend(or_ordr_core::wildcard::cites());
    assert!(cites.len() >= 80, "the four modules carry their cites");
    for cite in cites {
        cite.verify_source(SCRIPT_FILE, &script)
            .unwrap_or_else(|err| {
                panic!(
                    "{}:{} {:?} does not verify: {err}",
                    cite.source, cite.line, cite.snippet
                )
            });
    }
}

#[test]
fn the_board_is_the_oracle_tuple_exactly() {
    // `tuple('h01K', ..., 'h01I')` from ordr/wildcard_board.py, copied verbatim.
    let expected = [
        "h01K", "h00Q", "h00B", "h00P", "h00S", "h00R", "h00W", "h00T", "h00U", "h017", "h016",
        "h015", "h014", "h013", "h01F", "h012", "h011", "h00Z", "h00Y", "h00X", "h018", "h019",
        "h01C", "h00V", "h01A", "h01B", "h01D", "h01E", "h01H", "h01G", "h01J", "h01I",
    ];
    assert_eq!(BOARD, expected);
    assert_eq!(BOARD.len(), 32);
    let unique: std::collections::BTreeSet<&str> = BOARD.iter().copied().collect();
    assert_eq!(unique.len(), 32, "no duplicates");
    let without_h010: Vec<&str> = HV
        .iter()
        .copied()
        .filter(|raw| *raw != EXCLUDED_RAW)
        .collect();
    assert_eq!(BOARD.to_vec(), without_h010, "BOARD is Hv minus h010");
    assert_eq!(HV_BOARD, HV, "the exported Hv tuple is the map array");
}

#[test]
fn h010_is_the_only_illegal_board_slot() {
    assert!(!is_board_target(EXCLUDED_RAW));
    assert_eq!(board_index(EXCLUDED_RAW), None);
    assert!(BOARD.iter().all(|raw| *raw != EXCLUDED_RAW));
    assert!(is_board_target("h015"), "raw exception :26741");
    assert!(is_board_target("h01C"), "raw exception :26741");
    assert!(!is_board_target("h0ZZ"));
    // The board order is load-bearing (`env.mask` inserts in this order).
    assert_eq!(board_index("h01K"), Some(0));
    assert_eq!(board_index("h01I"), Some(31));
    assert_eq!(board_index("h01C"), Some(22));
}

#[test]
fn the_clone_is_the_same_type_at_the_player_start() {
    // RcF :26727/:26749/:26750: CreateUnit(Player, GetUnitTypeId(target), start X/Y) + hold.
    let clone = clone_at_start("h019", (-1024.0, 512.0)).expect("legal target");
    assert_eq!(clone.raw, "h019");
    assert_eq!((clone.x, clone.y), (-1024.0, 512.0));
    assert_eq!(clone.order, "holdposition");
    assert!(clone_at_start(EXCLUDED_RAW, (0.0, 0.0)).is_none());
    assert!(clone_at_start("h0ZZ", (0.0, 0.0)).is_none());
    // Every legal board raw clones; the type is never rewritten by the clone.
    for raw in BOARD {
        let clone = clone_at_start(raw, (1.0, 2.0)).expect("board raw");
        assert_eq!(clone.raw, raw);
    }
}

#[test]
fn the_hv_array_is_the_map_bytes() {
    let Some(unpack) = unpack_dir() else {
        return skip("the_hv_array_is_the_map_bytes");
    };
    let Ok(script) = load_script(&unpack) else {
        return skip("the_hv_array_is_the_map_bytes");
    };
    // `set Hv[N]=$6830....`, N ascending; the recovered script writes 0..32 in order.
    let mut rows: Vec<(usize, String)> = Vec::new();
    for (index, line) in script.lines().enumerate() {
        let _ = index;
        let Some(rest) = line.strip_prefix("set Hv[") else {
            continue;
        };
        let Some((slot, tail)) = rest.split_once("]=$") else {
            continue;
        };
        let Ok(slot) = slot.parse::<usize>() else {
            continue;
        };
        let Some(hex) = tail.get(..8) else {
            continue;
        };
        let Ok(raw) = h(hex) else {
            continue;
        };
        rows.push((slot, raw));
    }
    rows.sort_by_key(|(slot, _)| *slot);
    assert_eq!(rows.len(), HV_SLOTS, "Hv[0..32]");
    let raws: Vec<&str> = rows.iter().map(|(_, raw)| raw.as_str()).collect();
    assert_eq!(raws, HV, "the recovered Hv array in slot order");
    assert_eq!(raws[17], EXCLUDED_RAW, "Hv[17] is h010 ($68303130)");
}
