//! The selection stream: which units a player had selected, and the `0x16`/`0x17`/`0x18` records
//! that say so.
//!
//! An order record says *what* was ordered and *where* (§11 of
//! `rust/notes/REPLAY_BC_20261115.md`), but never *by whom*: `0x10` carries neither a unit nor a
//! target, `0x11` only a point, and `0x12`'s object tag is the target (a unit for an attack, a
//! ground point for a move), not the unit that was ordered. The unit identity lives in a separate
//! stream, the selection actions, which Warcraft III records whenever the player's selection
//! changes. Reading them in time order gives each player's current selection at the moment of an
//! order, which is what [`SelectionTracker`] reconstructs; `timeline::parse_bytes` stamps that set
//! onto every order record it keeps.
//!
//! # The record layout, read off the corpus
//!
//! Verbatim from the 15 replays in `replays/nightmare_isekai_clears/`, by walking the decompressed
//! action stream byte by byte and checking that every command block ends exactly where its length
//! field says (the walk covers all 334,665 actions, and its `0x16`/`0x17`/`0x18` records match
//! `w3grs`' decode one for one — 53,595 records, 0 mismatches; notes §12):
//!
//! ```text
//! 0x16  change selection    mode:u8   count:u16 le   count x (tagA:u32 le, tagB:u32 le)
//! 0x17  assign group        group:u8  count:u16 le   count x (tagA:u32 le, tagB:u32 le)
//! 0x18  recall group        group:u8  0x03
//! ```
//!
//! `mode` is only ever `0x01` (16,546 records, 29,591 tags) or `0x02` (20,032 records, 30,954
//! tags); the third byte of `0x18` is `0x03` in all 16,371 records. A unit is a net tag, the same
//! `[u32; 2]` an order's object field carries: the low word is the object id the engine handed out,
//! the high word a per-object selector.
//!
//! Three more selection records sit beside them and are needed to track a selection at all:
//! `0x19` select subgroup (a fourcc + a net tag), `0x1a` pre-subselection (no payload), and `0x1b`
//! select unit (one net tag, after one skipped byte) — the last is the most common action in the
//! corpus by a wide margin (125,879 of 334,665 actions).
//!
//! # What each record means, measured
//!
//! The obvious reading — `0x16` mode 1 *replaces* the selection — cannot be what these files
//! recorded, and the corpus says so twice:
//!
//! * A `0x1b` click is usually followed by a one-unit `0x16` mode 2 record naming a **different**
//!   unit (9,465 of 11,001 pairs; only 1,536 name the unit just clicked). Under a replace reading
//!   the next `0x1b` would leave the selection empty, and the press ground truth below fails.
//! * Every `0x16` mode 2 record names units that were in the selection when the command block
//!   began: 30,949 of 30,954 tags (99.98 %). A deselect is always *of something selected*, which is
//!   only true if it is the record that expresses a replacement (`deselect old`, `select new`).
//!
//! So mode 1 **adds** units and mode 2 **removes** them, and a fresh selection is the client's
//! `mode 2` of the old set followed by its `mode 1` of the new one. The ground truth is the `0x7B`
//! press' `source_unit_tag`, which the game fills in itself: with the additive reading all 18,763
//! presses with a non-zero ability id carry a source unit inside the tracked selection
//! (18,763/18,763), against 18,589/18,763 (99.07 %) for a replace reading of mode 1, and
//! 18,380/18,763 (97.96 %) when `0x1b` also replaces. The same test rejects treating `0x19` as a
//! replacement (97.6 % of its subgroup tags are already in the selection; replacing with them
//! drops the press figure to 91.58 %), so a subgroup switch leaves the set alone.
//!
//! # What this cannot know
//!
//! * **A dead unit stays selected** until the client deselects it: a `.w3g` carries no death the
//!   selection stream could consume. Tracked sizes run to 33 while the UI holds 24, so the tail is
//!   very likely this. It cannot produce a *wrong* unit for an order (the unit ordered is in the
//!   selection either way), only an extra one.
//! * **The selection is a set of net tags, not of unit types.** Nothing here says a tag is a hero,
//!   a shop or a ship; that needs the object table, which a `.w3g` does not carry.
//! * A player's selection is tracked from the first record that names one. Orders issued before
//!   the player's first selection record have an empty set, which is why 0 of 44,379 corpus orders
//!   are unattributed but a shorter file could show some.

