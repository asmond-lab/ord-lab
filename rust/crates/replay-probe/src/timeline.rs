//! `.w3g` order timeline extraction: game time, player slot and order id per command.
//!
//! A replay cannot be replayed step by step in this simulator (the map reads the engine RNG and a
//! `.w3g` does not carry that seed), but the **order log** is time-stamped and player-stamped, and
//! that is the signal a behaviour-cloning trainer needs: what a real clearer ordered, when, and in
//! what order. This module only extracts; it applies no policy and no round arithmetic, so the
//! round buckets stay in one place (`or_ordr_learn::bc`).
//!
//! # What counts as an order
//!
//! Three shapes carry an order id in a Warcraft III replay:
//!
//! * `0x10`/`0x11`/`0x12` — `UnitBuildingAbility*`, whose `order_id` is either a fourcc (a shop,
//!   research or item rawcode) or a **numeric order id** (`0xD0000 + n`: `smart`, `attack`, `stop`,
//!   `holdposition`, and the map's ability orders). The position-bearing arms also carry the target
//!   point, which [`OrderEvent::target`] keeps;
//! * `0x13` — `GiveItemToUnit`, same `order_id` shape;
//! * `0x7A` — the right-click/order card. `w3grs` keeps it as an [`Action::OpaqueDroppedAction`]
//!   with its payload intact, and the payload packs `u32 x, u32 y` before the order fourcc, so the
//!   fourcc is found by scanning printable 4-byte windows instead of reading a fixed offset.
//!   `replay-probe`'s tally mode has always done this, but the committed corpus
//!   (`replays/nightmare_isekai_clears/`, 15 files) holds **no** `0x7A` record at all: every order
//!   there arrives through `0x10` (a no-target order) or `0x7B` (a command-card press), so this arm
//!   is kept for the corpora that do carry the payload scan and contributes 0 orders here. See
//!   `rust/notes/REPLAY_BC_20261115.md` §10 for the measured opcode table and §11 for the
//!   numeric-order decode.
//!
//! `0x7B` is read twice, for two different things: its `order_id` is a purchase rawcode and becomes
//! an [`OrderEvent`] like any other named order, and its `ability_id` is the button that was pressed
//! and becomes a [`CommandCardPress`]. The press keeps the id so nothing is lost, but a numeric
//! `order_id` in a press is **not** added to [`RawTimeline::events`]: measured on the corpus, 13,552
//! of the 26,176 presses sit at the same timestamp, slot and order id as an `0x10`/`0x11`/`0x12`
//! record, so counting both arms would count those orders twice. The action records are the engine's
//! own game actions and are the arm the timeline takes for numeric orders (§11).
//!
//! Two order-bearing records this module does not read: `0x14`/`0x15`, the two-target-position
//! variants, whose `order_id1`/`order_id2` are dropped. They are absent from the committed corpus
//! (0 records), so nothing is lost there today; a corpus that issues them would need the pair read
//! the same way the single-target variants are.
//!
//! # Fourcc ids
//!
//! A fourcc is kept only when it is shaped like a rawcode (`h`/`H` + three alphanumerics, or
//! `R` + a digit + two alphanumerics): the payload scan sees coordinate bytes, and an unfiltered scan
//! turns them into thousands of fake orders. That filter is unchanged, so the corpus' 10,111
//! shop/research orders extract exactly as they did before numeric decoding existed.
//!
//! # Numeric ids
//!
//! The four bytes in the order-id slot are a **little-endian `u32`**. For a named order the engine
//! stores the fourcc reversed (`F 6 0 h` = `h06F`), and for a standard order it stores
//! `0x000D0000 + n`, which on disk is `NN 00 0D 00`: the byte pattern §10 saw. Reading the slot as
//! `u32::from_le_bytes` therefore gives `0xD0000 + n` directly, and any id whose high half is
//! `0x000D` is numeric rather than fourcc-shaped. [`numeric_order_name`] names the ids whose name is
//! established by two public order lists (see [`NUMERIC_ORDERS`]); an id outside that table is still
//! kept, labelled `num:0x000d0123`, so the extraction never silently drops one.
//!
//! # Who was ordered
//!
//! None of the records above says *which unit* was ordered. That is the selection stream's job:
//! [`crate::selection`] replays every player's selection in command order, and every event this
//! module keeps carries the set that was current when it was issued as
//! [`OrderEvent::selected_units`] (and [`CommandCardPress::selected_units`] for a press).
//! Measured on the corpus, this attributes **all 40,019** numeric order records (**all 44,379**
//! records on the three arms, the 4,360 rawcode ones included) and **all 18,763** presses with a
//! non-zero ability id; the press' own `source_unit_tag` is inside the tracked selection for every
//! one of them, which is the check that the tracker is not merely permissive
//! (`rust/notes/REPLAY_BC_20261115.md` §12). The set is per player: a player's records only ever
//! see that player's selection.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use w3grs::action::Action;
use w3grs::game_data::GameDataBlock;

use crate::selection::{NetTag, SelectionSummary, SelectionTracker};

/// `normalized_opcode` of the dropped right-click/order-card action.
pub const ORDER_OPCODE: u8 = 122;

/// Base of the engine's numeric order ids: a numeric id is `NUMERIC_ORDER_BASE + n`.
pub const NUMERIC_ORDER_BASE: u32 = 0x000D_0000;

/// The numeric order ids this corpus issues, plus the standard unit-order block every Warcraft III
/// replay can carry.
///
/// Two independent public lists agree on this block:
///
/// * the Hive Workshop order-id list (WaterKnight, 2023, extended since), which was compiled by
///   issuing orders in game and reading `GetIssuedOrderId`/`OrderId2String`, so its `order string`
///   column is the game's own;
/// * the engine-derived constant table in `WarRaft/Order` (`data/_orders_hex.txt`), which names the
///   same ids `ORDER_SMART`, `ORDER_STOP`, `ORDER_ATTACK`, `ORDER_MOVE`, `ORDER_HOLDPOS`, ...
///
/// A name here is the order string the game itself reports (`OrderId2String`), in the list's own
/// lower-case spelling. Where the two lists disagree on what an id is (`0xD0006`, `0xD0007`,
/// `0xD0013`, `0xD001A`) the id is left out rather than guessed, and [`numeric_order_name`] falls
/// back to `num:0x...` for it. Entries above the standard block are the ability orders the corpus
/// actually issued; their counts are in `rust/notes/REPLAY_BC_20261115.md` §11.
pub const NUMERIC_ORDERS: &[(u32, &str)] = &[
    // The standard block, from both lists.
    (0x000D_0002, "rally"),
    (0x000D_0003, "smart"),
    (0x000D_0004, "stop"),
    (0x000D_0008, "cancel_build"),
    (0x000D_000C, "setrally"),
    (0x000D_000D, "getitem"),
    (0x000D_000F, "attack"),
    (0x000D_0010, "attackground"),
    (0x000D_0011, "attackonce"),
    (0x000D_0012, "move"),
    (0x000D_0014, "AImove"),
    (0x000D_0016, "patrol"),
    (0x000D_0019, "holdposition"),
    // The ability orders the corpus issued (Hive's `order string`, `num:` when it has none).
    (0x000D_0059, "dispel"),
    (0x000D_0062, "innerfire"),
    (0x000D_0064, "innerfireoff"),
    (0x000D_0068, "militia"),
    (0x000D_0079, "blizzard"),
    (0x000D_007F, "thunderbolt"),
    (0x000D_0080, "thunderclap"),
    (0x000D_0081, "waterelemental"),
    (0x000D_0099, "earthquake"),
    (0x000D_009B, "mirrorimage"),
    (0x000D_009E, "spiritwolf"),
    (0x000D_009F, "stomp"),
    (0x000D_00A3, "ambush"),
    (0x000D_00C0, "rejuvination"),
    (0x000D_00C1, "renew"),
    (0x000D_00C4, "roar"),
    (0x000D_00D4, "metamorphosis"),
    (0x000D_00D8, "tranquility"),
    (0x000D_00D9, "acolyteharvest"),
    (0x000D_00DA, "antimagicshell"),
    (0x000D_00DC, "cannibalize"),
    (0x000D_00DD, "cripple"),
    (0x000D_00F1, "unholyfrenzy"),
    (0x000D_0106, "fingerofdeath"),
    (0x000D_0107, "firebolt"),
    (0x000D_0108, "inferno"),
    // `AIta`/`AIta`: the item/area detection order. Hive's `order string` column is empty for it and
    // WarRaft names it `ORDER_ITEM_DETECT_AOE`, so it is `num:`-labelled with that name.
    (0x000D_012E, "num:item_detect_aoe"),
    (0x000D_01F9, "cloudoffog"),
    (0x000D_0200, "magicleash"),
    (0x000D_0206, "banish"),
    (0x000D_0209, "summonphoenix"),
    (0x000D_022D, "blink"),
    (0x000D_022E, "fanofknives"),
    (0x000D_022F, "shadowstrike"),
    (0x000D_0231, "absorb"),
    (0x000D_025A, "shadowsight"),
    (0x000D_0265, "charm"),
    (0x000D_026C, "howlofterror"),
    (0x000D_026F, "monsoon"),
    (0x000D_0270, "silence"),
    (0x000D_0272, "summongrizzly"),
    (0x000D_0280, "num:spellbook"),
    (0x000D_02AC, "clusterrockets"),
    (0x000D_02B6, "acidbomb"),
    (0x000D_02BF, "incineratearrowon"),
];

