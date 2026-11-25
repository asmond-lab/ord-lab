//! Story-stage damage-taken multipliers: `A04Q` (base `Aegr`, Elune's Grace).
//!
//! Every story body unit is created with `A904` and then
//! `SetUnitAbilityLevel(unit,$41303451,Rv)`, so the ability's level is the stage number `Rv`:
//! `:34051-:34052` (stage 0, `n000`), `:34067-:34068` (stage 1, `n001`) and the same pair in every
//! later stage body.
//!
//! # Field semantics
//!
//! `war3map.w3a` A04Q keeps all 41 levels. `Def1` is 1.0 on every level and `Def5` runs from 0.75
//! at level 1 to 1.15 at level 41 in 0.01 steps (f32 storage: level 2 is 0.7599999904632568).
//! `Def2`, `Def7` and `Def8` carry a single level-1 row of 0.0.
//!
//! `Def1..Def8` are `DataA1..DataH1`: `AbilityMetaData.slk` defines each of the eight with
//! `field=Data`, `slk=AbilityData` and `index` 1..8. The base `Aegr` row in `AbilityData.slk` is
//! DataA1 = 0.65 and DataE1 = 0.8, and the ability's standard text is "Reduces the damage taken
//! from Piercing attacks to 65%, and spells and Magic attacks to 80%". `Def1` is therefore the
//! piercing-attack multiplier and `Def5` the spell/Magic-attack multiplier.
//!
//! The map's `Def1` = 1.0 leaves piercing damage taken unchanged at every stage; `Def5`
//! multiplies magic/spell damage taken and is 0.90 at level 16 through 0.95 at level 21.
//!
//! # Scope
//!
//! The Rust core now has a story body (`EpisodeState::story_start` / `damage_story_at` /
//! `story_tick`): the stage HP/armor come from w3u, and every hit is scaled here at the live `Rv`
//! (21 on Lp 1-5, 16 on nightmare; `rv_level`). The 14 stage spawn/death registrations and the
//! fourteen `rv` writes are in [`STAGES`]. The fourteen completion payouts are in
//! [`STORY_REWARDS`]: every row carries one `ordr/story_rewards.py::STAGES` row, cited to the
//! map's gold/lumber/unit grants. `EpisodeState::pay_story_reward` applies the `all` payload, the
//! contribution-threshold bonus, the single MVP payout, the 5% `AI00`/`AI02`/`AI03` rolls and the
//! `IUt` ticket. The `h05Y` placement is an autonomous-profile grant because the Python oracle
//! never creates it (`ordr/episode.py::_source_story_reward` has no `h05Y` branch).
//!
//! # Story engagement
//!
//! The map spells the story stage as a single neutral body at `Oc` and leaves targeting to the
//! engine, so the model's rule is: **every army unit whose attack cooldown is idle after the lane
//! phase hits the live body** (`ordr/episode.py:2309-2374`; `ordr/episode.py:2330` skips
//! `a.ready > t` only). Lane and story attacks share one `ready` clock: a unit that attacked the
//! lane this tick has already spent its cooldown and does not also hit the stage.
//!
//! The one quantity the oracle times is the walk to the stage. `ordr/portals.py::story_route`
//! measures it as straight-line distance between cited rect centres - `lane_to_entry_region`
//! (`lc` to `Sc`) plus `story_pad_to_oc` (`jc` to `Oc`), with the entry->pad `FtF` snap charged at
//! zero - and `story_engage_seconds` divides by the slowest unit's `umvs`. That is geometry from
//! map coordinates, not a pathing model; it carries the oracle's own
//! `straight_line_not_pathing: True`. [`story_engage_seconds`] keeps that chord, and
//! [`story_engage_seconds_on`] measures the same two legs on the map's own `war3map.wpm` grid
//! ([`crate::pathing::PathGrid::walk_route`]), which is what the episode charges
//! (`EpisodeState::story_walk_seconds`): 2,922.3 units instead of 2,766.5, because the corridor
//! between `lc` and `Sc` bends where the chord crosses `no walk` cells. Travel is therefore
//! modelled, not assumed zero, and no split factor is applied: `STORY_SPLIT` (`ordr/episode.py:284`)
//! is a self-labelled 20-seed tuning dial, and the oracle gates it on `difficulty in
//! STORY_DEADLINE` (`ordr/episode.py:2102`), whose set is Hard/Hell/God/Nightmare
//! (`ordr/episode.py:269`). Easy takes the every-idle-unit branch, so applying the dial at Easy
//! would invent a selection rule neither the map nor the oracle has.
//!
//! Remaining gaps (story duty/routing and magic-damage sources) are listed in the `story_portal`
//! audit residual. Every completion payout is modelled, and the four dynamic `Rv` writes are not a
//! gap at Easy: they belong to the `Emet` sequence, which Easy cannot reach (see [`rv_level`]).
//!
//! `Def2`/`Def7`/`Def8` are not applied: the story units carry `uaen = 0` (attacks disabled), and
//! the existing audit already records those three 0.0 rows as inert for that reason.

use crate::cite::Cite;
use crate::unpack::SCRIPT_FILE;

/// The number of `A04Q` levels stored in `war3map.w3a`.
pub const A04Q_LEVELS: u32 = 41;

/// One story stage: the unit spawned at `Oc`, its spawn and kill handlers, and the `rv` write.
///
/// `spawn_line` is the `CreateUnit(Player(5),$6e30....,GetRectCenter(Oc),...)` line; `register_line` is the
/// `IcF(k,spawn_fn)` call at `:83504-:83530`; `kill_line` is the `function <kill_fn> takes` line; the second
/// `register_line` is the `JcF(unit,kill_fn)` call at `:83505-:83531`; `rv_line` is the `set rv=rv+1` in that
/// body. Stage 13 (`n009`, Egghead) has no `rv` write: it is spawned by the 120 s `O2F` timer, not by
/// `IcF(13)` directly, and its kill never increments `rv`.
pub struct Stage {
    pub unit: &'static str,
    pub spawn_fn: &'static str,
    pub spawn_line: u32,
    pub spawn_register_line: u32,
    pub kill_fn: &'static str,
    pub kill_line: u32,
    pub kill_register_line: u32,
    pub rv_line: Option<u32>,
}