use std::collections::{BTreeMap, BTreeSet};

use w3grs::action::Action;

/// A unit/building handle: the `[u32; 2]` net tag every object-bearing action carries.
pub type NetTag = [u32; 2];

/// `ChangeSelection`, the record that changes the set.
pub const CHANGE_SELECTION_OPCODE: u8 = 0x16;
/// `AssignGroupHotkey`, which stores the current selection under a number.
pub const ASSIGN_GROUP_OPCODE: u8 = 0x17;
/// `SelectGroupHotkey`, which restores the stored set.
pub const SELECT_GROUP_OPCODE: u8 = 0x18;
/// The byte every `0x18` record carries after its group number.
pub const SELECT_GROUP_TRAILER: u8 = 0x03;
/// `SelectSubgroup`: the tab that moves the active subgroup inside the same selection.
pub const SELECT_SUBGROUP_OPCODE: u8 = 0x19;
/// `PreSubselection`: no payload, no effect on the set.
pub const PRE_SUBSELECTION_OPCODE: u8 = 0x1A;
/// `SelectUnit`: one unit, clicked.
pub const SELECT_UNIT_OPCODE: u8 = 0x1B;

/// The guard on a tracked selection: a corrupted or hostile record could otherwise ask for four
/// billion tags. The corpus never exceeds 33, and the UI holds 24.
pub const MAX_SELECTION_UNITS: usize = 64;

/// How a `0x16` record changes the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    /// `0x01`: add these units (a fresh selection arrives as a deselect of the old set first).
    Add,
    /// `0x02`: remove these units.
    Deselect,
    /// A byte the corpus never carries; kept so an unknown mode is visible rather than dropped.
    Unknown(u8),
}

impl SelectionMode {
    /// The mode a `0x16` record's mode byte names.
    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0x01 => Self::Add,
            0x02 => Self::Deselect,
            other => Self::Unknown(other),
        }
    }

    /// The byte this mode is written as.
    pub fn as_byte(self) -> u8 {
        match self {
            Self::Add => 0x01,
            Self::Deselect => 0x02,
            Self::Unknown(byte) => byte,
        }
    }
}

/// One `0x16` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionChange {
    pub mode: SelectionMode,
    pub units: Vec<NetTag>,
}

/// One `0x17` record: the selection at that instant, stored under `group`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupAssignment {
    pub group: u8,
    pub units: Vec<NetTag>,
}

/// One `0x18` record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupRecall {
    pub group: u8,
}

/// Decode a `0x16` record's payload (everything after the opcode byte).
///
/// Returns `None` when the payload is shorter than the count says, which is how a truncated final
/// record looks; the corpus has one (a one-byte command block whose single action byte is `0x01`).
pub fn decode_change_selection(payload: &[u8]) -> Option<SelectionChange> {
    let mode = SelectionMode::from_byte(*payload.first()?);
    let (mode_bytes, rest) = payload.split_at(1);
    let units = decode_tags(rest)?;
    debug_assert_eq!(mode.as_byte(), mode_bytes[0]);
    Some(SelectionChange { mode, units })
}

/// Decode a `0x17` record's payload.
pub fn decode_group_assignment(payload: &[u8]) -> Option<GroupAssignment> {
    let group = *payload.first()?;
    let units = decode_tags(&payload[1..])?;
    Some(GroupAssignment { group, units })
}

/// Decode a `0x18` record's payload: the group number, then the constant `0x03`.
pub fn decode_group_recall(payload: &[u8]) -> Option<GroupRecall> {
    let group = *payload.first()?;
    let trailer = *payload.get(1)?;
    (trailer == SELECT_GROUP_TRAILER).then_some(GroupRecall { group })
}

/// Decode the `count:u16 le` + `count x [u32; 2]` block both `0x16` and `0x17` end with.
fn decode_tags(bytes: &[u8]) -> Option<Vec<NetTag>> {
    let count = u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]) as usize;
    let body = bytes.get(2..)?;
    let wanted = count.checked_mul(8)?;
    if body.len() < wanted {
        return None;
    }
    let mut units = Vec::with_capacity(count);
    for chunk in body[..wanted].chunks_exact(8) {
        units.push([
            u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
            u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
        ]);
    }
    Some(units)
}