/// The name of a numeric order id, or `None` for one the table does not cover.
pub fn numeric_order_name(id: u32) -> Option<&'static str> {
    NUMERIC_ORDERS
        .binary_search_by_key(&id, |(candidate, _)| *candidate)
        .ok()
        .map(|index| NUMERIC_ORDERS[index].1)
}

/// Exact-match `ocF` player chat triggers (`war3map-recovered.j:81149-81159`) that set `pI` to a
/// non-`w3a` combination recipe rawcode (`YY..`, `IF..`, `TR..`, `IM..`, `ET..`) and invoke
/// `l0t()`.
///
/// Warcraft III's `TriggerRegisterPlayerChatEvent` matches case-insensitively (e.g. both
/// `"해적왕골D로져"` and `"해적왕골d로져"` fire `lfo` -> `IM01`), so keys are stored lowercased and
/// sorted in UTF-8 byte order for binary search via [`decode_chat_fusion`].
///
/// The Custom UI Combination Helper (`xcF` at `war3map-recovered.j:4038-4045`) executes
/// `ParseTags(LoadStr(b, pI, 12))` locally — which for `YY..`, `IF..`, `TR..`, `IM..`, and `ET..`
/// calls `ForceUICancel()` + `ForceUIKey(...)` to type one of these exact chat strings into the
/// player's chat box, emitting `Action::MapTriggerChatCommand` (`0x60`) in `.w3g` replays!
pub const OCF_CHAT_FUSIONS: &[(&str, &str)] = &[
    ("ace", "IF06"),
    ("ace et", "ET11"),
    ("akainu", "YY15"),
    ("akainu tr", "TR18"),
    ("aokiji", "YY20"),
    ("aokiji tr", "TR24"),
    ("baratie", "YY09"),
    ("bigmom im", "IM05"),
    ("blackmaria", "IF04"),
    ("bonkurei", "YY10"),
    ("bonney tr", "TR21"),
    ("brook tr", "TR12"),
    ("buggy et", "ET05"),
    ("bullet im", "IM12"),
    ("burgess", "IF05"),
    ("carrot", "YY18"),
    ("cavendish et", "ET09"),
    ("chopper tr", "TR23"),
    ("decken", "YY08"),
    ("dragon im", "IM04"),
    ("franky tr", "TR27"),
    ("fujitora tr", "TR28"),
    ("gaban im", "IM07"),
    ("garp im", "IM03"),
    ("hancock et", "ET06"),
    ("hawkins tr", "TR10"),
    ("ivankov", "YY16"),
    ("jinbe tr", "TR22"),
    ("joker tr", "TR04"),
    ("kaido im", "IM11"),
    ("kid tr", "TR25"),
    ("kiku", "YY22"),
    ("killer", "YY23"),
    ("kizaru tr", "TR11"),
    ("koala", "IF01"),
    ("koby tr", "TR29"),
    ("law tr", "TR26"),
    ("lucci tr", "TR05"),
    ("luffy tr", "TR09"),
    ("maxim", "YY01"),
    ("mihawk", "YY17"),
    ("mihawk et", "ET08"),
    ("mobydick", "YY07"),
    ("nami tr", "TR01"),
    ("newgate im", "IM09"),
    ("nika et", "ET02"),
    ("oden et", "ET10"),
    ("perona", "IF02"),
    ("queen", "IF03"),
    ("rayleigh im", "IM08"),
    ("rebecca", "YY05"),
    ("redforce", "YY04"),
    ("robin tr", "TR02"),
    ("roger im", "IM01"),
    ("ryokugyu", "YY06"),
    ("ryokugyu tr", "TR17"),
    ("ryuma", "YY02"),
    ("ryuma et", "ET04"),
    ("sabo", "YY11"),
    ("sabo tr", "TR13"),
    ("sanji tr", "TR14"),
    ("sengoku im", "IM06"),
    ("shanks tr", "TR15"),
    ("shiki im", "IM02"),
    ("shirahoshi tr", "TR16"),
    ("shiryu", "YY14"),
    ("snakeman tr", "TR07"),
    ("stussy", "YY13"),
    ("sunny", "YY12"),
    ("tashigi tr", "TR03"),
    ("teach tr", "TR08"),
    ("tesoro et", "ET12"),
    ("tiger", "YY25"),
    ("u-ta et", "ET07"),
    ("usopp tr", "TR20"),
    ("vegapunk tr", "TR30"),
    ("vergo", "YY03"),
    ("vivi et", "ET01"),
    ("yamato tr", "TR19"),
    ("z im", "IM10"),
    ("zoro tr", "TR06"),
    ("검은정의를좇는하얀새", "TR05"),
    ("검호조합", "YY17"),
    ("고스트프린세스", "IF02"),
    ("괴력의챔피언", "IF05"),
    ("괴물의후계자", "IM12"),
    ("날씨는맑음", "TR01"),
    ("다섯번째황제", "TR07"),
    ("대해적흰수염", "IM09"),
    ("레드포스호조합", "YY04"),
    ("레베카조합", "YY05"),
    ("료쿠규조합", "YY06"),
    ("류마조합", "YY02"),
    ("매의눈미호크", "ET08"),
    ("명왕실버즈레일리", "IM08"),
    ("모비딕호조합", "YY07"),
    ("무적의아이언파이러츠", "TR27"),
    ("바다의전사", "TR20"),
    ("바다의협객", "TR22"),
    ("반더데켄조합", "YY08"),
    ("발라티에조합", "YY09"),
    ("방주맥심조합", "YY01"),
    ("백개의심장을바친자", "TR26"),
    ("백수의제왕카이도", "IM11"),
    ("베르고조합", "YY03"),
    ("봉쿠레조합", "YY10"),
    ("부처님센고쿠", "IM06"),
    ("분노하는맹호", "TR28"),
    ("사보조합", "YY11"),
    ("산먹깨비", "IM07"),
    ("세계의가희", "ET07"),
    ("세계최고의과학자", "TR30"),
    ("소울킹", "TR12"),
    ("순록의사!", "TR23"),
    ("스튜시조합", "YY13"),
    ("시류조합", "YY14"),
    ("신념의흑완제트", "IM10"),
    ("신세대의이단아", "TR25"),
    ("신해군대장초록소", "TR17"),
    ("써니호조합", "YY12"),
    ("아마존릴리의여제", "ET06"),
    ("아오키지조합", "YY20"),
    ("아카이누조합", "YY15"),
    ("악마의자식", "TR02"),
    ("어둠의조커", "TR04"),
    ("역재의사이보그", "IF03"),
    ("오니히메", "TR19"),
    ("운명의마술사", "TR10"),
    ("이완코브조합", "YY16"),
    ("일그러진미래", "TR21"),
    ("전설의사무라이", "ET04"),
    ("전해군대장푸른꿩", "TR24"),
    ("정상해전종결자", "TR15"),
    ("지옥에서돌아온자", "TR14"),
    ("참된호걸", "ET10"),
    ("천냥광대", "ET05"),
    ("천신금사자시키", "IM02"),
    ("최강의검사", "TR06"),
    ("최고의엔터테이너", "ET12"),
    ("치밀하고비열한어둠", "TR08"),
    ("캐럿조합", "YY18"),
    ("키쿠조합", "YY22"),
    ("킬러조합", "YY23"),
    ("탐식의강철풍선", "IM05"),
    ("태양의신", "ET02"),
    ("파이러츠왕녀", "ET01"),
    ("폭풍을몰아오는바람", "IM04"),
    ("피셔타이거조합", "YY25"),
    ("해군대장노란원숭이", "TR11"),
    ("해군영웅거프", "IM03"),
    ("해군원수붉은개", "TR18"),
    ("해군의미래", "TR29"),
    ("해군의홍일점", "TR03"),
    ("해왕류를다스리는인어공주", "TR16"),
    ("해적왕골d로져", "IM01"),
    ("해적왕의아들", "IF06"),
    ("해적왕이될사나이", "TR09"),
    ("해적왕자", "ET09"),
    ("혁명군대리사범", "IF01"),
    ("혁명군참모총장", "TR13"),
    ("화권의에이스", "ET11"),
    ("환혹의마리아네트", "IF04"),
];

