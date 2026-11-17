//! `.w3g` order timeline extraction: game time, player slot and order rawcode per command.
//!
//! A replay cannot be replayed step by step in this simulator (the map reads the engine RNG and a
//! `.w3g` does not carry that seed), but the **order log** is time-stamped and player-stamped, and
//! that is the signal a behaviour-cloning trainer needs: what a real clearer ordered, when, and in
//! what order. This module only extracts; it applies no policy and no round arithmetic, so the
//! round buckets stay in one place (`or_ordr_learn::bc`).
//!
//! # What counts as an order
//!
//! Three shapes carry a named order in a Warcraft III replay:
//!
//! * `0x10`/`0x11`/`0x12` — `UnitBuildingAbility*`, whose `order_id` is the order's fourcc,
//!   including plain unit orders;
//! * `0x13` — `GiveItemToUnit`, same `order_id` shape;
//! * `0x7A` — the right-click/order card. `w3grs` keeps it as an [`Action::OpaqueDroppedAction`]
//!   with its payload intact, and the payload packs `u32 x, u32 y` before the order fourcc, so the
//!   fourcc is found by scanning printable 4-byte windows instead of reading a fixed offset.
//!   `replay-probe`'s tally mode has always done this, but the committed corpus
//!   (`replays/nightmare_isekai_clears/`, 15 files) holds **no** `0x7A` record at all: every order
//!   there arrives through `0x10` (a no-target order) or `0x7B` (a command-card press), so this arm
//!   is kept for the corpora that do carry the payload scan and contributes 0 orders here. See
//!   `rust/notes/REPLAY_BC_20261115.md` §10 for the measured opcode table.
//!
//! Two order-bearing records this module does not read: `0x14`/`0x15`, the two-target-position
//! variants, whose `order_id1`/`order_id2` are dropped. They are absent from the committed corpus
//! (0 records), so nothing is lost there today; a corpus that issues them would need the pair read
//! the same way the single-target variants are.
//!
//! A fourcc is kept only when it is shaped like a rawcode (`h`/`H` + three alphanumerics, or
//! `R` + three digits): the payload scan sees coordinate bytes, and an unfiltered scan turns them
//! into thousands of fake orders.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use w3grs::action::Action;

/// `normalized_opcode` of the dropped right-click/order-card action.
pub const ORDER_OPCODE: u8 = 122;

/// One order as the replay recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderEvent {
    /// Game time of the command block the action belongs to (`TimedAction::time_ms`).
    pub time_ms: u32,
    /// The player slot that issued the command.
    pub player_id: u8,
    /// The order rawcode, decoded from its fourcc (e.g. `h06F`, `R000`).
    pub order: String,
}

/// Every order one replay holds, in command order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawTimeline {
    /// The file this came from, as given to [`parse_bytes`].
    pub source: String,
    pub events: Vec<OrderEvent>,
    /// Highest command time in the file; the header carries no game length.
    pub duration_ms: u32,
}

impl RawTimeline {
    /// Orders per player slot, in slot order. Ties in [`Self::dominant_player`] resolve to the
    /// smaller slot number because this map is ordered.
    pub fn players(&self) -> BTreeMap<u8, usize> {
        let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
        for event in &self.events {
            *counts.entry(event.player_id).or_insert(0) += 1;
        }
        counts
    }

    /// The slot that issued the most orders, or `None` when the file holds no order.
    pub fn dominant_player(&self) -> Option<u8> {
        let mut best: Option<(u8, usize)> = None;
        for (player, count) in self.players() {
            match best {
                None => best = Some((player, count)),
                Some((_, best_count)) if count > best_count => best = Some((player, count)),
                Some(_) => {}
            }
        }
        best.map(|(player, _)| player)
    }
}

/// Decode a fourcc into the rawcode string the map script uses (`06FA` bytes -> `h06FA` minus the
/// leading `h` of the id, i.e. the bytes are stored reversed).
pub fn fourcc_label(fourcc: &[u8; 4]) -> String {
    fourcc.iter().rev().map(|byte| *byte as char).collect()
}

/// True when a decoded fourcc is shaped like a map rawcode rather than a coordinate fragment.
///
/// `R` covers the research ids too, which are `R` + a digit + two alphanumerics (`R000`, `R00H`), so
/// a letter suffix is not rejected while a hero-ability order (`Rhfc`) is.
pub fn is_plausible_order(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 4 {
        return false;
    }
    match bytes[0] {
        b'h' | b'H' => bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric()),
        b'R' => {
            bytes[1].is_ascii_digit() && bytes[2..].iter().all(|byte| byte.is_ascii_alphanumeric())
        }
        _ => false,
    }
}

/// The order a single parsed action names, if it names one.
pub fn order_from_action(action: &Action) -> Option<String> {
    match action {
        Action::UnitBuildingAbilityNoParams { order_id, .. }
        | Action::UnitBuildingAbilityTargetPosition { order_id, .. }
        | Action::UnitBuildingAbilityTargetPositionObject { order_id, .. }
        | Action::GiveItemToUnit { order_id, .. }
        | Action::CommandCardSource { order_id, .. } => named_order(order_id),
        Action::OpaqueDroppedAction {
            normalized_opcode,
            payload,
            ..
        } if *normalized_opcode == ORDER_OPCODE => order_from_payload(payload),
        _ => None,
    }
}

