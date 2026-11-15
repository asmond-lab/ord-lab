//! Player(7) wildcard board: the 32 legal Hv targets and the `RcF` clone rule.
//!
//! `USF` (:29747-:30089) fills 15 Player(7) unit boards on a 2 s one-shot timer (:85369-:85371: a
//! `CreateTrigger`, then `TriggerRegisterTimerEvent(xoo,2.,false)`, then `TriggerAddAction(xoo,Aw)`;
//! `Aw=feo` :79262, `feo` -> `TriggerEvaluate(tQ)` :51947-:51949, `tQ` condition `kvt`
//! :84049 / `kvt=function USF` :80845). It has no `dx` or `pv` gate, so the boards exist in
//! every mode.
//!
//! Only the Hv board holds wildcard-legal targets: 30 of its 33 raws carry `A0BA`, and
//! `h015`/`h01C` are legal by the raw exception at :26741:
//!
//! ```text
//! :29774 set WSF=33
//! :29790 call CreateUnit(sSF,Hv[pSF],nSF,CSF,bj_UNIT_FACING)
//! :26741 if GetUnitAbilityLevel(icF,$41304241)<=0 and GetUnitTypeId(icF)!=$68303143 and GetUnitTypeId(icF)!=$68303135 then
//! ```
//!
//! `h010` (`Hv[17]`) has neither, so it is not a legal target. That leaves 32 raws, in board
//! order with `h010` removed. The clone is the target's own type created at the caster's player
//! start location, ordered to hold position:
//!
//! ```text
//! :26727 local real LcF=GetStartLocationX(GetPlayerStartLocation(rcF))
//! :26749 set bj_lastCreatedUnit=CreateUnit(Player(PcF),GetUnitTypeId(icF),LcF,mcF,bj_UNIT_FACING)
//! :26750 call IssueImmediateOrder(bj_lastCreatedUnit,"holdposition")
//! ```
//!
//! The board array itself is `Hv[0..32]` (:13453-:13485). The `ISF` board (:15993/:16014) is the
//! 이세계-only one and holds no legal target, so it is not modelled here.

use crate::cite::Cite;
use crate::unpack::SCRIPT_FILE;

/// Board slots created by `USF` for `Hv` (`set WSF=33`, :29774).
pub const HV_SLOTS: usize = 33;

/// The raw excluded from the Hv board: `Hv[17]=$68303130` has no `A0BA` and neither exception.
pub const EXCLUDED_RAW: &str = "h010";

/// The full `Hv[0..32]` array in board order (:13453-:13485), 33 raws including `h010`.
pub const HV_BOARD: [&str; HV_SLOTS] = [
    "h01K", "h00Q", "h00B", "h00P", "h00S", "h00R", "h00W", "h00T", "h00U", "h017", "h016", "h015",
    "h014", "h013", "h01F", "h012", "h011", "h010", "h00Z", "h00Y", "h00X", "h018", "h019", "h01C",
    "h00V", "h01A", "h01B", "h01D", "h01E", "h01H", "h01G", "h01J", "h01I",
];

/// The 32 legal board raws in `Hv` order with `h010` removed (the oracle's `BOARD`).
pub const BOARD: [&str; 32] = [
    "h01K", "h00Q", "h00B", "h00P", "h00S", "h00R", "h00W", "h00T", "h00U", "h017", "h016", "h015",
    "h014", "h013", "h01F", "h012", "h011", "h00Z", "h00Y", "h00X", "h018", "h019", "h01C", "h00V",
    "h01A", "h01B", "h01D", "h01E", "h01H", "h01G", "h01J", "h01I",
];

/// `is_board_target`: membership in [`BOARD`] (`h010` is not a target).
pub fn is_board_target(raw: &str) -> bool {
    BOARD.contains(&raw)
}

/// The board slot of `raw`, `None` when it is not a legal target.
pub fn board_index(raw: &str) -> Option<usize> {
    BOARD.iter().position(|entry| *entry == raw)
}