/// Decode an `ocF` player chat string (`0x60` `MapTriggerChatCommand` or `0x20`
/// `PlayerChatMessage`) into its map recipe rawcode (`YY..`, `IF..`, `TR..`, `IM..`, `ET..`).
pub fn decode_chat_fusion(text: &str) -> Option<&'static str> {
    let lowered = text.to_lowercase();
    OCF_CHAT_FUSIONS
        .binary_search_by_key(&lowered.as_str(), |(candidate, _)| *candidate)
        .ok()
        .map(|index| OCF_CHAT_FUSIONS[index].1)
}

/// Decode an `Action::BlzSync` (`0x78`) `(identifier, value)` pair into a canonical sync order key
/// when the map's `AcF` (`BlzTriggerRegisterPlayerSyncEvent`, `war3map-recovered.j:4049-4053`)
/// binds it to an in-episode gameplay trigger:
///
/// * `NAVI_1IDX` (`"1".."3"`, `HPo` `:14555`, `:82725`) -> `"NAVI_1IDX:1..3"` (`UPo` navigation);
/// * `NAVI_2IDX` (`"1".."3"`, `qPo` `:65569`, `:82727`) -> `"NAVI_2IDX:1..3"` (`gPo` navigation);
/// * `NAVI_3IDX` (`"1".."3"`, `oLo` `:62805`, `:82729`) -> `"NAVI_3IDX:1..3"` (`PPo` navigation);
/// * `NAVI_4IDX` (`"1".."3"`, `ILo` `:15968`, `:82731`) -> `"NAVI_4IDX:1..3"` (`CPo` navigation);
/// * `NAVI_5IDX` (`ALo` `:5878`, `:82733`) -> `"NAVI_5IDX"` (random navigation);
/// * `QUST_INDX` (`"0".."2"`, `B1t` `:6636`, `:83065`) -> `"QUST_INDX:0..2"` (quest swap).
///
/// Non-gameplay sync prefixes (`CODE_LADD`, `CODE_LOAD`, `CODE_SAVE`, `LogIn`, `CMBT_INDX` UI
/// toggles, `PAGE_INDX`, `UIPD_EBCL`/`TLCL`/`BYTL`/`CBCL`/`SKCL`/`BYCD`, `UIPB_EBCL`, `UIEM_PICK`)
/// return `None`.
pub fn decode_blz_sync(prefix: &str, data: &str) -> Option<String> {
    match (prefix, data) {
        ("NAVI_1IDX" | "NAVI_2IDX" | "NAVI_3IDX" | "NAVI_4IDX", "1" | "2" | "3") => {
            Some(format!("{prefix}:{data}"))
        }
        ("NAVI_5IDX", _) => Some("NAVI_5IDX".to_owned()),
        ("QUST_INDX", "0" | "1" | "2") => Some(format!("QUST_INDX:{data}")),
        _ => None,
    }
}

/// Where an order id came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderId {
    /// A fourcc rawcode (`h06F`, `R000`): a shop, research or item order.
    Rawcode,
    /// A WC3 numeric order id (`0xD0000 + n`); the value is that full id.
    Numeric(u32),
}

/// One order as the replay recorded it.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderEvent {
    /// Game time of the command block the action belongs to (`TimedAction::time_ms`).
    pub time_ms: u32,
    /// The player slot that issued the command.
    pub player_id: u8,
    /// The order's label: its rawcode (`h06F`, `R000`) for a fourcc, else the numeric order's name
    /// (`smart`, `attack`), else `num:0x000d0123` for an id the table does not cover.
    pub order: String,
    /// Which of the two id spaces `order` was decoded from.
    pub id: OrderId,
    /// The target point of a position-bearing arm (`0x11`/`0x12`), in map coordinates.
    pub target: Option<[f32; 2]>,
    /// The object net tag of an object-bearing arm (`0x12`); the game writes
    /// `[u32::MAX; 2]` when the order has no object target (a ground click). This is the *target*
    /// of the order, not the unit that issued it (see `selected_units`).
    pub object: Option<[u32; 2]>,
    /// The units the issuing player had selected when the order was recorded, oldest first
    /// ([`crate::selection`]). Empty only when the player had no selection yet, which never happens
    /// on the corpus (0 of 44,379 order records).
    pub selected_units: Vec<NetTag>,
}

impl OrderEvent {
    /// True when this is a shop/research/item rawcode rather than a unit or ability order.
    pub fn is_rawcode(&self) -> bool {
        matches!(self.id, OrderId::Rawcode)
    }

    /// True when the order carries a map position (the `0x11`/`0x12` arms).
    pub fn has_target(&self) -> bool {
        self.target.is_some()
    }

    /// True when the record was stamped with a unit the player had selected.
    pub fn is_attributed(&self) -> bool {
        !self.selected_units.is_empty()
    }

