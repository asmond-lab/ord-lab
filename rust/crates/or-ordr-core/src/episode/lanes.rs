//! The evolution lanes and the timer contract (`EVOLUTION_ACTIVATION_SECONDS`, the 0.02 s
//! step, and the 101st callback).

use super::*;

// ---------------------------------------------------------------------------
// evolution lanes (contract §1-§2, §4)
// ---------------------------------------------------------------------------

/// The four evolution lanes. `Vdt = A9A1 level - 1` (`ddt` `:49377`) and every stamp site writes
/// `lane+1` for a lane in `0..=3` (`:8593` `SetUnitAbilityLevel(gZo,$41393031,mZo+1)`,
/// `:36721` with the `if CJt>=4 then return` guard at `:36712`, `:52242`, `:58299`), so a tag of
/// 5 or more cannot be produced by the map.
pub const EVOLUTION_LANES: usize = 4;
/// `$8c`: the activation threshold (`ddt` `:49385 if JQ[Vdt]==$8c then`).
pub const EVOLUTION_EXP_TARGET: i64 = 140;
/// The A9A1 tag the model stamps on every Player(6) line row: the single modelled lane 0.
pub const LANE_ZERO_TAG: u8 = 1;

/// `Vdt = GetUnitAbilityLevel(unit,A9A1) - 1` (`ddt` `:49371-:49377`), or `None` when the tag is 0
/// (untagged, `:49374`) or outside the four-array range.
pub fn evolution_lane(tag_level: u8) -> Option<usize> {
    match tag_level {
        1..=4 => Some(usize::from(tag_level) - 1),
        _ => None,
    }
}

/// One lane's evolution state: `JQ[Vdt]`, `UQ[Vdt]`, `CQ[Vdt]` and the timer slot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EvolutionLane {
    /// `JQ[Vdt]`: exp, displayed as `"N / 140"` (`:22077`, `:49384`, `:49405`).
    pub exp: i64,
    /// `UQ[Vdt]`: the paused `hQ` body unit type (`:22070`, nulled at `:35830`).
    pub body: Option<String>,
    /// `CQ[Vdt]`: activated / no more exp (`:49386`, also `:30470`).
    pub activated: bool,
    /// `Jg/ig/hg[Bdt]`: this lane's 0.02 s activation timer (`:49400-:49403`).
    pub timer: Option<EvolutionTimer>,
}

// ---------------------------------------------------------------------------
// evolution timer (contract §2: the replacement is the 101st 0.02 s callback)
// ---------------------------------------------------------------------------

/// Seconds from the 140th exp to the replacement unit: 100 fade callbacks plus the 101st.
pub const EVOLUTION_ACTIVATION_SECONDS: f64 = 2.02;
/// Timer period (`TimerStart(..., .02, true, Mb)`).
pub const EVOLUTION_TIMER_STEP: f64 = 0.02;

/// Bit-exact model of the map's 0.02 s repeating activation timer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EvolutionTimer {
    pub started_at: f64,
    pub callbacks: u32,
}

impl EvolutionTimer {
    pub fn start(now: f64) -> Self {
        Self {
            started_at: now,
            callbacks: 0,
        }
    }

    /// Fire every callback whose due time is `<= now`; returns the number fired this call.
    pub fn advance_to(&mut self, now: f64) -> u32 {
        let mut fired = 0;
        while self.callbacks < 101 {
            let due = self.started_at + f64::from(self.callbacks + 1) * EVOLUTION_TIMER_STEP;
            if due > now + 1e-9 {
                break;
            }
            self.callbacks += 1;
            fired += 1;
        }
        fired
    }

    /// The 101st callback has run: hide/kill the body and create the real unit.
    pub fn replacement_due(&self) -> bool {
        self.callbacks >= 101
    }

    /// Python's `game_now() >= activate_at` with `activate_at = now + 2.0`, kept for comparison.
    pub fn python_shortcut_due(&self, now: f64) -> bool {
        now + 1e-9 >= self.started_at + 2.0
    }
}
