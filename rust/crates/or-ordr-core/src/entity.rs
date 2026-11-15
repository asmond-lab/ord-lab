//! Spawned-object model: a temporary unit that a rule creates, the abilities it carries, and the
//! timed life that removes it again.
//!
//! The simulator already reasons about army units and lane rows, but a body created *by* a rule
//! had no representation. Three map rules need exactly that:
//!
//! * `navi:CPo:1` - `RNF` `:26299-:26309` creates `$68304635` (h0F5) at the spell target for
//!   `go` = Player(4) (`:78810`), adds `$41304a57` (A0JW), orders `stomp`, then applies
//!   `UnitApplyTimedLife(rNF,$42487765,1.)` at `:26306` while the body carries Aloc (`:26305`).
//!   h0F5's own w3u row carries Aloc, so the timed life always runs.
//! * `navi:gPo:2` - a successful bounty roll creates `$68303735` (h075) at the centre of the
//!   player's `vj` rect facing 270 (`:63860`) and then removes `$416d6f76` (Amov) from it
//!   (`:63861`).
//! * the `A0KQ` chest handler `o9F` (`:62547-:62566`) needs an h075 body to open; h075 is the
//!   only unit whose w3u `uabi` carries A0KQ.
//!
//! # Serialisation
//!
//! Every field of [`Spawned`] and [`Spawns`] is `#[serde(skip)]`. The `golden-episodes` layer
//! compares round snapshots, so a new field must not move the serialised shape at all (the
//! snapshot of [`crate::episode::EpisodeState`] is hand-built from scalars, but the state itself
//! also round-trips through serde for checkpoints).

use serde::{Deserialize, Serialize};

/// `$68304635` (h0F5): the RNF War Stomp body.
pub const H0F5_RAW: &str = "h0F5";

/// `$68303735` (h075): the bounty chest, the only carrier of A0KQ.
pub const H075_RAW: &str = "h075";

/// `$68304252` (h0BR): the 꾸러미상자 body, the only `A149` carrier in `war3map.w3u`.
///
/// `uyo` :23214-:23246 runs as this unit's use handler: the wrapper kills the box (:23273), so a
/// fine box is consumed by one `open_bundle:<cast>`.
pub const H0BR_RAW: &str = "h0BR";

/// `$41304a57` (A0JW): the War Stomp ability added to the h0F5 body on creation (`:26303`).
pub const A0JW: &str = "A0JW";

/// `$416d6f76` (Amov): the movement ability stripped from a freshly created h075 (`:63861`).
pub const AMOV: &str = "Amov";

/// `go` = Player(4) (`:78810`): the owner of the RNF summon (`:26302`).
pub const RNF_OWNER: u32 = 4;

/// `UnitApplyTimedLife(rNF,$42487765,1.)` (`:26306`): the h0F5 body lives exactly 1 second.
pub const H0F5_TIMED_LIFE: f64 = 1.0;

/// The tolerance used when the 0.1 s tick grid lands on the stated lifetime. Ten subtractions of
/// 0.1 from 1.0 do not reach exactly 0.0 in binary floating point, and the map's timer does not
/// carry that error either.
const LIFE_EPSILON: f64 = 1e-9;

/// The four `vj` rect centres the bounty spawn indexes by player (`GetRectCenterX/Y(vj[N0o])`,
/// `:63860`).
///
/// `vj[0]=Bi`, `vj[1]=di`, `vj[2]=qi`, `vj[3]=fi` (`:58177-:58180`); the rect literals are
/// `Bi=Rect(-3264.,4032.,-3136.,4160.)`, `di=Rect(2752.,4032.,2880.,4160.)`,
/// `qi=Rect(-3264.,-1088.,-3136.,-960.)` and `fi=Rect(2752.,-1088.,2880.,-960.)`
/// (`:81278-:81281`).
pub const VJ_CENTRES: [(f64, f64); 4] = [
    (-3200.0, 4096.0),
    (2816.0, 4096.0),
    (-3200.0, -1024.0),
    (2816.0, -1024.0),
];