    /// The one unit under command, when the selection held exactly one: the corpus' single-hero
    /// orders, which are also the only ones a per-unit action token could name.
    pub fn sole_selected_unit(&self) -> Option<NetTag> {
        match self.selected_units.as_slice() {
            [unit] => Some(*unit),
            _ => None,
        }
    }
}

/// One `0x7B` command-card press: the button that was pressed and the object it names.
///
/// The `order_id` of a press is the same id an `0x10`/`0x12` record carries for the same click, so a
/// press is evidence of *which button* issued an order, not a second order of its own. This is where
/// the map's ability presses live (§10: 18,763 with a non-zero `ability_id`, 232 distinct).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandCardPress {
    /// Game time of the command block the press belongs to.
    pub time_ms: u32,
    /// The player slot that pressed.
    pub player_id: u8,
    /// Net tag of the unit the command card belongs to.
    pub source_unit_tag: [u32; 2],
    /// The pressed button's fourcc (`Aque`, `Asel`, `A05D`), or `None` when the field is all zeros.
    pub ability_id: Option<String>,
    /// The press' `order_id` when it decodes as a fourcc rawcode (`h06F`, `R000`).
    pub order: Option<String>,
    /// The units the pressing player had selected, oldest first. The press' own
    /// [`Self::source_unit_tag`] is inside this set on every corpus press.
    pub selected_units: Vec<NetTag>,
}

/// One `0x78` (`Action::BlzSync`) synchronized UI/trigger payload (`BlzSendSyncData`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEvent {
    pub time_ms: u32,
    pub player_id: u8,
    pub prefix: String,
    pub data: String,
}

/// One `0x60` (`Action::MapTriggerChatCommand`) map-trigger chat action recorded when a player's
/// chat matches a `TriggerRegisterPlayerChatEvent` (`ocF`). Present in both single-player and
/// multiplayer replays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerChatEvent {
    pub time_ms: u32,
    pub player_id: u8,
    pub command: String,
}

/// One `0x20` (`GameDataBlock::PlayerChatMessage`) multiplayer chat message block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessageEvent {
    pub time_ms: u32,
    pub player_id: u8,
    pub mode: u32,
    pub message: String,
}

/// Every order one replay holds, in command order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawTimeline {
    /// The file this came from, as given to [`parse_bytes`].
    pub source: String,
    pub events: Vec<OrderEvent>,
    /// Every `0x7B` command-card press, kept beside the orders so the button behind an order is not
    /// lost (the press' own `order_id` is not in `events` when it is numeric; see the module docs).
    pub presses: Vec<CommandCardPress>,
    /// Every `0x78` `Action::BlzSync` record (`BlzSendSyncData` -> `BlzTriggerRegisterPlayerSyncEvent`).
    pub syncs: Vec<SyncEvent>,
    /// Every `0x60` `Action::MapTriggerChatCommand` record (`TriggerRegisterPlayerChatEvent`).
    pub trigger_chats: Vec<TriggerChatEvent>,
    /// Every `0x20` `GameDataBlock::PlayerChatMessage` block.
    pub chat_messages: Vec<ChatMessageEvent>,
    /// What the selection stream did in this file ([`crate::selection`]).
    pub selection: SelectionSummary,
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

    /// Only the shop/research/item rawcode orders: the set `or-ordr-learn`'s order table can name.
    pub fn named_orders(&self) -> impl Iterator<Item = &OrderEvent> {
        self.events.iter().filter(|event| event.is_rawcode())
    }

    /// Only the numeric (unit and ability) orders.
    pub fn numeric_orders(&self) -> impl Iterator<Item = &OrderEvent> {
        self.events
            .iter()
            .filter(|event| matches!(event.id, OrderId::Numeric(_)))
    }

    /// Each numeric order's label with how often it was issued, most first.
    pub fn numeric_order_counts(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for event in self.numeric_orders() {
            *counts.entry(event.order.clone()).or_insert(0) += 1;
        }
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
    }

    /// Each pressed ability with how often it was pressed, most first.
    pub fn ability_counts(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for press in &self.presses {
            let Some(ability) = &press.ability_id else {
                continue;
            };
            *counts.entry(ability.clone()).or_insert(0) += 1;
        }
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
    }

    /// The pressed abilities as order rows of their own: `(time_ms, player_id, ability_id)`.
    ///
    /// This is the channel a behaviour-cloning timeline needs to carry a cast at all. §12.4 of
    /// `rust/notes/REPLAY_BC_20261115.md` turns the 18,763 presses into 2,813 that name a simulator
    /// action once the handler table is consulted; the probe cannot consult it (it holds no action
    /// vocabulary), so this returns **every** press with an ability id and leaves the selection to the
    /// caller.
    ///
    /// A press whose own `order` is a rawcode is **not** returned: that click already appears in
    /// [`Self::events`] as the shop/research order it issued (`Asel`→`h06F`, `Aque`→`R008`), so
    /// emitting it again would count one click twice. Only the presses whose order slot is numeric or
    /// zero — the ability casts — have no event of their own.
    pub fn ability_orders(&self) -> Vec<(u32, u8, String)> {
        self.presses
            .iter()
            .filter(|press| press.order.is_none())
            .filter_map(|press| {
                press
                    .ability_id
                    .as_ref()
                    .map(|ability| (press.time_ms, press.player_id, ability.clone()))
            })
            .collect()
    }

    /// Decoded `ocF` chat-trigger combination orders: `(time_ms, player_id, recipe_rawcode)`
    /// (`YY..`, `IF..`, `TR..`, `IM..`, `ET..`).
    ///
    /// Primary source is `0x60` (`Action::MapTriggerChatCommand`), which Warcraft III records in
    /// both single-player and multiplayer replays whenever a chat string fires an `ocF` trigger.
    /// `0x20` (`PlayerChatMessage`) is consulted only as a fallback when no matching `0x60` event
    /// for `(player_id, recipe)` occurred within `±1_000 ms`, deduplicating `0x20` multiplayer
    /// echoes within `200 ms`.
    pub fn chat_fusion_orders(&self) -> Vec<(u32, u8, String)> {
        let mut out: Vec<(u32, u8, String)> = self
            .trigger_chats
            .iter()
            .filter_map(|chat| {
                decode_chat_fusion(&chat.command)
                    .map(|recipe| (chat.time_ms, chat.player_id, recipe.to_owned()))
            })
            .collect();
        let mcc_len = out.len();
        let mut last_chat_only: Option<(u32, u8, &'static str)> = None;
        for msg in &self.chat_messages {
            let Some(recipe) = decode_chat_fusion(&msg.message) else {
                continue;
            };
            let covered_by_mcc = out[..mcc_len].iter().any(|(t, p, r)| {
                *p == msg.player_id && r == recipe && t.abs_diff(msg.time_ms) <= 1_000
            });
            if covered_by_mcc {
                continue;
            }
            if let Some((prev_t, prev_p, prev_r)) = last_chat_only {
                if prev_p == msg.player_id
                    && prev_r == recipe
                    && msg.time_ms.saturating_sub(prev_t) <= 200
                {
                    continue;
                }
            }
            last_chat_only = Some((msg.time_ms, msg.player_id, recipe));
            out.push((msg.time_ms, msg.player_id, recipe.to_owned()));
        }
        out.sort_by_key(|(time_ms, _, _)| *time_ms);
        out
    }

    /// Decoded gameplay `Action::BlzSync` (`0x78`) orders: `(time_ms, player_id, sync_key)`
    /// (`NAVI_1IDX:1..3`, `NAVI_2IDX:1..3`, `NAVI_3IDX:1..3`, `NAVI_4IDX:1..3`, `NAVI_5IDX`,
    /// `QUST_INDX:0..2`).
    pub fn sync_orders(&self) -> Vec<(u32, u8, String)> {
        self.syncs
            .iter()
            .filter_map(|sync| {
                decode_blz_sync(&sync.prefix, &sync.data)
                    .map(|key| (sync.time_ms, sync.player_id, key))
            })
            .collect()
    }

    /// Combined `ocF` chat-fusion orders and gameplay `BlzSync` orders in chronological order.
    pub fn trigger_orders(&self) -> Vec<(u32, u8, String)> {
        let mut out = self.chat_fusion_orders();
        out.extend(self.sync_orders());
        out.sort_by_key(|(time_ms, _, _)| *time_ms);
        out
    }

    /// Counts of `Action::BlzSync` prefixes in this file, most frequent first.
    pub fn blz_sync_counts(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for sync in &self.syncs {
            *counts.entry(sync.prefix.clone()).or_insert(0) += 1;
        }
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
    }

    /// How many of this file's numeric (unit and ability) order records carry the issuing player's
    /// selection: `(records, attributed, sole_unit)`.
    ///
    /// The rawcode4 orders (shop/research) are stamped the same way and counted by
    /// [`Self::order_attribution`]; this narrows to the records §11 decoded, which is what a
    /// per-unit action token would have to be built from.
    ///
    /// `sole_unit` counts the ones whose selection held exactly one unit.
    pub fn numeric_order_attribution(&self) -> (usize, usize, usize) {
        let mut records = 0;
        let mut attributed = 0;
        let mut sole = 0;
        for event in self.numeric_orders() {
            records += 1;
            if event.is_attributed() {
                attributed += 1;
            }
            if event.sole_selected_unit().is_some() {
                sole += 1;
            }
        }
        (records, attributed, sole)
    }

    /// How many of this file's order records carry the issuing player's selection: `(orders,
    /// attributed, sole_unit)`.
    ///
    /// This is every event in [`Self::events`]: the numeric unit/ability orders and the rawcode
    /// shop/research ones, both of which a selected unit issued.
    ///
    /// `sole_unit` counts the ones whose selection held exactly one unit, which is the set a
    /// per-unit action token (`move:<uid>:...`, `recycle:<uid>`) could name.
    pub fn order_attribution(&self) -> (usize, usize, usize) {
        let orders = self.events.len();
        let attributed = self
            .events
            .iter()
            .filter(|event| event.is_attributed())
            .count();
        let sole = self
            .events
            .iter()
            .filter(|event| event.sole_selected_unit().is_some())
            .count();
        (orders, attributed, sole)
    }

    /// How many of this file's presses sit inside the selection the tracker holds: `(presses with
    /// an ability id, ones with a non-empty selection, ones whose own source unit is in it)`.
    ///
    /// The third number is the ground truth: the game fills `source_unit_tag` in itself, so a press
    /// whose source is not in the tracked set is a tracker miss (or a press from a unit that was
    /// never in the selection, e.g. a building the player had not selected).
    pub fn press_attribution(&self) -> (usize, usize, usize) {
        let presses: Vec<&CommandCardPress> = self
            .presses
            .iter()
            .filter(|press| press.ability_id.is_some())
            .collect();
        let with_selection = presses
            .iter()
            .filter(|press| !press.selected_units.is_empty())
            .count();
        let source_inside = presses
            .iter()
            .filter(|press| press.selected_units.contains(&press.source_unit_tag))
            .count();
        (presses.len(), with_selection, source_inside)
    }

    /// Counts of orders by how many units were selected when they were issued; the last bucket is
    /// `MAX_SELECTION_UNITS`+ and absorbs anything above it.
    pub fn selection_size_histogram(&self) -> Vec<(usize, usize)> {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for event in &self.events {
            *counts.entry(event.selected_units.len()).or_insert(0) += 1;
        }
        counts.into_iter().collect()
    }
}

