
// ---------------------------------------------------------------------------------------------
// Fidelity gate (step 43/44 port of `ordr/eval_preflight.py` + `ordr/action_audit.py`)
// ---------------------------------------------------------------------------------------------
//
// The citation verifier above keeps requirement (1) alive per rule. This second half answers a
// different question: which action families are modelled well enough that training or evaluation
// at a stage is honest. The authority is the 65-family catalog below, ported from
// `ordr/action_audit.families()`, with the four audited status changes recorded in each `reason`.
//
// The gate is fail-closed. A family blocks unless it is `Full`, or `EngineApprox` with engine-
// external evidence registered in `docs/engine-external-evidence.md`, or `Partial` whose whole
// split remainder is isekai-tagged while the run is in `Mode::Off`. No flag, environment variable
// or argument skips it, and `require_eval_ready` is meant to be the first statement of every
// promotion / training-trigger function.

use std::collections::HashSet;
use std::fmt;

use crate::episode::Difficulty;

/// The registered engine-external evidence, embedded at compile time.
///
/// R1 of [`engine_approx_evidenced`] checks every catalog URL against exactly this text; a doc edit
/// changes the gate on the next build instead of letting the catalog drift from its evidence.
pub const EVIDENCE_DOC: &str = include_str!("../../../../docs/engine-external-evidence.md");

/// Number of action families the catalog must hold.
pub const FAMILY_COUNT: usize = 65;

/// What the audit says about one action family.
///
/// `full` requires the source effect, conditions, follow-ups and timing to be modelled.
/// `engine-approx` means every map-data part is modelled and only pure engine runtime behaviour
/// (target acquisition, pathing, order timing) remains, evidenced outside the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fidelity {
    Full,
    Partial,
    EngineApprox,
    Alias,
}

/// One engine-external statement: where it comes from, its verbatim quote, and the residual it
/// covers. The quote and residual are not decoration - R1/R2 bind the family to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineExternal {
    pub url: String,
    pub quote: String,
    pub residual: String,
}

/// One action family and its fidelity verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Family {
    pub id: &'static str,
    pub fidelity: Fidelity,
    /// Why the verdict is what it is, with the map line citations that earned it.
    pub reason: String,
    /// What is still unmodelled. For `EngineApprox` these are the leaves of the engine-external
    /// residuals: R2 refuses the family unless each one is covered by a registered residual.
    pub remaining_unmodelled: Vec<String>,
    pub engine_external: Vec<EngineExternal>,
    /// Recorded census label: every remaining item of this family is isekai-tagged. The gate does
    /// NOT read this flag - it re-derives scope with the string filter in [`is_isekai_only`], so a
    /// stale label cannot widen what the gate lets through.
    pub isekai_only: bool,
}

/// The 이세계 (isekai) mode toggle. `Off` scopes isekai-tagged residuals away; `Isekai` keeps them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    /// dx is false: the 이세계 blocks (:5173-:5181, `set dx=true` :5180) never run.
    #[default]
    Off,
    /// dx is true: every isekai-tagged residual is in scope.
    Isekai,
}

/// Why the gate refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    /// The catalog itself is not evaluable (wrong size or duplicate ids). This is an error, not a
    /// pass: an unreadable gate must never look ready.
    CatalogNotEvaluable { detail: &'static str },
    /// At least one family is not full at `difficulty` / `mode`.
    FamiliesNotReady {
        difficulty: Difficulty,
        mode: Mode,
        gaps: Vec<&'static str>,
    },
}

impl GateError {
    /// The blocking family ids, empty for a catalog error.
    pub fn gaps(&self) -> &[&'static str] {
        match self {
            Self::FamiliesNotReady { gaps, .. } => gaps,
            Self::CatalogNotEvaluable { .. } => &[],
        }
    }
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CatalogNotEvaluable { detail } => write!(f, "catalog is not evaluable: {detail}"),
            Self::FamiliesNotReady {
                difficulty,
                mode,
                gaps,
            } => write!(
                f,
                "{} action families not full at {:?} (mode {:?}): {}",
                gaps.len(),
                difficulty,
                mode,
                gaps.join(", ")
            ),
        }
    }
}

impl std::error::Error for GateError {}

struct Spec {
    id: &'static str,
    fidelity: Fidelity,
    reason: &'static str,
    remaining: &'static [&'static str],
    engine_external: &'static [(&'static str, &'static str, &'static str)],
    isekai_only: bool,
}

const SPECS: &[Spec] = &[
