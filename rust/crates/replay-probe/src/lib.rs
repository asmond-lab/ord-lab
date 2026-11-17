//! `.w3g` replay probing: a structured order timeline for the learner, the selection stream that
//! says which units issued those orders, and the raw opcode tally the `replay-probe` binary prints.
//!
//! The binary and the library share [`timeline::fourcc_label`] and the right-click payload scan so
//! the tally and the timeline cannot disagree about what an order is.

pub mod selection;
pub mod timeline;