/// Decode a fourcc into the rawcode string the map script uses (`06FA` bytes -> `h06FA` minus the
/// leading `h` of the id, i.e. the bytes are stored reversed).
pub fn fourcc_label(fourcc: &[u8; 4]) -> String {
    fourcc.iter().rev().map(|byte| *byte as char).collect()
}

/// True when a decoded fourcc is shaped like a map rawcode rather than a coordinate fragment.
///
/// `R` covers the numbered research ids (`R` + a digit + two alphanumerics, e.g. `R000`, `R00H`)
/// plus the four `h06S` Lab researches (`Rhra`, `Rhfc`, `Rhgb`, `Rhpt`); other `R`+letter fourccs
/// remain rejected so coordinate fragments and unmodelled orders do not leak in.
pub fn is_plausible_order(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 4 {
        return false;
    }
    match bytes[0] {
        b'h' | b'H' => bytes[1..].iter().all(|byte| byte.is_ascii_alphanumeric()),
        b'R' => {
            (bytes[1].is_ascii_digit()
                && bytes[2..].iter().all(|byte| byte.is_ascii_alphanumeric()))
                || matches!(raw, "Rhra" | "Rhfc" | "Rhgb" | "Rhpt")
        }
        _ => false,
    }
}

/// The numeric order id an order-id slot holds, or `None` when the slot is not one.
///
/// The slot is a little-endian `u32` (see the module docs): `NN 00 0D 00` is `0xD0000 + NN`.
pub fn numeric_order_id(fourcc: &[u8; 4]) -> Option<u32> {
    let value = u32::from_le_bytes(*fourcc);
    (value >> 16 == NUMERIC_ORDER_BASE >> 16).then_some(value)
}

/// The label for a numeric order id: its order string when the table names it, else `num:0x...`.
pub fn numeric_order_label(id: u32) -> String {
    match numeric_order_name(id) {
        Some(name) => name.to_owned(),
        None => format!("num:{id:#010x}"),
    }
}

/// One parsed action's order id, decoded but not yet stamped with a time: the label, the id space it
/// came from, and the target the record carried.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedOrder {
    pub order: String,
    pub id: OrderId,
    pub target: Option<[f32; 2]>,
    pub object: Option<[u32; 2]>,
}

/// The order a single parsed action names, if it names one: a rawcode, or a numeric order's label.
pub fn order_from_action(action: &Action) -> Option<String> {
    decode_action(action).map(|decoded| decoded.order)
}

/// Decode one parsed action's order id and whatever target the record carries.
pub fn decode_action(action: &Action) -> Option<DecodedOrder> {
    match action {
        Action::UnitBuildingAbilityNoParams { order_id, .. } => decode_slot(order_id, None, None),
        Action::UnitBuildingAbilityTargetPosition {
            order_id, target, ..
        } => decode_slot(order_id, Some(*target), None),
        Action::UnitBuildingAbilityTargetPositionObject {
            order_id,
            target,
            object,
            ..
        } => decode_slot(order_id, Some(*target), Some(*object)),
        Action::GiveItemToUnit {
            order_id, target, ..
        } => decode_slot(order_id, Some(*target), None),
        Action::CommandCardSource { order_id, .. } => decode_slot(order_id, None, None),
        Action::OpaqueDroppedAction {
            normalized_opcode,
            payload,
            ..
        } if *normalized_opcode == ORDER_OPCODE => {
            order_from_payload(payload).map(|order| DecodedOrder {
                order,
                id: OrderId::Rawcode,
                target: None,
                object: None,
            })
        }
        _ => None,
    }
}