/// One body a rule created, with only the properties those rules read.
///
/// The RNF summons carry no mana model, no facing and no order state: `stomp` is applied at cast
/// time by the caller, and the 270 facing `:63860` is engine decoration nothing here reads, so
/// neither is a field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spawned {
    /// The unit rawcode the rule created: `$68304635` (h0F5) or `$68303735` (h075).
    #[serde(skip)]
    pub rawcode: String,
    /// `GetOwningPlayer` of the created unit: Player(4) for the RNF body (`:78810`), Player(N0o)
    /// for the bounty (`:63860`).
    #[serde(skip)]
    pub owner: u32,
    /// Creation position: the spell target point for RNF (`:26300-:26302`), the `vj[N0o]` rect
    /// centre for the bounty (`:63860`).
    #[serde(skip)]
    pub position: (f64, f64),
    /// Seconds left of the body's `UnitApplyTimedLife`, or `None` when the creation has no timed
    /// life (the bounty chest). Reaching zero removes the body, like the engine timer.
    #[serde(skip)]
    pub remaining_life: Option<f64>,
    /// The live ability list: the w3u `uabi` rows plus anything the rule adds on creation
    /// (A0JW for h0F5, `:26303`). Amov is removed from the list when `:63861` strips it.
    #[serde(skip)]
    pub abilities: Vec<String>,
    /// The w3u `uhpm` of the created unit.
    #[serde(skip)]
    pub hp: f64,
    /// `Some(true)` when the creating rule issued `UnitRemoveAbility(...,Amov)` (`:63861`),
    /// `None` when the rule has no such statement (h0F5 keeps its movement ability).
    #[serde(skip)]
    pub amov_stripped: Option<bool>,
}

impl Spawned {
    /// A body with no timed life and no strip; use the struct update syntax for the rest.
    pub fn new(rawcode: &str, owner: u32, position: (f64, f64), hp: f64) -> Self {
        Self {
            rawcode: rawcode.to_owned(),
            owner,
            position,
            remaining_life: None,
            abilities: Vec::new(),
            hp,
            amov_stripped: None,
        }
    }
}

/// The live spawned bodies, in creation order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Spawns {
    #[serde(skip)]
    bodies: Vec<Spawned>,
}

impl Spawns {
    /// Add one body and return its index.
    pub fn create(&mut self, spawn: Spawned) -> usize {
        self.bodies.push(spawn);
        self.bodies.len() - 1
    }

    /// First live body with this rawcode, in creation order.
    pub fn find(&self, rawcode: &str) -> Option<&Spawned> {
        self.bodies.iter().find(|body| body.rawcode == rawcode)
    }

    /// Mutable first body with this rawcode, for the chest interaction.
    pub fn find_mut(&mut self, rawcode: &str) -> Option<&mut Spawned> {
        self.bodies.iter_mut().find(|body| body.rawcode == rawcode)
    }

    /// Every live body, in creation order.
    pub fn bodies(&self) -> &[Spawned] {
        &self.bodies
    }

    pub fn len(&self) -> usize {
        self.bodies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    /// Charge `dt` against every timed life and expire the bodies whose life reached zero.
    ///
    /// `UnitApplyTimedLife` removes the unit when its timer runs out, so the body is gone at the
    /// end of the tick that reaches its stated duration. Bodies with `remaining_life == None` are
    /// untouched.
    pub fn tick(&mut self, dt: f64) {
        let mut any_expired = false;
        for body in &mut self.bodies {
            if let Some(remaining) = body.remaining_life.as_mut() {
                *remaining -= dt;
                if *remaining <= LIFE_EPSILON {
                    any_expired = true;
                }
            }
        }
        if any_expired {
            self.bodies
                .retain(|body| body.remaining_life.is_none_or(|left| left > LIFE_EPSILON));
        }
    }

    /// Remove the body at `index`, returning it.
    pub fn remove(&mut self, index: usize) -> Option<Spawned> {
        if index < self.bodies.len() {
            Some(self.bodies.remove(index))
        } else {
            None
        }
    }

    /// Remove the first body with this rawcode, returning it.
    pub fn remove_first(&mut self, rawcode: &str) -> Option<Spawned> {
        let index = self
            .bodies
            .iter()
            .position(|body| body.rawcode == rawcode)?;
        Some(self.bodies.remove(index))
    }
}
