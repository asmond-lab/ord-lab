//! Synchronous simulator core for the ord-lab map, in pure Rust.
//!
//! JASS-exact integer and RNG semantics first, then the map rules, each one carrying its
//! [`cite::Cite`] into the recovered script. The frozen fixtures under `rust/oracle/` are the
//! authority for the rounds they recorded; the Python oracle that produced them was removed when
//! the repository went pure Rust.

#![forbid(unsafe_code)]

pub mod audit;
pub mod berry;
pub mod cite;
pub mod entity;
pub mod env;
pub mod episode;
pub mod fusion;
pub mod hero;
pub mod hidden;
pub mod item_flags;
pub mod jass;
pub mod jass_vm;
pub mod lane;
pub mod misc;
pub mod mission;
pub mod nav;
pub mod objects;
pub mod pathing;
pub mod quest;
pub mod rng;
pub mod rust_cites;
pub mod spell;
pub mod story;
pub mod traits;
pub mod unit;
pub mod unpack;
pub mod upgrades;
pub mod wildcard;

pub use cite::{Cite, CiteError, CitedRule, Corpus};
pub use episode::{Difficulty, EpisodeConfig, EpisodeResult, EpisodeState, EpisodeStatus};
pub use rng::{SharedOi, ROLL_MODULUS, ROLL_MULTIPLIER};
pub use unpack::{h, jass_int, jass_rawcode, load_script, load_wts};