/// Decode one order-id slot: a numeric id first (it is a whole `u32`), then a fourcc rawcode.
fn decode_slot(
    fourcc: &[u8; 4],
    target: Option<[f32; 2]>,
    object: Option<[u32; 2]>,
) -> Option<DecodedOrder> {
    if let Some(id) = numeric_order_id(fourcc) {
        return Some(DecodedOrder {
            order: numeric_order_label(id),
            id: OrderId::Numeric(id),
            target,
            object,
        });
    }
    named_order(fourcc).map(|order| DecodedOrder {
        order,
        id: OrderId::Rawcode,
        target,
        object,
    })
}

/// Build the timeline event for one action, if it carries an order id.
///
/// `selected_units` is left empty: [`parse_bytes`] fills it from the selection tracker, which is the
/// only place that knows what the player had selected.
pub fn event_from_action(action: &Action, time_ms: u32, player_id: u8) -> Option<OrderEvent> {
    decode_action(action).map(|decoded| OrderEvent {
        time_ms,
        player_id,
        order: decoded.order,
        id: decoded.id,
        target: decoded.target,
        object: decoded.object,
        selected_units: Vec::new(),
    })
}

/// The command-card press one action records, if it is one.
pub fn press_from_action(action: &Action, time_ms: u32, player_id: u8) -> Option<CommandCardPress> {
    match action {
        Action::CommandCardSource {
            source_unit_tag,
            ability_id,
            order_id,
            ..
        } => Some(CommandCardPress {
            time_ms,
            player_id,
            source_unit_tag: *source_unit_tag,
            ability_id: (*ability_id != [0u8; 4]).then(|| fourcc_label(ability_id)),
            order: named_order(order_id),
            selected_units: Vec::new(),
        }),
        _ => None,
    }
}