/// An ability/order fourcc, kept only when it looks like a rawcode.
///
/// Ability-facing ids such as `A0IW` and `Rhfc` are rejected on purpose: the simulator has no action
/// for them, and accepting them would put an unmappable order in the label bucket. They are also not
/// what a `0x7B` record carries — its `ability_id` field holds the button and its `order_id` holds
/// the purchase, and this function is only ever given the latter.
pub fn named_order(fourcc: &[u8; 4]) -> Option<String> {
    let raw = fourcc_label(fourcc);
    is_plausible_order(&raw).then_some(raw)
}

/// The last plausible fourcc in a right-click payload (the coordinate block comes first and its
/// width varies with the target, so the order id is scanned rather than offset).
pub fn order_from_payload(payload: &[u8]) -> Option<String> {
    let mut best: Option<String> = None;
    for window in payload.windows(4) {
        if !window.iter().all(|byte| byte.is_ascii_alphanumeric()) {
            continue;
        }
        let raw = fourcc_label(&[window[0], window[1], window[2], window[3]]);
        if is_plausible_order(&raw) {
            best = Some(raw);
        }
    }
    best
}

/// Parse a replay's bytes into its order timeline.
pub fn parse_bytes(bytes: &[u8], source: impl Into<String>) -> Result<RawTimeline, String> {
    let parser = w3grs::ReplayParser::new();
    let output = parser
        .parse(bytes)
        .map_err(|error| format!("replay parse failed: {error:?}"))?;
    let mut events = Vec::new();
    let mut duration_ms = 0u32;
    for timed in output.iter_timed_actions() {
        duration_ms = duration_ms.max(timed.time_ms);
        let Some(order) = order_from_action(timed.action) else {
            continue;
        };
        events.push(OrderEvent {
            time_ms: timed.time_ms,
            player_id: timed.player_id,
            order,
        });
    }
    Ok(RawTimeline {
        source: source.into(),
        events,
        duration_ms,
    })
}

/// Parse one `.w3g` file.
pub fn parse_file(path: &Path) -> Result<RawTimeline, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse_bytes(&bytes, path.display().to_string())
}

/// The `.w3g` files under a path: the path itself when it is a file, otherwise every `.w3g` entry
/// of the directory, sorted by file name so a run over a corpus is reproducible.
pub fn replay_files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let entries =
        std::fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", path.display()))?;
        let candidate = entry.path();
        let is_replay = candidate
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("w3g"));
        if is_replay {
            files.push(candidate);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fourcc_decodes_to_the_map_rawcode() {
        // Fourccs are stored little-endian: the bytes of `h06F` arrive as `F 6 0 h`.
        assert_eq!(fourcc_label(&[b'F', b'6', b'0', b'h']), "h06F");
        assert_eq!(fourcc_label(&[b'0', b'0', b'0', b'R']), "R000");
    }

    #[test]
    fn only_rawcode_shaped_fourccs_are_orders() {
        assert!(is_plausible_order("h06F"));
        assert!(is_plausible_order("H0AZ"));
        assert!(is_plausible_order("R000"));
        assert!(is_plausible_order("R00H")); // research ids are not all digits
        assert!(!is_plausible_order("Rhfc")); // a hero-ability order, not a research id
        assert!(!is_plausible_order("A0IW")); // an ability, not a shop/unit order
        assert!(!is_plausible_order("h06"));
        assert!(!is_plausible_order("\u{ac00}ab"));
    }

    #[test]
    fn the_right_click_payload_yields_its_order_and_not_a_coordinate() {
        // `u32 x, u32 y` then the reversed fourcc, as the payload packs it.
        let mut payload = Vec::new();
        payload.extend_from_slice(&(-4960i32).to_le_bytes());
        payload.extend_from_slice(&5632u32.to_le_bytes());
        payload.extend_from_slice(&[b'F', b'6', b'0', b'h']);
        assert_eq!(order_from_payload(&payload).as_deref(), Some("h06F"));
        assert_eq!(order_from_payload(&[0, 1, 2, 3, 4, 5, 6, 7]), None);
    }

    #[test]
    fn the_dominant_player_is_the_one_with_the_most_orders() {
        let timeline = RawTimeline {
            source: "fixture".to_owned(),
            events: vec![
                OrderEvent {
                    time_ms: 0,
                    player_id: 1,
                    order: "h06F".to_owned(),
                },
                OrderEvent {
                    time_ms: 10,
                    player_id: 2,
                    order: "h06F".to_owned(),
                },
                OrderEvent {
                    time_ms: 20,
                    player_id: 2,
                    order: "R000".to_owned(),
                },
            ],
            duration_ms: 20,
        };
        assert_eq!(timeline.players().get(&2), Some(&2));
        assert_eq!(timeline.dominant_player(), Some(2));
        assert_eq!(RawTimeline::default().dominant_player(), None);
    }
}