/// A selection-stream action, either as the parser decoded it or as a raw record decodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionAction {
    Change(SelectionChange),
    Assign(GroupAssignment),
    Recall(GroupRecall),
    /// `0x19`: a subgroup switch inside the same selection.
    Subgroup,
    /// `0x1b`: one unit clicked.
    SelectOne(NetTag),
}

/// The selection action an already-parsed action is, if it is one.
pub fn selection_action(action: &Action) -> Option<SelectionAction> {
    match action {
        Action::ChangeSelection {
            select_mode, units, ..
        } => Some(SelectionAction::Change(SelectionChange {
            mode: SelectionMode::from_byte(*select_mode),
            units: units.iter().copied().collect(),
        })),
        Action::AssignGroupHotkey {
            group_number,
            units,
            ..
        } => Some(SelectionAction::Assign(GroupAssignment {
            group: *group_number,
            units: units.iter().copied().collect(),
        })),
        Action::SelectGroupHotkey { group_number } => Some(SelectionAction::Recall(GroupRecall {
            group: *group_number,
        })),
        Action::SelectSubgroup { .. } => Some(SelectionAction::Subgroup),
        Action::SelectUnit { object } => Some(SelectionAction::SelectOne(*object)),
        _ => None,
    }
}

/// What one replay's selection stream did, counted while it was applied.
///
/// Kept beside the timeline rather than derived from it: the records themselves are not stored
/// (there are ~210,000 per corpus, four times the order events), so what a report needs is this
/// summary plus the per-event [`crate::timeline::OrderEvent::selected_units`] stamps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectionSummary {
    /// `0x16` records by mode: `(adds, deselects, unknown-mode)`.
    pub mode_add: usize,
    pub mode_deselect: usize,
    pub mode_unknown: usize,
    /// Units named by `0x16` add / deselect records.
    pub units_added: usize,
    pub units_deselected: usize,
    /// `0x17` assignments and `0x18` recalls, by group number.
    pub group_assignments: BTreeMap<u8, usize>,
    pub group_recalls: BTreeMap<u8, usize>,
    /// `0x19` subgroup switches and `0x1b` single-unit clicks.
    pub subgroup_switches: usize,
    pub single_selects: usize,
    /// Distinct net tags that were ever in a tracked selection.
    pub units_seen: usize,
    /// The largest selection the tracker ever held for any player.
    pub max_selection: usize,
}

impl SelectionSummary {
    /// `0x16` records of every mode.
    pub fn changes(&self) -> usize {
        self.mode_add + self.mode_deselect + self.mode_unknown
    }

    /// Fold another file's summary into this one, so a corpus reads as one row.
    ///
    /// `max_selection` and `units_seen` are per file, so the folded pair is the largest and the
    /// sum: a unit that appears in two replays is two tags, since tags are per game.
    pub fn merge(&mut self, other: &Self) {
        self.mode_add += other.mode_add;
        self.mode_deselect += other.mode_deselect;
        self.mode_unknown += other.mode_unknown;
        self.units_added += other.units_added;
        self.units_deselected += other.units_deselected;
        for (group, count) in &other.group_assignments {
            *self.group_assignments.entry(*group).or_insert(0) += count;
        }
        for (group, count) in &other.group_recalls {
            *self.group_recalls.entry(*group).or_insert(0) += count;
        }
        self.subgroup_switches += other.subgroup_switches;
        self.single_selects += other.single_selects;
        self.units_seen += other.units_seen;
        self.max_selection = self.max_selection.max(other.max_selection);
    }

    /// Groups that were used, with `(assignments, recalls)` each, in group order.
    pub fn group_usage(&self) -> Vec<(u8, usize, usize)> {
        let mut groups: BTreeSet<u8> = BTreeSet::new();
        groups.extend(self.group_assignments.keys().copied());
        groups.extend(self.group_recalls.keys().copied());
        groups
            .into_iter()
            .map(|group| {
                (
                    group,
                    self.group_assignments.get(&group).copied().unwrap_or(0),
                    self.group_recalls.get(&group).copied().unwrap_or(0),
                )
            })
            .collect()
    }
}