/// An ability/order fourcc, kept only when it looks like a rawcode.
///
/// Unmodelled ability-facing ids such as `A0IW` and non-Lab `R`+letter fourccs (`Rhxx`) are
/// rejected on purpose: the simulator has no action for them, and accepting them would put an
/// unmappable order in the label bucket. They are also not what a `0x7B` record carries — its
/// `ability_id` field holds the button and its `order_id` holds the purchase, and this function is
/// only ever given the latter. The four `h06S` Lab researches (`Rhra`, `Rhfc`, `Rhgb`, `Rhpt`) are
/// accepted because the simulator models them as `research:<id>`.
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
    let mut presses = Vec::new();
    let mut syncs = Vec::new();
    let mut trigger_chats = Vec::new();
    let mut chat_messages = Vec::new();
    let mut duration_ms = 0u32;
    let mut time_ms = 0u32;
    let mut tracker = SelectionTracker::new();
    for block in &output.game_data_blocks {
        match block {
            GameDataBlock::Timeslot(timeslot) => {
                time_ms += u32::from(timeslot.time_increment);
                for command in &timeslot.command_blocks {
                    let player_id = command.player_id;
                    for action in &command.actions {
                        duration_ms = duration_ms.max(time_ms);
                        // The selection first: a click and the order it carries arrive in that
                        // order inside one command block, so applying the stream as it is read is
                        // what a player saw.
                        tracker.apply(player_id, action);
                        match action {
                            Action::BlzSync { identifier, value } => {
                                syncs.push(SyncEvent {
                                    time_ms,
                                    player_id,
                                    prefix: identifier.clone(),
                                    data: value.clone(),
                                });
                            }
                            Action::MapTriggerChatCommand { command, .. } => {
                                trigger_chats.push(TriggerChatEvent {
                                    time_ms,
                                    player_id,
                                    command: command.clone(),
                                });
                            }
                            _ => {}
                        }
                        if let Some(mut press) = press_from_action(action, time_ms, player_id) {
                            press.selected_units = tracker.selection(player_id).to_vec();
                            presses.push(press);
                        }
                        let Some(mut event) = event_from_action(action, time_ms, player_id) else {
                            continue;
                        };
                        // A numeric `order_id` on a `0x7B` press repeats an action record at the
                        // same timestamp (see the module docs), so the press contributes its
                        // ability id, never a second order event.
                        if matches!(action, Action::CommandCardSource { .. }) && !event.is_rawcode()
                        {
                            continue;
                        }
                        event.selected_units = tracker.selection(player_id).to_vec();
                        events.push(event);
                    }
                }
            }
            GameDataBlock::PlayerChatMessage(chat) => {
                chat_messages.push(ChatMessageEvent {
                    time_ms,
                    player_id: chat.player_id,
                    mode: chat.mode,
                    message: chat.message.clone(),
                });
            }
            GameDataBlock::LeaveGame(_) => {}
        }
    }
    Ok(RawTimeline {
        source: source.into(),
        events,
        presses,
        syncs,
        trigger_chats,
        chat_messages,
        selection: tracker.summary(),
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

    fn numeric_slot(id: u32) -> [u8; 4] {
        id.to_le_bytes()
    }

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
        assert!(is_plausible_order("Rhra"));
        assert!(is_plausible_order("Rhfc"));
        assert!(is_plausible_order("Rhgb"));
        assert!(is_plausible_order("Rhpt"));
        assert!(!is_plausible_order("Rhxx")); // non-Lab R+letter orders stay rejected
        assert!(!is_plausible_order("Rabc"));
        assert!(!is_plausible_order("A0IW")); // an ability, not a shop/unit order
        assert!(!is_plausible_order("h06"));
        assert!(!is_plausible_order("\u{ac00}ab"));
    }

    #[test]
    fn lab_research_fourccs_decode_as_rawcode_orders() {
        for (raw, le) in [
            ("Rhra", [b'a', b'r', b'h', b'R']),
            ("Rhfc", [b'c', b'f', b'h', b'R']),
            ("Rhgb", [b'b', b'g', b'h', b'R']),
            ("Rhpt", [b't', b'p', b'h', b'R']),
        ] {
            let action = Action::UnitBuildingAbilityNoParams {
                ability_flags: 0x0011,
                order_id: le,
            };
            assert_eq!(order_from_action(&action).as_deref(), Some(raw));
            let event = event_from_action(&action, 10_000, 1).expect("Lab research event");
            assert_eq!(event.order, raw);
            assert!(event.is_rawcode());
        }
        let unmodelled = Action::UnitBuildingAbilityNoParams {
            ability_flags: 0x0011,
            order_id: [b'x', b'x', b'h', b'R'],
        };
        assert_eq!(order_from_action(&unmodelled), None);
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
                    id: OrderId::Rawcode,
                    target: None,
                    object: None,
                    selected_units: Vec::new(),
                },
                OrderEvent {
                    time_ms: 10,
                    player_id: 2,
                    order: "h06F".to_owned(),
                    id: OrderId::Rawcode,
                    target: None,
                    object: None,
                    selected_units: Vec::new(),
                },
                OrderEvent {
                    time_ms: 20,
                    player_id: 2,
                    order: "R000".to_owned(),
                    id: OrderId::Rawcode,
                    target: None,
                    object: None,
                    selected_units: Vec::new(),
                },
            ],
            presses: Vec::new(),
            selection: SelectionSummary::default(),
            duration_ms: 20,
            ..RawTimeline::default()
        };
        assert_eq!(timeline.players().get(&2), Some(&2));
        assert_eq!(timeline.dominant_player(), Some(2));
        assert_eq!(RawTimeline::default().dominant_player(), None);
    }

    #[test]
    fn a_numeric_slot_is_a_little_endian_order_id() {
        // On disk: `NN 00 0D 00`. Read little-endian that is `0xD0000 + NN`.
        assert_eq!(numeric_slot(0x000D_0003), [0x03, 0x00, 0x0D, 0x00]);
        assert_eq!(
            numeric_order_id(&[0x03, 0x00, 0x0D, 0x00]),
            Some(0x000D_0003)
        );
        assert_eq!(
            numeric_order_id(&[0x12, 0x02, 0x0D, 0x00]),
            Some(0x000D_0212)
        );
        // A fourcc and a coordinate pair are not numeric ids.
        assert_eq!(numeric_order_id(&[b'F', b'6', b'0', b'h']), None);
        assert_eq!(numeric_order_id(&[0, 0, 0, 0]), None);
    }

    #[test]
    fn numeric_ids_are_named_and_unknown_ones_keep_their_number() {
        assert_eq!(numeric_order_name(0x000D_0003), Some("smart"));
        assert_eq!(numeric_order_name(0x000D_000F), Some("attack"));
        assert_eq!(numeric_order_name(0x000D_0019), Some("holdposition"));
        assert_eq!(numeric_order_name(0x000D_022D), Some("blink"));
        assert_eq!(numeric_order_name(0x000D_0123), None);
        assert_eq!(numeric_order_label(0x000D_0012), "move");
        assert_eq!(numeric_order_label(0x000D_0123), "num:0x000d0123");
        // The table is sorted, which `numeric_order_name`'s binary search relies on.
        assert!(NUMERIC_ORDERS.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn a_position_order_carries_its_target_and_a_no_param_order_does_not() {
        let position = Action::UnitBuildingAbilityTargetPosition {
            ability_flags: 0x0011,
            order_id: numeric_slot(0x000D_0003),
            target: [-4960.0, 5632.0],
        };
        let event = event_from_action(&position, 19_643, 1).expect("event");
        assert_eq!(event.order, "smart");
        assert_eq!(event.id, OrderId::Numeric(0x000D_0003));
        assert_eq!(event.target, Some([-4960.0, 5632.0]));
        assert_eq!(event.object, None);

        let object = Action::UnitBuildingAbilityTargetPositionObject {
            ability_flags: 0x0011,
            order_id: numeric_slot(0x000D_000F),
            target: [-3456.0, -9696.0],
            object: [25_575, 26_959],
        };
        let event = event_from_action(&object, 21_507, 2).expect("event");
        assert_eq!(event.order, "attack");
        assert_eq!(event.target, Some([-3456.0, -9696.0]));
        assert_eq!(event.object, Some([25_575, 26_959]));

        let ground = Action::UnitBuildingAbilityTargetPositionObject {
            ability_flags: 0x0011,
            order_id: numeric_slot(0x000D_0003),
            target: [1259.8899, 3673.2727],
            object: [u32::MAX; 2],
        };
        let event = event_from_action(&ground, 48_300, 2).expect("event");
        assert_eq!(event.object, Some([u32::MAX; 2]));
        assert!(!event.is_rawcode());

        let no_params = Action::UnitBuildingAbilityNoParams {
            ability_flags: 0x0011,
            order_id: numeric_slot(0x000D_0019),
        };
        let event = event_from_action(&no_params, 41_582, 1).expect("event");
        assert_eq!(event.order, "holdposition");
        assert_eq!(event.target, None);
    }

    #[test]
    fn the_existing_rawcode_arms_decode_exactly_as_before() {
        // `h06F` from a `0x10` record: same label, same event, no target.
        let no_params = Action::UnitBuildingAbilityNoParams {
            ability_flags: 0x0011,
            order_id: [b'F', b'6', b'0', b'h'],
        };
        assert_eq!(
            order_from_action(&no_params).as_deref(),
            Some("h06F"),
            "the named-order surface is unchanged"
        );
        let event = event_from_action(&no_params, 50_757, 2).expect("event");
        assert_eq!(event.order, "h06F");
        assert_eq!(event.id, OrderId::Rawcode);
        assert!(event.is_rawcode());
        assert_eq!(event.target, None);

        // `R000` from a `0x7B` press is still an event; an ability press is not a second order.
        let press = Action::CommandCardSource {
            source_unit_tag: [1, 2],
            ability_id: [b'e', b'u', b'q', b'A'],
            order_id: [b'0', b'0', b'0', b'R'],
            raw_opcode: 0x7B,
            normalized_opcode: 0x7B,
        };
        assert_eq!(order_from_action(&press).as_deref(), Some("R000"));
        let numeric_press = Action::CommandCardSource {
            source_unit_tag: [1, 2],
            ability_id: [0, 0, 0, 0],
            order_id: numeric_slot(0x000D_0019),
            raw_opcode: 0x7B,
            normalized_opcode: 0x7B,
        };
        assert_eq!(
            order_from_action(&numeric_press).as_deref(),
            Some("holdposition"),
            "a numeric order id in a press still decodes"
        );
        let event = event_from_action(&numeric_press, 41_582, 1).expect("event");
        assert!(
            !event.is_rawcode(),
            "but `parse_bytes` does not add it as an order"
        );
    }

    #[test]
    fn a_command_card_press_keeps_its_ability_and_names_a_zero_one_as_none() {
        let press = press_from_action(
            &Action::CommandCardSource {
                source_unit_tag: [25_575, 26_959],
                ability_id: [b'e', b'u', b'q', b'A'],
                order_id: [b'F', b'6', b'0', b'h'],
                raw_opcode: 0x7B,
                normalized_opcode: 0x7B,
            },
            50_757,
            2,
        )
        .expect("press");
        assert_eq!(press.ability_id.as_deref(), Some("Aque"));
        assert_eq!(press.order.as_deref(), Some("h06F"));
        assert_eq!(press.source_unit_tag, [25_575, 26_959]);

        let zero = press_from_action(
            &Action::CommandCardSource {
                source_unit_tag: [1, 2],
                ability_id: [0, 0, 0, 0],
                order_id: numeric_slot(0x000D_0019),
                raw_opcode: 0x7B,
                normalized_opcode: 0x7B,
            },
            41_582,
            1,
        )
        .expect("press");
        assert_eq!(zero.ability_id, None);
        assert_eq!(zero.order, None);

        let timeline = RawTimeline {
            source: "fixture".to_owned(),
            events: vec![
                OrderEvent {
                    time_ms: 1,
                    player_id: 1,
                    order: "h06F".to_owned(),
                    id: OrderId::Rawcode,
                    target: None,
                    object: None,
                    selected_units: Vec::new(),
                },
                OrderEvent {
                    time_ms: 2,
                    player_id: 1,
                    order: "smart".to_owned(),
                    id: OrderId::Numeric(0x000D_0003),
                    target: Some([0.0, 0.0]),
                    object: None,
                    selected_units: Vec::new(),
                },
                OrderEvent {
                    time_ms: 3,
                    player_id: 1,
                    order: "smart".to_owned(),
                    id: OrderId::Numeric(0x000D_0003),
                    target: Some([1.0, 1.0]),
                    object: None,
                    selected_units: Vec::new(),
                },
            ],
            presses: vec![press, zero],
            selection: SelectionSummary::default(),
            duration_ms: 3,
            ..RawTimeline::default()
        };
        assert_eq!(timeline.named_orders().count(), 1);
        assert_eq!(timeline.numeric_orders().count(), 2);
        assert_eq!(
            timeline.numeric_order_counts(),
            vec![("smart".to_owned(), 2)]
        );
        assert_eq!(
            timeline.ability_counts(),
            vec![("Aque".to_owned(), 1)],
            "a press with no ability id is not counted"
        );
    }

    #[test]
    fn the_ability_orders_are_the_presses_no_order_record_already_carries() {
        let purchase = press_from_action(
            &Action::CommandCardSource {
                source_unit_tag: [1, 2],
                // `Asel` bought `h06F`, so the click is already an `events` rawcode.
                ability_id: [b'e', b's', b'l', b'A'],
                order_id: [b'F', b'6', b'0', b'h'],
                raw_opcode: 0x7B,
                normalized_opcode: 0x7B,
            },
            10_000,
            1,
        )
        .expect("press");
        let cast = press_from_action(
            &Action::CommandCardSource {
                source_unit_tag: [3, 4],
                // `A05D`'s order id is the numeric `item_detect_aoe`, so it has no record.
                ability_id: [b'D', b'5', b'0', b'A'],
                order_id: numeric_slot(0x000D_012E),
                raw_opcode: 0x7B,
                normalized_opcode: 0x7B,
            },
            40_000,
            2,
        )
        .expect("press");
        assert_eq!(purchase.order.as_deref(), Some("h06F"));
        assert_eq!(cast.order, None);

        let timeline = RawTimeline {
            source: "fixture".to_owned(),
            events: Vec::new(),
            presses: vec![purchase, cast],
            selection: SelectionSummary::default(),
            duration_ms: 40_000,
            ..RawTimeline::default()
        };
        assert_eq!(
            timeline.ability_orders(),
            vec![(40_000, 2, "A05D".to_owned())],
            "only the press with no order record of its own is an ability order"
        );
        assert_eq!(
            timeline.ability_counts(),
            vec![("A05D".to_owned(), 1), ("Alse".to_owned(), 1)],
            "the press census is unchanged: it still counts both"
        );
    }

    #[test]
    fn ocf_chat_fusions_are_sorted_case_insensitive_and_reject_non_fusion_chat() {
        assert_eq!(OCF_CHAT_FUSIONS.len(), 162);
        assert!(
            OCF_CHAT_FUSIONS
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0),
            "OCF_CHAT_FUSIONS must be strictly sorted for binary search"
        );
        // Korean + English + mixed-case (`"해적왕골D로져"` vs `"해적왕골d로져"` in replays 1105/1113).
        assert_eq!(decode_chat_fusion("태양의신"), Some("ET02"));
        assert_eq!(decode_chat_fusion("nika et"), Some("ET02"));
        assert_eq!(decode_chat_fusion("Nika ET"), Some("ET02"));
        assert_eq!(decode_chat_fusion("해적왕골D로져"), Some("IM01"));
        assert_eq!(decode_chat_fusion("해적왕골d로져"), Some("IM01"));
        assert_eq!(decode_chat_fusion("Vegapunk tr"), Some("TR30"));
        assert_eq!(decode_chat_fusion("Sengoku im"), Some("IM06"));
        assert_eq!(decode_chat_fusion("순록의사!"), Some("TR23"));
        assert_eq!(decode_chat_fusion("역재의사이보그"), Some("IF03"));
        assert_eq!(decode_chat_fusion("검호조합"), Some("YY17"));
        // Non-combination `ocF` commands and arbitrary chat must return None.
        assert_eq!(decode_chat_fusion("ㅅㅇ"), None);
        assert_eq!(decode_chat_fusion("ㅈㅅㅍ"), None);
        assert_eq!(decode_chat_fusion("-보물표시"), None);
        assert_eq!(decode_chat_fusion("-골드 1000"), None);
        assert_eq!(decode_chat_fusion(""), None);
    }

    #[test]
    fn blz_sync_decodes_gameplay_triggers_and_ignores_account_and_ui_syncs() {
        assert_eq!(
            decode_blz_sync("NAVI_1IDX", "1").as_deref(),
            Some("NAVI_1IDX:1")
        );
        assert_eq!(
            decode_blz_sync("NAVI_3IDX", "2").as_deref(),
            Some("NAVI_3IDX:2")
        );
        assert_eq!(
            decode_blz_sync("NAVI_5IDX", "0").as_deref(),
            Some("NAVI_5IDX")
        );
        assert_eq!(
            decode_blz_sync("QUST_INDX", "0").as_deref(),
            Some("QUST_INDX:0")
        );
        assert_eq!(
            decode_blz_sync("QUST_INDX", "2").as_deref(),
            Some("QUST_INDX:2")
        );
        // Out-of-range indices and non-gameplay prefixes return None.
        assert_eq!(decode_blz_sync("NAVI_1IDX", "0"), None);
        assert_eq!(decode_blz_sync("NAVI_1IDX", "4"), None);
        assert_eq!(decode_blz_sync("QUST_INDX", "3"), None);
        assert_eq!(decode_blz_sync("CODE_LADD", "payload"), None);
        assert_eq!(decode_blz_sync("CMBT_INDX", "1"), None);
        assert_eq!(decode_blz_sync("UIPD_BYTL", "30"), None);
        assert_eq!(decode_blz_sync("LogIn", "1"), None);
    }

    #[test]
    fn chat_fusion_orders_deduplicate_multiplayer_chat_echoes_against_trigger_commands() {
        let timeline = RawTimeline {
            source: "fixture".to_owned(),
            trigger_chats: vec![
                TriggerChatEvent {
                    time_ms: 1_500_000,
                    player_id: 1,
                    command: "태양의신".to_owned(),
                },
                TriggerChatEvent {
                    time_ms: 1_600_000,
                    player_id: 1,
                    command: "ㅅㅇ".to_owned(),
                },
            ],
            chat_messages: vec![
                // Multiplayer echo of the `0x60` trigger above (two `0x20` blocks in same tick).
                ChatMessageEvent {
                    time_ms: 1_500_050,
                    player_id: 1,
                    mode: 0,
                    message: "태양의신".to_owned(),
                },
                ChatMessageEvent {
                    time_ms: 1_500_050,
                    player_id: 1,
                    mode: 0,
                    message: "태양의신".to_owned(),
                },
                // Fallback `0x20`-only fusion (with its duplicate echo 10 ms later).
                ChatMessageEvent {
                    time_ms: 1_800_000,
                    player_id: 2,
                    mode: 0,
                    message: "해적왕골D로져".to_owned(),
                },
                ChatMessageEvent {
                    time_ms: 1_800_010,
                    player_id: 2,
                    mode: 0,
                    message: "해적왕골D로져".to_owned(),
                },
            ],
            syncs: vec![
                SyncEvent {
                    time_ms: 700_000,
                    player_id: 1,
                    prefix: "NAVI_3IDX".to_owned(),
                    data: "2".to_owned(),
                },
                SyncEvent {
                    time_ms: 705_000,
                    player_id: 1,
                    prefix: "CODE_LADD".to_owned(),
                    data: "chunk".to_owned(),
                },
            ],
            ..RawTimeline::default()
        };
        assert_eq!(
            timeline.chat_fusion_orders(),
            vec![
                (1_500_000, 1, "ET02".to_owned()),
                (1_800_000, 2, "IM01".to_owned()),
            ]
        );
        assert_eq!(
            timeline.sync_orders(),
            vec![(700_000, 1, "NAVI_3IDX:2".to_owned())]
        );
        assert_eq!(
            timeline.trigger_orders(),
            vec![
                (700_000, 1, "NAVI_3IDX:2".to_owned()),
                (1_500_000, 1, "ET02".to_owned()),
                (1_800_000, 2, "IM01".to_owned()),
            ]
        );
    }
}
