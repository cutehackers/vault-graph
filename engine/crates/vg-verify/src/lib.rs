//! Layer 5: verification.
//!
//! This crate turns a tool call into an action, puts the action into a
//! sandbox copy of the ontology and checks the rules. It also finds terms in
//! text. It never calls a model server and never writes files.

mod checker;
mod error;
mod gate;
mod lookup;

pub use checker::{RuleChecker, ShaclChecker, ShapeViolation};
pub use error::VerifyError;
pub use gate::{Gate, blocks, written_by_hand};
pub use lookup::{Lookup, lookup};