pub const STAGES: [Stage; 14] = [
    Stage {
        unit: "n000",
        spawn_fn: "Z7F",
        spawn_line: 34048,
        spawn_register_line: 83504,
        kill_fn: "u7F",
        kill_line: 71420,
        kill_register_line: 83505,
        rv_line: Some(34059),
    },
    Stage {
        unit: "n002",
        spawn_fn: "A1F",
        spawn_line: 4167,
        spawn_register_line: 83506,
        kill_fn: "p1F",
        kill_line: 63970,
        kill_register_line: 83507,
        rv_line: Some(4178),
    },
    Stage {
        unit: "n003",
        spawn_fn: "T1F",
        spawn_line: 28083,
        spawn_register_line: 83508,
        kill_fn: "K1F",
        kill_line: 17813,
        kill_register_line: 83509,
        rv_line: Some(28094),
    },
    Stage {
        unit: "n004",
        spawn_fn: "n5F",
        spawn_line: 61311,
        spawn_register_line: 83510,
        kill_fn: "C5F",
        kill_line: 7671,
        kill_register_line: 83511,
        rv_line: Some(61322),
    },
    Stage {
        unit: "n005",
        spawn_fn: "f5F",
        spawn_line: 51201,
        spawn_register_line: 83512,
        kill_fn: "t9Q",
        kill_line: 70566,
        kill_register_line: 83513,
        rv_line: Some(51212),
    },
    Stage {
        unit: "n006",
        spawn_fn: "Y9Q",
        spawn_line: 33476,
        spawn_register_line: 83514,
        kill_fn: "M9Q",
        kill_line: 20050,
        kill_register_line: 83515,
        rv_line: Some(33487),
    },
    Stage {
        unit: "n007",
        spawn_fn: "vtQ",
        spawn_line: 74379,
        spawn_register_line: 83516,
        kill_fn: "OtQ",
        kill_line: 23842,
        kill_register_line: 83517,
        rv_line: Some(74390),
    },
    Stage {
        unit: "n008",
        spawn_fn: "VtQ",
        spawn_line: 31765,
        spawn_register_line: 83518,
        kill_fn: "HtQ",
        kill_line: 15387,
        kill_register_line: 83519,
        rv_line: Some(31776),
    },
    Stage {
        unit: "n00A",
        spawn_fn: "ioQ",
        spawn_line: 55366,
        spawn_register_line: 83520,
        kill_fn: "coQ",
        kill_line: 38364,
        kill_register_line: 83521,
        rv_line: Some(55377),
    },
    Stage {
        unit: "n001",
        spawn_fn: "Z8F",
        spawn_line: 34064,
        spawn_register_line: 83522,
        kill_fn: "u8F",
        kill_line: 71527,
        kill_register_line: 83523,
        rv_line: Some(34075),
    },
    Stage {
        unit: "n00C",
        spawn_fn: "W4F",
        spawn_line: 31796,
        spawn_register_line: 83524,
        kill_fn: "A4F",
        kill_line: 4856,
        kill_register_line: 83525,
        rv_line: Some(31807),
    },
    Stage {
        unit: "n00D",
        spawn_fn: "e4F",
        spawn_line: 49814,
        spawn_register_line: 83526,
        kill_fn: "T4F",
        kill_line: 28353,
        kill_register_line: 83527,
        rv_line: Some(49825),
    },
    Stage {
        unit: "n00B",
        spawn_fn: "C2F",
        spawn_line: 7507,
        spawn_register_line: 83528,
        kill_fn: "U2F",
        kill_line: 29447,
        kill_register_line: 83529,
        rv_line: Some(29454),
    },
    Stage {
        unit: "n009",
        spawn_fn: "d2F",
        spawn_line: 38659,
        spawn_register_line: 83530,
        kill_fn: "q2F",
        kill_line: 65214,
        kill_register_line: 83531,
        rv_line: None,
    },
];

/// One reward row's `all`-player grants, the only part of `ordr/story_rewards.py::STAGES` that this
/// port pays.
///
/// The Python keys are kept (`e018`, `e017`, `e016`, `e019`, `e01A`) except `yEt`, which becomes
/// `y_et`; `e01A` becomes `e01a` to match `EpisodeState::held_e01a`. Each key is a rawcode whose
/// `DUt` helper is named beside its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardGrant {
    /// `SetPlayerState(...,PLAYER_STATE_RESOURCE_GOLD,...)`: the `all` gold row.
    pub gold: i32,
    /// `SetPlayerState(...,PLAYER_STATE_RESOURCE_LUMBER,...)`: the `all` lumber row.
    pub wood: i32,
    /// `XEt($65303138)` grants, one per player: selectable wisps (`select_wisps`).
    pub e018: i32,
    /// `yEt($65304958)` grants, one per player: random e0IX wisps (`pending_wisps`).
    pub y_et: i32,
    /// `mUt($65303137)` grants, one per player: held uncommon wisps (`held_e017`).
    pub e017: i32,
    /// `DUt($65303136)` grants, one per player: held special wisps (`held_e016`).
    pub e016: i32,
    /// `DUt($65303139)` grants, one per player: held rare wisps (`held_e019`).
    pub e019: i32,
    /// `DUt($65303141)` grants, one per player: held transcendent wisps (`held_e01a`).
    pub e01a: i32,
    /// `IUt` H0AW tickets (`Hx[p]`, stock capped at 16): paid by `pay_story_reward`.
    pub i_ut: i32,
    /// `CreateUnit(...,$68303559)` = `h05Y` placement: paid in the autonomous profile.
    pub h05y: i32,
}

impl RewardGrant {
    /// The empty row, used to fill the fields a row does not grant.
    pub const ZERO: Self = Self {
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
    };
}

/// Every story item reward sits inside `if Mto(1,$64)<=5 then` (`:70466`, `:19951`, `:15288`).
pub const STORY_ITEM_ROLL_PCT: i64 = 5;

/// `Hx[p]` stock cap: `call AddUnitToStock(Vs[FUt],$48304157,Hx[FUt],16)` (`:4650`).
pub const H0AW_CAP: i64 = 16;

/// `v5F` :7612-:7617 (and every per-stage copy): 30 for two active users, 25 for three, else 20.
///
/// The Rust episode models one player, so the live threshold is always 20; the function keeps the
/// map's full rule so the value is not a bare constant.
pub fn threshold_sm(n_active: u32) -> f64 {
    match n_active {
        2 => 30.0,
        3 => 25.0,
        _ => 20.0,
    }
}

/// One stage's contribution-threshold bonus (`thr` in the Python table).
///
/// `gauge` is the resource the threshold pays (`yEt`, one random wisp, or `wood`, one lumber);
/// `cite` is the Python table's own source marker. The bonus is one unit of that resource, paid to
/// every active player whose damage share reaches `threshold_sm` (`v5F` :7612-:7617 sets 20 with
/// one active user). This port is single-player: the share is `story_credit / max_life`, clamped
/// exactly like `b7F`'s credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threshold {
    pub gauge: &'static str,
    pub cite: &'static str,
}

/// One story completion reward row: the `all` payload plus the bonuses this port records but does
/// not pay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryReward {
    /// Stage body rawcode, in `STAGES` order (`story_rewards.STAGES` is in the same order).
    pub unit: &'static str,
    /// The completion handler (`story_rewards.STAGES[k]['fn']`).
    pub handler: &'static str,
    /// The `all` dict: paid to every eligible player on completion.
    pub all: RewardGrant,
    /// The additional one-resource `thr` bonus, paid when the killer meets the contribution gate.
    pub threshold: Option<Threshold>,
    /// The `mvp` dict: paid once per completion to the highest credited player (`if MY<=wY[U7F]`,
    /// ties to the later slot; single-player P0).
    pub mvp: RewardGrant,
    /// The `roll` key: a 5% `AI00`/`AI02`/`AI03` item/ability roll inside the all-player loop.
    pub roll: Option<&'static str>,
}

