//! Layer 2: files of the vg engine.
//!
//! This crate reads and writes the original Turtle files, the review queue,
//! the logs and the record of user prompts. It does not judge content.

mod config;
mod error;
mod ontology;
mod records;
mod store;

pub use config::{BuildConfig, Config, ModelConfig, ModelsConfig};
pub use error::StoreError;
pub use ontology::{ConceptInfo, FactInfo, Ontology, RuleInfo};
pub use records::{ChangeRecord, PromptRecord, VerdictRecord, now};
pub use store::{OriginalProblem, Store};