/// How much of an order log the selection stream attributes, counted while a corpus is read.
///
/// Kept beside [`SelectionSummary`] because these are per-event facts the summary cannot carry: the
/// summary says what the stream did, this says what it bought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AttributionReport {
    /// Order records on the three action arms (`0x10`/`0x11`/`0x12`), and those stamped with a
    /// non-empty selection.
    pub records: usize,
    pub attributed: usize,
    /// The same two over the numeric (unit/ability) records only.
    pub numeric_records: usize,
    pub numeric_attributed: usize,
    /// Command-card presses with a non-zero ability id, those with a non-empty selection, and those
    /// whose own `source_unit_tag` is inside the tracked selection.
    pub presses: usize,
    pub press_with_selection: usize,
    pub press_source_inside: usize,
}

/// The report lines a probe or a CLI prints for one corpus' selection stream.
///
/// Shared so the binary's tally and the pipeline's report cannot drift, and so the wording is
/// covered by a unit test rather than by running a binary.
pub fn report_lines(summary: &SelectionSummary, report: &AttributionReport) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "selection_stream: changes={} add={} deselect={} unknown={} subgroup_switches={} single_selects={} distinct_units={} max_selection={}",
        summary.changes(),
        summary.mode_add,
        summary.mode_deselect,
        summary.mode_unknown,
        summary.subgroup_switches,
        summary.single_selects,
        summary.units_seen,
        summary.max_selection
    ));
    let groups: Vec<String> = summary
        .group_usage()
        .into_iter()
        .map(|(group, assigned, recalled)| format!("g{group}:{assigned}/{recalled}"))
        .collect();
    lines.push(format!(
        "selection_groups (group:assigned/recalled): {}",
        groups.join(" ")
    ));
    lines.push(format!(
        "order_attribution: records={} attributed={} ({:.4}) numeric={} numeric_attributed={} ({:.4})",
        report.records,
        report.attributed,
        report.attributed as f64 / report.records.max(1) as f64,
        report.numeric_records,
        report.numeric_attributed,
        report.numeric_attributed as f64 / report.numeric_records.max(1) as f64
    ));
    lines.push(format!(
        "press_attribution: presses={} with_selection={} source_in_selection={} ({:.4})",
        report.presses,
        report.press_with_selection,
        report.press_source_inside,
        report.press_source_inside as f64 / report.presses.max(1) as f64
    ));
    lines
}

/// Per-player selection state, rebuilt in command order.
#[derive(Debug, Clone, Default)]
pub struct SelectionTracker {
    selections: BTreeMap<u8, Vec<NetTag>>,
    groups: BTreeMap<(u8, u8), Vec<NetTag>>,
    seen: BTreeSet<NetTag>,
    summary: SelectionSummary,
}