/// The 14 `ordr/story_rewards.py::STAGES` rows, in stage order.
///
/// The `all` dicts total **76,480 gold, 32 lumber, 19 `e018`, 5 `yEt`, 9 `e017`, 9 `e016`,
/// 5 `e019`, 1 `e01a`, 6 `IUt` and 1 `h05Y`**. Adding the 12,500 MVP gold the Python table also
/// carries gives the headline **88,980 gold**. Every gold and lumber figure below is the exact
/// hex literal in the handler (e.g. `$b4` = 180, `$30d4` = 12,500), and each is cited in
/// [`reward_cites`].
///
/// The map gates none of these on difficulty: all fourteen handlers pay on every Lp. The `all`
/// dicts total 76,480 gold / 32 lumber; the `mvp` dicts add 12,500 gold, 9 `e018` and 9 `yEt`.
/// `EpisodeState::pay_story_reward` pays both, so the headline is 88,980 gold plus the threshold,
/// ticket and placement grants (`ordr/episode.py:108`).
pub const STORY_REWARDS: [StoryReward; 14] = [
    StoryReward {
        unit: "n000",
        handler: "L7F",
        all: RewardGrant {
            gold: 180,
            e018: 3,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        threshold: None,
        mvp: RewardGrant {
            gold: 500,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n002",
        handler: "s1F",
        all: RewardGrant {
            gold: 800,
            e018: 3,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        threshold: None,
        mvp: RewardGrant {
            gold: 1500,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n003",
        handler: "u1F",
        all: RewardGrant {
            gold: 1000,
            e018: 4,
            y_et: 1,
            e017: 2,
            ..RewardGrant::ZERO
        },
        threshold: None,
        mvp: RewardGrant {
            gold: 2500,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n004",
        handler: "v5F",
        all: RewardGrant {
            gold: 2000,
            wood: 1,
            e017: 1,
            e016: 2,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "yEt",
            cite: "t5F :7570",
        }),
        mvp: RewardGrant {
            gold: 3000,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n005",
        handler: "H5F/T5F",
        all: RewardGrant {
            gold: 3000,
            wood: 1,
            e017: 2,
            e016: 2,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "yEt",
            cite: "X5F :70483",
        }),
        mvp: RewardGrant {
            gold: 5000,
            y_et: 1,
            ..RewardGrant::ZERO
        },
        roll: Some("AI03"),
    },
    StoryReward {
        unit: "n006",
        handler: "X9Q/h9Q",
        all: RewardGrant {
            gold: 4000,
            wood: 3,
            e017: 2,
            e016: 3,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "yEt",
            cite: "k9Q :19968",
        }),
        mvp: RewardGrant {
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: Some("AI00"),
    },
    StoryReward {
        unit: "n007",
        handler: "NtQ",
        all: RewardGrant {
            gold: 6000,
            wood: 4,
            e019: 2,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":23824",
        }),
        mvp: RewardGrant {
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n008",
        handler: "wtQ/gtQ",
        all: RewardGrant {
            gold: 8000,
            wood: 4,
            e019: 3,
            i_ut: 1,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":15369",
        }),
        mvp: RewardGrant {
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: Some("AI02"),
    },
    StoryReward {
        unit: "n00A",
        handler: "EoQ",
        all: RewardGrant {
            gold: 9000,
            wood: 5,
            e018: 1,
            i_ut: 1,
            h05y: 1,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":38345",
        }),
        mvp: RewardGrant {
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n001",
        handler: "r8F",
        all: RewardGrant {
            gold: 10000,
            wood: 4,
            y_et: 2,
            i_ut: 1,
            e01a: 1,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":71508",
        }),
        mvp: RewardGrant {
            y_et: 1,
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n00C",
        handler: "I4F",
        all: RewardGrant {
            gold: 12500,
            wood: 4,
            e018: 3,
            e017: 2,
            i_ut: 1,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":4837",
        }),
        mvp: RewardGrant {
            y_et: 1,
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n00D",
        handler: "Z4F",
        all: RewardGrant {
            gold: 10000,
            wood: 3,
            e018: 3,
            e016: 2,
            i_ut: 1,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":28333",
        }),
        mvp: RewardGrant {
            y_et: 1,
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n00B",
        handler: "W2F",
        all: RewardGrant {
            gold: 5000,
            wood: 3,
            e018: 2,
            i_ut: 1,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "wood",
            cite: ":29428",
        }),
        mvp: RewardGrant {
            y_et: 1,
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
    StoryReward {
        unit: "n009",
        handler: "a2F",
        all: RewardGrant {
            gold: 5000,
            ..RewardGrant::ZERO
        },
        threshold: Some(Threshold {
            gauge: "yEt",
            cite: "Y2F :65113",
        }),
        mvp: RewardGrant {
            e018: 1,
            ..RewardGrant::ZERO
        },
        roll: None,
    },
];

/// The map lines that justify each reward row's modelled grants, grouped by stage.
///
/// Each group names the handler entry line, the gold line, the lumber line when the row pays
/// lumber, and one line per wisp/unit grant (`XEt`, `mUt`, `DUt`, or the all-player helper that
/// calls `yEt`). The snippets are verified against `war3map-recovered.j` by
/// `tests/scenarios/story_rewards.rs`.
pub fn reward_cites() -> Vec<(&'static str, Vec<Cite>)> {
    vec![
        (
            "n000",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    71349,
                    "function L7F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 71402, "PLAYER_STATE_RESOURCE_GOLD)+$b4)"),
                Cite::new(SCRIPT_FILE, 71403, "call XEt(Player(U7F),3)"),
                Cite::new(SCRIPT_FILE, 71407, "call n7F()"),
                Cite::new(SCRIPT_FILE, 71344, "call yEt(Player(k7F),1)"),
            ],
        ),
        (
            "n002",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    63899,
                    "function s1F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 63952, "PLAYER_STATE_RESOURCE_GOLD)+$320)"),
                Cite::new(SCRIPT_FILE, 63953, "call XEt(Player(f7F),3)"),
                Cite::new(SCRIPT_FILE, 63957, "call H7F()"),
                Cite::new(SCRIPT_FILE, 63894, "call yEt(Player(V7F),1)"),
            ],
        ),
        (
            "n003",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    17741,
                    "function u1F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 17794, "PLAYER_STATE_RESOURCE_GOLD)+$3e8)"),
                Cite::new(SCRIPT_FILE, 17795, "call XEt(Player(G1F),4)"),
                Cite::new(SCRIPT_FILE, 17796, "call mUt(Player(G1F),2)"),
                Cite::new(SCRIPT_FILE, 17800, "call c1F()"),
                Cite::new(SCRIPT_FILE, 17736, "call yEt(Player(i1F),1)"),
            ],
        ),
        (
            "n004",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    7581,
                    "function v5F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 7647, "PLAYER_STATE_RESOURCE_GOLD)+$7d0)"),
                Cite::new(SCRIPT_FILE, 7649, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
                Cite::new(SCRIPT_FILE, 7650, "call mUt(Player(I5F),1)"),
                Cite::new(
                    SCRIPT_FILE,
                    7654,
                    "call DUt(A5F,$65303136,2,Q5F,p5F,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n005",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    70446,
                    "function T5F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 70457, "PLAYER_STATE_RESOURCE_GOLD)+$bb8)"),
                Cite::new(SCRIPT_FILE, 70459, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
                Cite::new(SCRIPT_FILE, 70460, "call mUt(Player(g5F),2)"),
                Cite::new(
                    SCRIPT_FILE,
                    70464,
                    "call DUt(Z5F,$65303136,2,Y5F,M5F,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n006",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    19932,
                    "function h9Q takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 19943, "PLAYER_STATE_RESOURCE_GOLD)+$fa0)"),
                Cite::new(SCRIPT_FILE, 19945, "PLAYER_STATE_RESOURCE_LUMBER)+3)"),
                Cite::new(SCRIPT_FILE, 19946, "call mUt(Player(n9Q),2)"),
                Cite::new(
                    SCRIPT_FILE,
                    19950,
                    "call DUt(C9Q,$65303136,3,E9Q,U9Q,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n007",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    23745,
                    "function NtQ takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 23811, "PLAYER_STATE_RESOURCE_GOLD)+$1770)"),
                Cite::new(SCRIPT_FILE, 23813, "PLAYER_STATE_RESOURCE_LUMBER)+4)"),
                Cite::new(
                    SCRIPT_FILE,
                    23817,
                    "call DUt(stQ,$65303139,2,f9Q,xtQ,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n008",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    15268,
                    "function gtQ takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 15279, "PLAYER_STATE_RESOURCE_GOLD)+$1f40)"),
                Cite::new(SCRIPT_FILE, 15281, "PLAYER_STATE_RESOURCE_LUMBER)+4)"),
                Cite::new(
                    SCRIPT_FILE,
                    15285,
                    "call DUt(mtQ,$65303139,3,rtQ,RtQ,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n00A",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    38262,
                    "function EoQ takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 38328, "PLAYER_STATE_RESOURCE_GOLD)+$2328)"),
                Cite::new(SCRIPT_FILE, 38330, "PLAYER_STATE_RESOURCE_LUMBER)+5)"),
                Cite::new(SCRIPT_FILE, 38331, "call XEt(Player(voQ),1)"),
            ],
        ),
        (
            "n001",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    71427,
                    "function r8F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 71495, "PLAYER_STATE_RESOURCE_GOLD)+$2710)"),
                Cite::new(SCRIPT_FILE, 71497, "PLAYER_STATE_RESOURCE_LUMBER)+4)"),
                Cite::new(SCRIPT_FILE, 71498, "call yEt(Player(h8F),2)"),
                Cite::new(
                    SCRIPT_FILE,
                    71499,
                    "call DUt(Player(h8F),$65303141,1,U8F,m8F,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n00C",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    4760,
                    "function I4F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 4825, "PLAYER_STATE_RESOURCE_GOLD)+$30d4)"),
                Cite::new(SCRIPT_FILE, 4827, "PLAYER_STATE_RESOURCE_LUMBER)+4)"),
                Cite::new(SCRIPT_FILE, 4828, "call XEt(Player(q8F),3)"),
                Cite::new(SCRIPT_FILE, 4829, "call mUt(Player(q8F),2)"),
            ],
        ),
        (
            "n00D",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    28249,
                    "function Z4F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 28315, "PLAYER_STATE_RESOURCE_GOLD)+$2710)"),
                Cite::new(SCRIPT_FILE, 28317, "PLAYER_STATE_RESOURCE_LUMBER)+3)"),
                Cite::new(SCRIPT_FILE, 28320, "call XEt(Player(L4F),3)"),
                Cite::new(
                    SCRIPT_FILE,
                    28324,
                    "call DUt(X4F,$65303136,2,P4F,g4F,bj_UNIT_FACING)",
                ),
            ],
        ),
        (
            "n00B",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    29351,
                    "function W2F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 29416, "PLAYER_STATE_RESOURCE_GOLD)+$1388)"),
                Cite::new(SCRIPT_FILE, 29418, "PLAYER_STATE_RESOURCE_LUMBER)+3)"),
                Cite::new(SCRIPT_FILE, 29419, "call XEt(Player(F2F),2)"),
            ],
        ),
        (
            "n009",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    65124,
                    "function a2F takes nothing returns nothing",
                ),
                Cite::new(SCRIPT_FILE, 65196, "PLAYER_STATE_RESOURCE_GOLD)+$1388)"),
            ],
        ),
    ]
}

