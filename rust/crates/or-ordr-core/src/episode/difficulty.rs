//! The difficulty ladder and the clocks that follow from it (`round_seconds`, the oracle's
//! own round length, and the story deadline).

use super::*;

/// Map difficulty, in ladder order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum Difficulty {
    #[default]
    Easy = 1,
    Normal = 2,
    Hard = 3,
    Hell = 4,
    God = 5,
    Nightmare = 6,
}

impl Difficulty {
    pub const ALL: [Difficulty; 6] = [
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::Hell,
        Difficulty::God,
        Difficulty::Nightmare,
    ];

    pub const fn korean_name(self) -> &'static str {
        match self {
            Self::Easy => "쉬움",
            Self::Normal => "보통",
            Self::Hard => "어려움",
            Self::Hell => "지옥",
            Self::God => "신",
            Self::Nightmare => "악몽",
        }
    }

    /// `rules.unit_count_limit`: EASY/NORMAL 100, HARD 80, HELL/GOD/NIGHTMARE 70; GOD/NIGHTMARE
    /// drop to 55/50 once round 41 is reached.
    pub fn line_limit(self, round: u32) -> u32 {
        match self {
            Self::Easy | Self::Normal => 100,
            Self::Hard => 80,
            Self::Hell => 70,
            Self::God => {
                if round >= 41 {
                    55
                } else {
                    70
                }
            }
            Self::Nightmare => {
                if round >= 41 {
                    50
                } else {
                    70
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown difficulty {0:?}; expected easy, normal, hard, hell, god or nightmare")]
pub struct DifficultyError(pub String);

impl FromStr for Difficulty {
    type Err = DifficultyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "easy" => Ok(Self::Easy),
            "normal" => Ok(Self::Normal),
            "hard" => Ok(Self::Hard),
            "hell" => Ok(Self::Hell),
            "god" => Ok(Self::God),
            "nightmare" => Ok(Self::Nightmare),
            _ => Err(DifficultyError(value.to_owned())),
        }
    }
}

/// `rules.round_seconds`: 60 s on boss rounds (1..=50 divisible by 10); otherwise 35 s for rounds
/// 1-49 and 32 s for rounds 51+ (round 50 is itself a boss round).
///
/// Map evidence: `integer Gv=35` (:639) is the non-boss round timer `I0o` uses
/// (`TimerStart(Mk,Gv,false,vH)`, :15423); `M0o` lowers it once, at the round-50 transition, and
/// only on Lp>=3 (`set Gv=32`, :19881, gated on `gp` :19851). Easy and normal never play a round
/// past 50 (they clear on entering 41/51), so the 32 s branch is reached only by hard and up.
/// Round 50 itself is a boss round and keeps the 60 s timer (:15418).
///
/// DELIBERATE DIVERGENCE from the Python oracle: `ordr/rules.py:round_seconds` returns 32 s for
/// every non-boss round, so the oracle under-counts rounds 1-49 by 3 s each. Rust follows the map.
/// Layer-3 parity moves as a result (recorded in `rust/notes/defeat_conditions.md`); the golden
/// fixture deliberately keeps the oracle's values.
pub fn round_seconds(round: u32) -> u32 {
    if round > 0 && round <= 50 && round.is_multiple_of(10) {
        60
    } else if round > 0 && round < 50 {
        35
    } else {
        32
    }
}

/// The Python oracle's round clock: 60 s on boss rounds, 32 s otherwise (`ordr/rules.py`). Kept for
/// `EpisodeConfig::oracle_compat` only; the map rule is [`round_seconds`].
pub fn oracle_round_seconds(round: u32) -> u32 {
    if round > 0 && round <= 50 && round.is_multiple_of(10) {
        60
    } else {
        32
    }
}

/// The round-35 story deadline thresholds (`o0o` `ffo==35`: :62255 `rv<=9`, :62267 `rv<=11`,
/// :62279 `rv<=12`, :62291 `rv<=13`). Easy and normal have no branch (`None`).
pub fn story_deadline(difficulty: Difficulty) -> Option<i64> {
    match difficulty {
        Difficulty::Easy | Difficulty::Normal => None,
        Difficulty::Hard => Some(9),
        Difficulty::Hell => Some(11),
        Difficulty::God => Some(12),
        Difficulty::Nightmare => Some(13),
    }
}