/// The unit `RcF` creates when the wildcard is cast on a board target.
///
/// The position is the casting player's start location (`:26727` / :26731 are its X/Y), and the
/// order is `holdposition` (:26750). There is no copy of any other state: `CreateUnit` gives a
/// fresh unit of the same type.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardClone {
    pub raw: String,
    pub x: f32,
    pub y: f32,
    pub order: &'static str,
}

/// `RcF` :26749-:26750 applied to a legal board target. Returns `None` for `h010` or any raw
/// outside [`BOARD`], mirroring the legality guard at :26741.
pub fn clone_at_start(raw: &str, start: (f32, f32)) -> Option<BoardClone> {
    if !is_board_target(raw) {
        return None;
    }
    Some(BoardClone {
        raw: raw.to_owned(),
        x: start.0,
        y: start.1,
        order: "holdposition",
    })
}

/// The citations this module encodes.
pub fn cites() -> Vec<Cite> {
    vec![
        Cite::new(
            SCRIPT_FILE,
            29747,
            "function USF takes nothing returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 29774, "set WSF=33"),
        Cite::new(
            SCRIPT_FILE,
            29790,
            "call CreateUnit(sSF,Hv[pSF],nSF,CSF,bj_UNIT_FACING)",
        ),
        Cite::new(SCRIPT_FILE, 13453, "set Hv[0]=$6830314b"),
        Cite::new(SCRIPT_FILE, 13470, "set Hv[17]=$68303130"),
        Cite::new(SCRIPT_FILE, 13485, "set Hv[32]=$68303149"),
        Cite::new(
            SCRIPT_FILE,
            26721,
            "function RcF takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            26727,
            "local real LcF=GetStartLocationX(GetPlayerStartLocation(rcF))",
        ),
        Cite::new(
            SCRIPT_FILE,
            26741,
            "if GetUnitAbilityLevel(icF,$41304241)<=0 and GetUnitTypeId(icF)!=$68303143 and GetUnitTypeId(icF)!=$68303135 then",
        ),
        Cite::new(
            SCRIPT_FILE,
            26749,
            "set bj_lastCreatedUnit=CreateUnit(Player(PcF),GetUnitTypeId(icF),LcF,mcF,bj_UNIT_FACING)",
        ),
        Cite::new(
            SCRIPT_FILE,
            26750,
            "call IssueImmediateOrder(bj_lastCreatedUnit,\"holdposition\")",
        ),
        Cite::new(
            SCRIPT_FILE,
            85370,
            "call TriggerRegisterTimerEvent(xoo,2.,false)",
        ),
        Cite::new(SCRIPT_FILE, 85371, "call TriggerAddAction(xoo,Aw)"),
        Cite::new(SCRIPT_FILE, 79262, "set Aw=function feo"),
        Cite::new(SCRIPT_FILE, 51948, "call TriggerEvaluate(tQ)"),
        Cite::new(
            SCRIPT_FILE,
            84049,
            "call TriggerAddCondition(tQ,Condition(kvt))",
        ),
        Cite::new(SCRIPT_FILE, 80845, "set kvt=function USF"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_excludes_h010_only() {
        assert_eq!(BOARD.len(), 32);
        assert_eq!(HV_BOARD.len(), 33, "the full Hv[0..32] board");
        let mut expected_hv = BOARD.to_vec();
        expected_hv.insert(17, EXCLUDED_RAW);
        assert_eq!(HV_BOARD.to_vec(), expected_hv, "Hv[17] is h010");
        assert_eq!(HV_SLOTS, 33);
        assert!(!is_board_target(EXCLUDED_RAW));
        assert!(is_board_target("h015"));
        assert!(is_board_target("h01C"));
    }

    #[test]
    fn clone_copies_the_type_and_orders_hold() {
        let clone = clone_at_start("h01K", (12.5, -4.0)).expect("board target");
        assert_eq!(clone.raw, "h01K");
        assert_eq!((clone.x, clone.y), (12.5, -4.0));
        assert_eq!(clone.order, "holdposition");
        assert!(clone_at_start(EXCLUDED_RAW, (0.0, 0.0)).is_none());
    }
}