/// The map lines that justify each non-`all` payout: MVP, contribution threshold, item roll,
/// `IUt` ticket and `h05Y` placement.
///
/// Each entry is `(stage rawcode or "all", field, cites)`. The MVP groups cite the maximum-credit
/// comparison and the exact `CuF`/`yEt`/`XEt` grant; threshold groups cite the per-player gate and
/// the one-resource grant it performs; roll groups cite the `Mto(1,100)<=5` gate and the `myo`
/// rawcode; `all/i_ut` cites the six `IUt` calls and the stock cap; `all/h05y` cites the n00A
/// `CreateUnit` line. `tests/scenarios/story_rewards.rs` verifies every snippet and re-derives the
/// table values from these lines.
pub fn bonus_cites() -> Vec<(&'static str, &'static str, Vec<Cite>)> {
    vec![
        (
            "n000",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 71386, "if MY<=wY[U7F]then"),
                Cite::new(SCRIPT_FILE, 71408, "call CuF(Player(TY),$1f4)"),
                Cite::new(SCRIPT_FILE, 71409, "call yEt(Player(TY),1)"),
            ],
        ),
        (
            "n002",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 63936, "if HY<=oM[f7F]then"),
                Cite::new(SCRIPT_FILE, 63958, "call CuF(Player(dY),$5dc)"),
                Cite::new(SCRIPT_FILE, 63959, "call yEt(Player(dY),1)"),
            ],
        ),
        (
            "n003",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 17778, "if xM<=OM[G1F]then"),
                Cite::new(SCRIPT_FILE, 17801, "call CuF(Player(WM),$9c4)"),
                Cite::new(SCRIPT_FILE, 17802, "call yEt(Player(WM),1)"),
            ],
        ),
        (
            "n004",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 7631, "if EM<=LM[I5F]then"),
                Cite::new(SCRIPT_FILE, 7659, "call CuF(Player(hM),$bb8)"),
                Cite::new(SCRIPT_FILE, 7660, "call yEt(Player(hM),1)"),
            ],
        ),
        (
            "n005",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 70542, "if gM<=KM[w5F]then"),
                Cite::new(SCRIPT_FILE, 70555, "call CuF(Player(YM),$1388)"),
                Cite::new(SCRIPT_FILE, 70556, "call yEt(Player(YM),1)"),
            ],
        ),
        (
            "n006",
            "mvp",
            vec![Cite::new(SCRIPT_FILE, 20040, "call XEt(Player(BM),1)")],
        ),
        (
            "n007",
            "mvp",
            vec![Cite::new(SCRIPT_FILE, 23831, "call XEt(Player(Ae),1)")],
        ),
        (
            "n008",
            "mvp",
            vec![Cite::new(SCRIPT_FILE, 15376, "call XEt(Player(ie),1)")],
        ),
        (
            "n00A",
            "mvp",
            vec![Cite::new(SCRIPT_FILE, 38352, "call XEt(Player(Me),1)")],
        ),
        (
            "n001",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 71515, "call yEt(Player(cu),1)"),
                Cite::new(SCRIPT_FILE, 71516, "call XEt(Player(cu),1)"),
            ],
        ),
        (
            "n00C",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 4844, "call yEt(Player(eu),1)"),
                Cite::new(SCRIPT_FILE, 4845, "call XEt(Player(eu),1)"),
            ],
        ),
        (
            "n00D",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 28340, "call yEt(Player(qu),1)"),
                Cite::new(SCRIPT_FILE, 28341, "call XEt(Player(qu),1)"),
            ],
        ),
        (
            "n00B",
            "mvp",
            vec![
                Cite::new(SCRIPT_FILE, 29435, "call yEt(Player(vY),1)"),
                Cite::new(SCRIPT_FILE, 29436, "call XEt(Player(vY),1)"),
            ],
        ),
        (
            "n009",
            "mvp",
            vec![Cite::new(SCRIPT_FILE, 65203, "call XEt(Player(PY),1)")],
        ),
        (
            "n004",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 7574, "if CO[f1F] and UM[f1F]then"),
                Cite::new(SCRIPT_FILE, 7576, "call yEt(Player(f1F),1)"),
            ],
        ),
        (
            "n005",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 70487, "if CO[R5F] and ZM[R5F]then"),
                Cite::new(SCRIPT_FILE, 70489, "call yEt(Player(R5F),1)"),
            ],
        ),
        (
            "n006",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 19972, "if CO[j9Q] and VM[j9Q]then"),
                Cite::new(SCRIPT_FILE, 19974, "call yEt(Player(j9Q),1)"),
            ],
        ),
        (
            "n007",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 23824, "if CO[ttQ] and Ne[ttQ]then"),
                Cite::new(SCRIPT_FILE, 23827, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n008",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 15369, "if CO[MtQ] and Je[MtQ]then"),
                Cite::new(SCRIPT_FILE, 15372, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n00A",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 38345, "if CO[voQ] and ue[voQ]then"),
                Cite::new(SCRIPT_FILE, 38348, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n001",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 71508, "if CO[h8F] and hu[h8F]then"),
                Cite::new(SCRIPT_FILE, 71511, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n00C",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 4837, "if CO[q8F] and Yu[q8F]then"),
                Cite::new(SCRIPT_FILE, 4840, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n00D",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 28333, "if CO[L4F] and Bu[L4F]then"),
                Cite::new(SCRIPT_FILE, 28336, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n00B",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 29428, "if CO[F2F] and AY[F2F]then"),
                Cite::new(SCRIPT_FILE, 29431, "PLAYER_STATE_RESOURCE_LUMBER)+1)"),
            ],
        ),
        (
            "n009",
            "threshold",
            vec![
                Cite::new(SCRIPT_FILE, 65117, "if CO[u2F] and iY[u2F]then"),
                Cite::new(SCRIPT_FILE, 65119, "call yEt(Player(u2F),1)"),
            ],
        ),
        (
            "n005",
            "roll",
            vec![
                Cite::new(SCRIPT_FILE, 70466, "if Mto(1,$64)<=5 then"),
                Cite::new(SCRIPT_FILE, 70474, "myo(Player(g5F),$41493033)"),
            ],
        ),
        (
            "n006",
            "roll",
            vec![
                Cite::new(SCRIPT_FILE, 19951, "if Mto(1,$64)<=5 then"),
                Cite::new(SCRIPT_FILE, 19959, "myo(Player(n9Q),$41493030)"),
            ],
        ),
        (
            "n008",
            "roll",
            vec![
                Cite::new(SCRIPT_FILE, 15288, "if Mto(1,$64)<=5 then"),
                Cite::new(SCRIPT_FILE, 15296, "myo(Player(LtQ),$41493032)"),
            ],
        ),
        (
            "all",
            "i_ut",
            vec![
                Cite::new(
                    SCRIPT_FILE,
                    4645,
                    "function IUt takes integer FUt,integer QUt returns nothing",
                ),
                Cite::new(
                    SCRIPT_FILE,
                    4650,
                    "call AddUnitToStock(Vs[FUt],$48304157,Hx[FUt],16)",
                ),
                Cite::new(SCRIPT_FILE, 4830, "call IUt(q8F,1)"),
                Cite::new(SCRIPT_FILE, 15287, "call IUt(LtQ,1)"),
                Cite::new(SCRIPT_FILE, 28326, "call IUt(L4F,1)"),
                Cite::new(SCRIPT_FILE, 29421, "call IUt(F2F,1)"),
                Cite::new(SCRIPT_FILE, 38338, "call IUt(voQ,1)"),
                Cite::new(SCRIPT_FILE, 71501, "call IUt(h8F,1)"),
            ],
        ),
        (
            "all",
            "h05y",
            vec![Cite::new(
                SCRIPT_FILE,
                38336,
                "call CreateUnit(CoQ,$68303559,poQ,GetStartLocationY(GetPlayerStartLocation(SoQ)),bj_UNIT_FACING)",
            )],
        ),
    ]
}

/// Which story tracks pay the cited table at all.
///
/// `ordr/episode.py::story_payout_table` returns `'STAGES'` only for `story_track ==
/// 'cited-route'` (or the spatial `exclusive` mode, which this port has no analogue for) and the
/// legacy `STORY` tuple otherwise. The legacy tuple is not ported, so `optimistic-zero-travel`
/// must pay nothing rather than silently pay the cited rows in its place: paying a table the map
/// did not select would invent state.
pub fn pays_stage_table(story_track: &str) -> bool {
    story_track == "cited-route"
}

impl crate::episode::EpisodeState {
    /// Pay one completed story stage's full reward, returning whether it paid.
    ///
    /// `index` is the 0-based stage in [`STAGES`] order. The map pays from each stage body's
    /// death handler, exactly once per completion; the caller invokes this once when the live body
    /// dies. Nothing is paid unless [`pays_stage_table`] accepts the configured track: with the
    /// story off no stage exists, and a payout would invent state.
    ///
    /// Per completion the map pays, in this order:
    ///
    /// 1. the `all` payload to every active player (`SetPlayerState` gold/lumber, `XEt`, `mUt`,
    ///    `DUt`, `IUt`);
    /// 2. the 5% item roll inside that same loop (`episode._source_story_reward` draws it first);
    /// 3. one unit of the `thr` gauge to every player whose credited damage reaches the live
    ///    threshold (`t5F` :7574-:7576 and the per-stage copies);
    /// 4. the single MVP dict, chosen by `if MY<=wY[<p>]` (ties go to the later slot, so P0 on a
    ///    one-player run; `L7F` :71386-:71388, payout :71408-:71409);
    /// 5. the n00A `h05Y` placement (`EoQ` :38336), autonomous only because the Python oracle has
    ///    no branch that creates it.
    ///
    /// Gold is `SetPlayerState(...,PLAYER_STATE_RESOURCE_GOLD,+n)`; lumber likewise. `e018` is
    /// `select_wisps`; `yEt` is one random wisp, which the Python oracle adds to `pending_wisps`
    /// and the next `income()` folds into the held track. `e016`/`e017` are held wisps in the
    /// autonomous profile and pool draws (`oS`/`KE`) in compat, matching
    /// `episode._source_story_reward`; `e019`/`e01a` are held in autonomous and join
    /// `select_wisps` in compat. `IUt` adds a ticket (two under 카지노) to `Hx`, the shop's
    /// `currentStock`; `h05Y` is a placed unit.
    ///
    /// The map gates none of this on difficulty, and neither does this method.
    pub fn pay_story_reward(&mut self, index: usize) -> bool {
        if !self.story_enabled() || !pays_stage_table(&self.config.story_track) {
            return false;
        }
        let Some(row) = STORY_REWARDS.get(index) else {
            return false;
        };
        let all = row.all;
        // `episode._source_story_reward` runs the item roll before it accumulates the rest.
        if let Some(roll) = row.roll {
            self.pay_story_roll(roll);
        }
        self.pay_reward_grant(all);
        if all.i_ut > 0 {
            // `IUt` (`:4645-:4650`): an extra ticket under 카지노 (`pv==1`), and `Hx` is the shop's
            // `currentStock`, so it is added as given - the map's 16 is the `stockMax` the shop
            // replenishes to, not a clamp on the counter. See `EpisodeState::grant_h0aw_tickets`.
            self.grant_h0aw_tickets(i64::from(all.i_ut));
        }
        if let Some(threshold) = row.threshold {
            if self.story_threshold_met(index) {
                match threshold.gauge {
                    // `t5F`/`X5F`/`k9Q`/`Y2F`: `call yEt(Player(p),1)`.
                    "yEt" => self.pending_wisps += 1,
                    // The wood rows: `SetPlayerState(...,PLAYER_STATE_RESOURCE_LUMBER,...+1)`.
                    "wood" => self.lumber += 1,
                    _ => {}
                }
            }
        }
        self.pay_reward_grant(row.mvp);
        if self.config.profile == "autonomous" {
            for _ in 0..all.h05y {
                let unit = self.make_unit("h05Y");
                self.army.add(unit).expect("story h05Y");
            }
        }
        true
    }

    /// Apply one gold/lumber/wisp payload, with the profile-dependent wisp hand (`episode.py`).
    ///
    /// The story handlers and the 미션 reward conditions pay through the same map helpers (`CuF`,
    /// `Z6F`, `XEt`, `yEt`, `mUt`, `hUt`/`DUt`), so `crate::mission` reuses this body.
    pub(crate) fn pay_reward_grant(&mut self, grant: RewardGrant) {
        self.gold += grant.gold;
        self.lumber += grant.wood;
        if self.config.profile != "autonomous" {
            self.lumber_gathered += i64::from(grant.wood);
        }
        self.select_wisps += grant.e018;
        self.pending_wisps += i64::from(grant.y_et);
        if self.config.profile == "autonomous" {
            self.held_e016 += i64::from(grant.e016);
            self.held_e017 += i64::from(grant.e017);
            self.held_e019 += i64::from(grant.e019);
            self.held_e01a += i64::from(grant.e01a);
        } else {
            self.select_wisps += grant.e019 + grant.e01a;
            let special = self.map.pool("oS");
            for _ in 0..grant.e016 {
                let raw = self.rng.choice(&special);
                let unit = self.make_unit(&raw);
                self.army.add(unit).expect("story e016");
            }
            let uncommon = self.map.pool("KE");
            for _ in 0..grant.e017 {
                let raw = self.rng.choice(&uncommon);
                let unit = self.make_unit(&raw);
                self.army.add(unit).expect("story e017");
            }
        }
    }

    /// `b7F` credit clamp and the per-stage `SM` gate: one player can only credit up to the body's
    /// max life, and the live `SM` is 20 for one active user (`v5F` :7612-:7617).
    fn story_threshold_met(&self, index: usize) -> bool {
        let max_life = self.story_stats(index).0;
        if max_life <= 0.0 {
            return false;
        }
        let credit = self.story_credit.min(max_life);
        100.0 * credit / max_life >= threshold_sm(1)
    }

    /// `myo`: search the normal pool first, then the unique pool; a claim removes the entry and
    /// sets the `vN` flag (`ordr/episode.py:1841-1852`, map `myo` at :15225-:15229).
    fn story_myo(&mut self, item: &str) -> bool {
        let removed = if let Some(position) =
            self.item_pool_normal.iter().position(|raw| raw == item)
        {
            self.item_pool_normal.remove(position);
            true
        } else if let Some(position) = self.item_pool_unique.iter().position(|raw| raw == item) {
            self.item_pool_unique.remove(position);
            // `:15254` `set hv[iyo]=hv[iyo]+1`: `myo` only counts the unique-pool branch.
            self.hv[0] += 1;
            true
        } else {
            false
        };
        if removed {
            self.item_flags.insert(item.to_owned());
            crate::env::pay_archaeologist(self, 0);
        }
        removed
    }

    /// One `roll` key: `if Mto(1,100)<=5 then myo(...)`, then the item's decoded effect
    /// (`episode.apply_item_effect`).
    fn pay_story_roll(&mut self, roll: &str) {
        let item = match roll {
            "AI00" | "AI02" | "AI03" => roll,
            _ => return,
        };
        if self.rng.randint(1, 100) > STORY_ITEM_ROLL_PCT {
            return;
        }
        if !self.story_myo(item) {
            return;
        }
        crate::env::apply_item_effect(self, item);
    }
}

/// `Rv` for `SetUnitAbilityLevel(x,$41303451,Rv)` at every stage spawn: 21 on Lp 1-5 (`:5001`,
/// `:5061`, `:5094`), 16 on nightmare (`:5129`). `Rv` (`:641` `integer Rv=21`) is the ability
/// level; `rv` (`:640` `integer rv=0`) is the separate stage counter.
///
/// The four later writes belong to the `Emet` sequence, not to story progress, and cannot fire at
/// Easy. `:12489` `set Rv=Rv-10` and `:12506` `set Rv=Rv-5` sit under
/// :12484 `elseif GX[as]==13 then` inside `Fft` (`:12506` is additionally under
/// :12503 `elseif Lp==6 then`); `:28790` `set Rv=Rv+10` and `:28797`
/// `set Rv=Rv+5` sit under `:28789` `if uQ==1 then` inside `Teo` (`:28723`). `Fft` runs only from
/// the two `TriggerExecute(MQ)` sites, `:19889` and `:28829`. The first is inside `M0o` after
/// `:19847` `if Dk!=50 then` and `:19851` `if not gp then`; `gp` is written only at `:5033`,
/// `:5059`, `:5092` and `:5127` (`set gp=true`), i.e. the Lp 3..6 difficulty blocks, while Easy is
/// `:25602` `set Lp=1`. The second requires `uQ!=0`, which only the unreachable `:12489` branch
/// sets (`:12486` `set uQ=1`), and `:28827` `set uQ=0` clears it. So every Easy run stays at the
/// spawn `Rv`; the offsets are a Hard+ round-50 path and are correctly not modelled.
pub fn rv_level(difficulty: crate::episode::Difficulty) -> u32 {
    match difficulty {
        crate::episode::Difficulty::Nightmare => 16,
        _ => 21,
    }
}

/// The exact stage number for `apply_a04q`: the map passes the live `Rv`, not the stage index.
pub fn stage_damage(amount: f64, rv: u32, attack: IncomingAttack) -> f64 {
    apply_a04q(amount, rv, attack)
}

// ---------------------------------------------------------------------------
// cited story route geometry (`ordr/portals.py`)
// ---------------------------------------------------------------------------

/// `ordr/portals.py::LANE_HOLD`: `GetRectCenter(lc)`, the lane waypoint the walk starts from.
///
/// :81242 `set lc=Rect(-5024.,3424.,-4960.,3488.)` - centre `(-4992, 3456)`.
pub const LANE_HOLD: (f64, f64) = (-4992.0, 3456.0);

/// `ordr/portals.py::ENTRY_REGIONS[0]` = `Sc`, the player-0 lane-side entry rect.
///
/// :81290 `set Sc=Rect(-3392.,4864.,-3072.,5120.)` - centre `(-3232, 4992)`.
pub const STORY_ENTRY_P0: (f64, f64) = (-3232.0, 4992.0);

/// `ordr/portals.py::STORY_PADS[0]` = `jc`, the player-0 story pad (`IS[0]` :58185).
///
/// :81286 `set jc=Rect(-7168.,-4864.,-7008.,-4704.)` - centre `(-7088, -4784)`.
pub const STORY_PAD_P0: (f64, f64) = (-7088.0, -4784.0);

/// `ordr/portals.py::STORY_OC_CENTER`: `GetRectCenter(Oc)`, where every stage body spawns.
///
/// :81295 `set Oc=Rect(-6880.,-5184.,-6656.,-4960.)` - centre `(-6768, -5072)`; the spawn itself is
/// :34048 `local unit R7F=CreateUnit(Player(5),$6e303030,GetRectCenterX(Oc),GetRectCenterY(Oc),bj_UNIT_FACING)`.       
///
/// The player-0 route is exactly two walked legs, `lc -> Sc` (`:81242`, `:81290`) and
/// `jc -> Oc` (`:81286`, `:81295`): 2336.0 + sqrt(320^2 + 288^2) = 2_766.515_969_506_358_7. The
/// other cited rects are not on it: `hc` (`:81294` `set hc=Rect(-7072.,-4064.,-5920.,-3552.)`,
/// centre `(-6496, -3808)`) is the exit region, and `Uc` (`:81292`) / `Jc` (`:81293`) are players
/// 2/3 entry rects.
pub const STORY_OC_CENTER: (f64, f64) = (-6768.0, -5072.0);

pub(crate) fn straight_distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// `ordr/portals.py::story_route(...)['walk_distance']` for player 0, as the oracle states it.
///
/// The route is `lane_to_entry_region` (`lc` -> `Sc`, walked) + `entry_region_to_story_pad`
/// (`Sc` -> `jc`, an `FtF` snap) + `story_pad_to_oc` (`jc` -> `Oc`, walked). The snap is charged at
/// zero travel by the oracle, so it contributes no distance. `0, 2766.5159695063587` is the
/// player-0 walk `2336.0 + 430.5159695063587`.
///
/// The oracle measures both walked legs as straight chords between rect centres
/// (`ordr/portals.py:149 straight_line_not_pathing`). This function keeps that number as the
/// oracle-parity reference; [`story_route_walk_on`] is what the episode charges, because the engine
/// walks a body over `war3map.wpm` rather than through the cells the chord crosses.
pub fn story_route_walk() -> f64 {
    straight_distance(LANE_HOLD, STORY_ENTRY_P0) + straight_distance(STORY_PAD_P0, STORY_OC_CENTER)
}

/// The same two walked legs, measured on the map's own walk grid.
///
/// `lc` -> `Sc` is 2,491.8305 units of corridor and `jc` -> `Oc` 430.5160, for 2,922.3465 in place
/// of the oracle's 2,766.5160 chord: 5.63% more walking, and the chord itself crosses 17 cells the
/// map marks `no walk` (all `0x0A` deep water; `pathing::the_order_chords_cross_water_the_walk_goes_around`). Both endpoints are walkable cells of their own walk-ok component
/// (`pathing::the_lane_can_walk_to_the_story_entry_but_not_to_the_exit`), so a grid route exists for
/// each leg, and the `jc`->`Oc` leg happens to lie on its own corridor, so it keeps the chord's
/// length. A leg the grid cannot route (a partial unpack, or a point the grid rejects) falls back
/// to its chord, so the total never disappears. The `Sc` -> `jc` snap stays at zero travel: it is a
/// `SetUnitPosition` snap, not a walk.
pub fn story_route_walk_on(grid: &crate::pathing::PathGrid) -> f64 {
    let leg = |from: (f64, f64), to: (f64, f64)| {
        grid.route_length(from, to)
            .unwrap_or_else(|| straight_distance(from, to))
    };
    leg(LANE_HOLD, STORY_ENTRY_P0) + leg(STORY_PAD_P0, STORY_OC_CENTER)
}

/// `ordr/portals.py::story_engage_seconds(player_id, movespeed)` for player 0, on the oracle's chord.
///
/// `None` where the oracle returns `None` (`story_walk_seconds`, `ordr/episode.py:1954-1960`): an
/// army whose every unit has `umvs <= 0` never engages. Otherwise the walk above divided by the
/// slowest positive movespeed in the army. This is cited straight-line geometry between map rect
/// centres, not pathfinding; [`story_engage_seconds_on`] is the grid-measured twin.
pub fn story_engage_seconds(min_movespeed: f64) -> Option<f64> {
    (min_movespeed > 0.0).then(|| story_route_walk() / min_movespeed)
}

/// [`story_engage_seconds`] over the map's own walk grid: what [`crate::episode::EpisodeState`]
/// charges while the story track is on.
pub fn story_engage_seconds_on(grid: &crate::pathing::PathGrid, min_movespeed: f64) -> Option<f64> {
    (min_movespeed > 0.0).then(|| story_route_walk_on(grid) / min_movespeed)
}

/// `Def1`: piercing-attack damage multiplier, 1.0 at every level (`war3map.w3a` A04Q).
pub const A04Q_PIERCING_TAKEN: f64 = 1.0;

/// `Def5` at level 1 (`war3map.w3a` A04Q).
pub const A04Q_MAGIC_TAKEN_LEVEL1: f64 = 0.75;
/// The per-level `Def5` step (`war3map.w3a` A04Q, 41 rows).
pub const A04Q_MAGIC_TAKEN_STEP: f64 = 0.01;

/// The attack type a hit arrives with, as far as `A04Q` distinguishes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncomingAttack {
    /// Piercing attack: scaled by `Def1`.
    Piercing,
    /// Magic attack or a spell: scaled by `Def5`.
    Magic,
    /// Any other attack type: `Aegr` has no field for it.
    Other,
}

/// `A04Q`'s level for an `Rv` value, clamped to the 41 stored rows.
///
/// The story track passes `rv_level(difficulty)` (21 on Lp 1-5, 16 on nightmare), not the stage
/// index; the function name is kept for the existing callers.
pub fn a04q_level(stage: u32) -> u32 {
    stage.clamp(1, A04Q_LEVELS)
}

/// The `A04Q` row an object-data attack type takes (`ua1t` / base `atkType1` strings):
/// `pierce` is `Def1`, `magic` and `spells` are `Def5` (`Aegr` base text: "damage taken from
/// Piercing attacks ... and spells and Magic attacks"), everything else is unscaled.
/// FOUNDATION checkpoint 13.
pub fn incoming_for_attack_type(kind: &str) -> IncomingAttack {
    match kind {
        "pierce" => IncomingAttack::Piercing,
        "magic" | "spells" => IncomingAttack::Magic,
        _ => IncomingAttack::Other,
    }
}

/// `Def5` at `level`: 0.75 + 0.01 * (level - 1), stored as an engine real (f32).
///
/// The author wrote the decimal value per level, so the row is `f32(0.75 + 0.01*(level-1))`, not
/// the f32 sum of two rounded terms: level 17 is 0.9100000262260437, not 0.9099999666213989.
pub fn a04q_magic_taken(level: u32) -> f64 {
    let level = level.clamp(1, A04Q_LEVELS);
    let steps = f64::from(level - 1);
    f64::from((A04Q_MAGIC_TAKEN_LEVEL1 + A04Q_MAGIC_TAKEN_STEP * steps) as f32)
}

/// The damage-taken multiplier `A04Q` applies at `level` to an incoming attack.
pub fn a04q_damage_scale(level: u32, attack: IncomingAttack) -> f64 {
    match attack {
        IncomingAttack::Piercing => A04Q_PIERCING_TAKEN,
        IncomingAttack::Magic => a04q_magic_taken(level),
        IncomingAttack::Other => 1.0,
    }
}

/// `amount` after `A04Q`'s damage-taken multiplier at `level`.
pub fn apply_a04q(amount: f64, level: u32, attack: IncomingAttack) -> f64 {
    amount * a04q_damage_scale(level, attack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn unpack_dir() -> Option<PathBuf> {
        let mut here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = here.join("waves/ordr-2331-rules/unpack");
            if candidate.join("war3map.w3a").is_file() {
                return Some(candidate);
            }
            if !here.pop() {
                return None;
            }
        }
    }

    /// `war3map.w3a` is the w3u container plus a level word per modification. This reader is
    /// deliberately local: the test must read the file independently of `episode::parse_w3a` so a
    /// shared bug cannot make the assertion agree with itself.
    fn read_a04q(bytes: &[u8]) -> (String, BTreeMap<(String, i32), f64>) {
        let mut pos = 4usize;
        let i32_at = |pos: &mut usize| -> i32 {
            let value = i32::from_le_bytes(bytes[*pos..*pos + 4].try_into().unwrap());
            *pos += 4;
            value
        };
        let mut found = None;
        for _ in 0..2 {
            let count = i32_at(&mut pos);
            for _ in 0..count {
                let original = String::from_utf8_lossy(&bytes[pos..pos + 4]).into_owned();
                let custom = String::from_utf8_lossy(&bytes[pos + 4..pos + 8])
                    .trim_end_matches('\0')
                    .to_owned();
                pos += 8;
                let mods = i32_at(&mut pos);
                let mut fields = BTreeMap::new();
                for _ in 0..mods {
                    let id = String::from_utf8_lossy(&bytes[pos..pos + 4]).into_owned();
                    pos += 4;
                    let kind = i32_at(&mut pos);
                    let level = i32_at(&mut pos);
                    let _unused = i32_at(&mut pos);
                    match kind {
                        0 => {
                            i32_at(&mut pos);
                        }
                        1 | 2 => {
                            let value = f32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
                            pos += 4;
                            fields.insert((id, level), f64::from(value));
                        }
                        _ => {
                            let end = bytes[pos..].iter().position(|&b| b == 0).unwrap() + pos;
                            pos = end + 1;
                        }
                    }
                    pos += 4;
                }
                if custom == "A04Q" {
                    found = Some((original, fields));
                }
            }
        }
        found.expect("A04Q override in war3map.w3a")
    }

    /// The map's own A04Q rows: Def1 is 1.0 at all 41 levels, Def5 is the 41-row ramp the module
    /// asserts, and Def2/Def7/Def8 are the single 0.0 rows the audit calls inert.
    #[test]
    fn the_map_rows_match_the_asserted_ramp() {
        let Some(unpack) = unpack_dir() else {
            eprintln!("SKIP the_map_rows_match_the_asserted_ramp: unpack missing");
            return;
        };
        let bytes = std::fs::read(unpack.join("war3map.w3a")).expect("w3a");
        let (original, fields) = read_a04q(&bytes);
        assert_eq!(original, "Aegr", "A04Q is based on Aegr (Elune's Grace)");

        for level in 1..=A04Q_LEVELS {
            let value = fields
                .get(&("Def1".to_owned(), level as i32))
                .unwrap_or_else(|| panic!("Def1 level {level}"));
            assert_eq!(*value, A04Q_PIERCING_TAKEN, "Def1 level {level}");
        }

        let mut def5_rows = 0usize;
        for ((field, level), value) in &fields {
            if field != "Def5" {
                continue;
            }
            def5_rows += 1;
            assert_eq!(
                *value,
                a04q_magic_taken(*level as u32),
                "Def5 level {level}"
            );
        }
        assert_eq!(def5_rows, 41, "Def5 is written at all 41 levels");

        for field in ["Def2", "Def7", "Def8"] {
            let value = fields
                .get(&(field.to_owned(), 1))
                .unwrap_or_else(|| panic!("{field} level 1 row"));
            assert_eq!(*value, 0.0, "{field}");
        }
    }

    #[test]
    fn the_ramp_hits_the_published_anchors() {
        assert_eq!(a04q_magic_taken(1), 0.75);
        // f32 storage: the file's level-2 row is 0.7599999904632568.
        assert_eq!(a04q_magic_taken(2), 0.759_999_990_463_256_8);
        assert_eq!(a04q_magic_taken(16), 0.899_999_976_158_142_1);
        assert_eq!(a04q_magic_taken(17), 0.910_000_026_226_043_7);
        assert_eq!(a04q_magic_taken(21), 0.949_999_988_079_071);
        assert_eq!(a04q_magic_taken(41), 1.149_999_976_158_142);
        // The engine clamps an ability level to the row count.
        assert_eq!(a04q_magic_taken(99), a04q_magic_taken(41));
        assert_eq!(a04q_level(0), 1);
        assert_eq!(a04q_level(16), 16);
        assert_eq!(a04q_level(99), 41);
    }

    #[test]
    fn piercing_is_untouched_and_magic_scales() {
        assert_eq!(incoming_for_attack_type("pierce"), IncomingAttack::Piercing);
        assert_eq!(incoming_for_attack_type("magic"), IncomingAttack::Magic);
        assert_eq!(incoming_for_attack_type("spells"), IncomingAttack::Magic);
        assert_eq!(incoming_for_attack_type("normal"), IncomingAttack::Other);
        assert_eq!(incoming_for_attack_type("chaos"), IncomingAttack::Other);
        assert_eq!(apply_a04q(1000.0, 16, IncomingAttack::Piercing), 1000.0);
        assert!(
            (apply_a04q(1000.0, 16, IncomingAttack::Magic) - 899.999_976_158_142_1).abs() < 1e-9
        );
        assert_eq!(apply_a04q(1000.0, 16, IncomingAttack::Other), 1000.0);
        // A stage-1 body takes 75% of magic damage; a stage-41 body takes 115%.
        assert!((apply_a04q(400.0, 1, IncomingAttack::Magic) - 300.0).abs() < 1e-6);
        assert!(apply_a04q(400.0, 41, IncomingAttack::Magic) > 400.0);
    }
}