impl SelectionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply one action. Returns `true` when it was a selection action, so a caller can count how
    /// many of a file's actions belong to this stream.
    pub fn apply(&mut self, player_id: u8, action: &Action) -> bool {
        let Some(action) = selection_action(action) else {
            return false;
        };
        match action {
            SelectionAction::Change(change) => match change.mode {
                SelectionMode::Add => {
                    self.summary.mode_add += 1;
                    self.summary.units_added += change.units.len();
                    for unit in &change.units {
                        self.seen.insert(*unit);
                    }
                    let current = self.selections.entry(player_id).or_default();
                    for unit in change.units {
                        if !current.contains(&unit) && current.len() < MAX_SELECTION_UNITS {
                            current.push(unit);
                        }
                    }
                }
                SelectionMode::Deselect => {
                    self.summary.mode_deselect += 1;
                    self.summary.units_deselected += change.units.len();
                    let emptied = match self.selections.get_mut(&player_id) {
                        Some(current) => {
                            current.retain(|unit| !change.units.contains(unit));
                            current.is_empty()
                        }
                        None => false,
                    };
                    if emptied {
                        self.selections.remove(&player_id);
                    }
                }
                SelectionMode::Unknown(_) => self.summary.mode_unknown += 1,
            },
            SelectionAction::Assign(assign) => {
                *self
                    .summary
                    .group_assignments
                    .entry(assign.group)
                    .or_insert(0) += 1;
                let units: Vec<NetTag> =
                    assign.units.into_iter().take(MAX_SELECTION_UNITS).collect();
                for unit in &units {
                    self.seen.insert(*unit);
                }
                self.groups.insert((player_id, assign.group), units);
            }
            SelectionAction::Recall(recall) => {
                *self.summary.group_recalls.entry(recall.group).or_insert(0) += 1;
                let units = self.groups.get(&(player_id, recall.group)).cloned();
                match units {
                    Some(units) if !units.is_empty() => {
                        self.selections.insert(player_id, units);
                    }
                    _ => {
                        self.selections.remove(&player_id);
                    }
                }
            }
            SelectionAction::Subgroup => {
                // A tab moves the active subgroup inside the same selection: the set is unchanged.
                self.summary.subgroup_switches += 1;
            }
            SelectionAction::SelectOne(unit) => {
                self.summary.single_selects += 1;
                self.seen.insert(unit);
                let current = self.selections.entry(player_id).or_default();
                if !current.contains(&unit) && current.len() < MAX_SELECTION_UNITS {
                    current.push(unit);
                }
            }
        }
        self.summary.max_selection = self
            .summary
            .max_selection
            .max(self.selections.get(&player_id).map_or(0, Vec::len));
        self.summary.units_seen = self.seen.len();
        true
    }

    /// The player's current selection, oldest first.
    pub fn selection(&self, player_id: u8) -> &[NetTag] {
        self.selections
            .get(&player_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The units stored under a group the last time it was assigned.
    pub fn group(&self, player_id: u8, group: u8) -> &[NetTag] {
        self.groups
            .get(&(player_id, group))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// What this replay's stream did so far.
    pub fn summary(&self) -> SelectionSummary {
        let mut summary = self.summary.clone();
        summary.units_seen = self.seen.len();
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(a: u32, b: u32) -> NetTag {
        [a, b]
    }

    /// A `0x16` payload as the corpus writes it: mode, count, then the tags.
    #[allow(dead_code)]
    fn change_payload(mode: u8, units: &[NetTag]) -> Vec<u8> {
        let mut payload = vec![mode];
        payload.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for unit in units {
            payload.extend_from_slice(&unit[0].to_le_bytes());
            payload.extend_from_slice(&unit[1].to_le_bytes());
        }
        payload
    }

    #[test]
    fn a_change_record_is_mode_count_then_tags() {
        // Bytes lifted from `33.w3g`: mode 0x01, two units, each tag two little-endian u32s.
        let payload = [
            0x01, 0x02, 0x00, // mode 1, two units
            0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, // [3, 1]
            0x07, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, // [7, 1]
        ];
        let change = decode_change_selection(&payload).expect("record");
        assert_eq!(change.mode, SelectionMode::Add);
        assert_eq!(change.units, vec![tag(3, 1), tag(7, 1)]);
        // The same bytes with mode 0x02 are a deselect, and the mode byte is the only difference.
        let mut deselect = payload;
        deselect[0] = 0x02;
        assert_eq!(
            decode_change_selection(&deselect).expect("record").mode,
            SelectionMode::Deselect
        );
        // A count that the payload cannot fill is a truncated record, not a zero-unit one.
        assert_eq!(decode_change_selection(&[0x01, 0x05, 0x00, 0x01]), None);
        assert_eq!(decode_change_selection(&[]), None);
    }

    #[test]
    fn a_group_record_is_group_count_then_tags() {
        let mut payload = vec![0x02];
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(
            &tag(11, 0)
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .collect::<Vec<u8>>(),
        );
        let assign = decode_group_assignment(&payload).expect("record");
        assert_eq!(assign.group, 2);
        assert_eq!(assign.units, vec![tag(11, 0)]);
    }

    #[test]
    fn a_recall_record_is_the_group_and_the_constant_byte() {
        assert_eq!(
            decode_group_recall(&[0x03, 0x03]),
            Some(GroupRecall { group: 3 })
        );
        // The corpus' 16,371 recalls all carry 0x03 there; anything else is not a recall.
        assert_eq!(decode_group_recall(&[0x03, 0x00]), None);
        assert_eq!(decode_group_recall(&[0x03]), None);
    }

    #[test]
    fn mode_bytes_round_trip_and_an_unknown_one_is_kept() {
        assert_eq!(SelectionMode::from_byte(0x01), SelectionMode::Add);
        assert_eq!(SelectionMode::from_byte(0x02), SelectionMode::Deselect);
        assert_eq!(SelectionMode::from_byte(0x07), SelectionMode::Unknown(7));
        for mode in [
            SelectionMode::Add,
            SelectionMode::Deselect,
            SelectionMode::Unknown(9),
        ] {
            assert_eq!(SelectionMode::from_byte(mode.as_byte()), mode);
        }
    }

    fn change(mode: u8, units: &[NetTag]) -> Action {
        Action::ChangeSelection {
            select_mode: mode,
            number_units: units.len() as u16,
            units: units.to_vec(),
        }
    }

    #[test]
    fn a_deselect_record_takes_units_back_out() {
        let mut tracker = SelectionTracker::new();
        assert!(tracker.apply(1, &change(0x01, &[tag(1, 0), tag(2, 0), tag(3, 0)])));
        assert_eq!(tracker.selection(1), &[tag(1, 0), tag(2, 0), tag(3, 0)]);
        tracker.apply(1, &change(0x02, &[tag(2, 0)]));
        assert_eq!(tracker.selection(1), &[tag(1, 0), tag(3, 0)]);
        tracker.apply(1, &change(0x02, &[tag(1, 0), tag(3, 0)]));
        assert!(
            tracker.selection(1).is_empty(),
            "an emptied selection is dropped"
        );
        // A deselect of a unit that is not selected is a no-op, which is what a replace looks like
        // when the client has already sent the add of the new set.
        tracker.apply(1, &change(0x01, &[tag(4, 0)]));
        tracker.apply(1, &change(0x02, &[tag(5, 0)]));
        assert_eq!(tracker.selection(1), &[tag(4, 0)]);
    }

    #[test]
    fn a_single_unit_click_adds_and_the_follower_deselects_the_old_one() {
        // The corpus' dominant pattern: 0x1b (click a new unit), then a one-unit 0x16 mode 2 that
        // names the unit selected before it (9,465 of 11,001 pairs name a different unit).
        let mut tracker = SelectionTracker::new();
        tracker.apply(2, &change(0x01, &[tag(10, 1)]));
        let click = |unit: NetTag| Action::SelectUnit { object: unit };
        tracker.apply(2, &click(tag(20, 1)));
        assert_eq!(tracker.selection(2), &[tag(10, 1), tag(20, 1)]);
        tracker.apply(2, &change(0x02, &[tag(10, 1)]));
        assert_eq!(
            tracker.selection(2),
            &[tag(20, 1)],
            "one unit left, the clicked one"
        );
        // Clicking the unit that is already selected changes nothing.
        tracker.apply(2, &click(tag(20, 1)));
        assert_eq!(tracker.selection(2), &[tag(20, 1)]);
    }

    #[test]
    fn a_hotkey_group_round_trips_through_assign_and_recall() {
        let mut tracker = SelectionTracker::new();
        tracker.apply(1, &change(0x01, &[tag(1, 0), tag(2, 0)]));
        tracker.apply(
            1,
            &Action::AssignGroupHotkey {
                group_number: 3,
                number_units: 2,
                units: vec![tag(1, 0), tag(2, 0)],
            },
        );
        tracker.apply(1, &change(0x02, &[tag(1, 0), tag(2, 0)]));
        assert!(tracker.selection(1).is_empty());
        tracker.apply(1, &Action::SelectGroupHotkey { group_number: 3 });
        assert_eq!(tracker.selection(1), &[tag(1, 0), tag(2, 0)]);
        assert_eq!(tracker.group(1, 3), &[tag(1, 0), tag(2, 0)]);
        // A recall of a group this player never assigned selects nothing.
        tracker.apply(1, &Action::SelectGroupHotkey { group_number: 5 });
        assert!(tracker.selection(1).is_empty());
        let summary = tracker.summary();
        assert_eq!(summary.group_usage(), vec![(3, 1, 1), (5, 0, 1)]);
        assert_eq!(summary.changes(), 2);
        assert_eq!(summary.units_seen, 2);
    }

    #[test]
    fn a_subgroup_tab_leaves_the_set_alone() {
        let mut tracker = SelectionTracker::new();
        tracker.apply(1, &change(0x01, &[tag(1, 0), tag(2, 0)]));
        tracker.apply(
            1,
            &Action::SelectSubgroup {
                item_id: *b"u000",
                object: tag(2, 0),
            },
        );
        tracker.apply(1, &Action::PreSubselection);
        assert_eq!(tracker.selection(1), &[tag(1, 0), tag(2, 0)]);
        assert_eq!(tracker.summary().subgroup_switches, 1);
    }

    #[test]
    fn each_player_keeps_its_own_selection() {
        let mut tracker = SelectionTracker::new();
        tracker.apply(1, &change(0x01, &[tag(1, 0)]));
        tracker.apply(2, &change(0x01, &[tag(2, 0)]));
        assert_eq!(tracker.selection(1), &[tag(1, 0)]);
        assert_eq!(tracker.selection(2), &[tag(2, 0)]);
        assert!(tracker.selection(3).is_empty());
        // A group assigned by player 1 is not player 2's.
        tracker.apply(
            1,
            &Action::AssignGroupHotkey {
                group_number: 1,
                number_units: 1,
                units: vec![tag(1, 0)],
            },
        );
        tracker.apply(2, &Action::SelectGroupHotkey { group_number: 1 });
        assert!(tracker.selection(2).is_empty());
    }

    #[test]
    fn the_guard_caps_a_selection_a_corrupt_record_could_inflate() {
        let mut tracker = SelectionTracker::new();
        let many: Vec<NetTag> = (0..(MAX_SELECTION_UNITS as u32 + 20))
            .map(|index| tag(index, 0))
            .collect();
        tracker.apply(1, &change(0x01, &many));
        assert_eq!(tracker.selection(1).len(), MAX_SELECTION_UNITS);
        assert_eq!(tracker.summary().max_selection, MAX_SELECTION_UNITS);
    }

    #[test]
    fn the_report_lines_say_what_the_stream_did() {
        let mut summary = SelectionSummary::default();
        summary.mode_add = 3;
        summary.mode_deselect = 2;
        summary.subgroup_switches = 1;
        summary.single_selects = 4;
        summary.units_seen = 7;
        summary.max_selection = 5;
        summary.group_assignments.insert(1, 2);
        summary.group_recalls.insert(1, 3);
        summary.group_assignments.insert(0, 5);
        let report = AttributionReport {
            records: 10,
            attributed: 9,
            numeric_records: 8,
            numeric_attributed: 8,
            presses: 4,
            press_with_selection: 3,
            press_source_inside: 3,
        };
        let lines = report_lines(&summary, &report);
        assert_eq!(
            lines[0],
            "selection_stream: changes=5 add=3 deselect=2 unknown=0 subgroup_switches=1 single_selects=4 distinct_units=7 max_selection=5"
        );
        assert_eq!(
            lines[1],
            "selection_groups (group:assigned/recalled): g0:5/0 g1:2/3"
        );
        assert_eq!(
            lines[2],
            "order_attribution: records=10 attributed=9 (0.9000) numeric=8 numeric_attributed=8 (1.0000)"
        );
        assert_eq!(
            lines[3],
            "press_attribution: presses=4 with_selection=3 source_in_selection=3 (0.7500)"
        );
        // An empty corpus reports zeroes rather than dividing by zero.
        let empty = report_lines(&SelectionSummary::default(), &AttributionReport::default());
        assert!(empty[2].ends_with("attributed=0 (0.0000) numeric=0 numeric_attributed=0 (0.0000)"));
    }

    #[test]
    fn an_order_action_is_not_a_selection_action() {
        let order = Action::UnitBuildingAbilityNoParams {
            ability_flags: 0x0011,
            order_id: [b'F', b'6', b'0', b'h'],
        };
        assert!(!SelectionTracker::new().apply(1, &order));
        assert!(selection_action(&order).is_none());
        assert_eq!(
            selection_action(&change(0x01, &[])),
            Some(SelectionAction::Change(SelectionChange {
                mode: SelectionMode::Add,
                units: Vec::new(),
            }))
        );
    }
}
