use thiserror::Error;

/// Errors of the model layer.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModelError {
    /// The text has no character that can be part of an identifier.
    #[error("cannot make an identifier from {0:?}")]
    EmptySlug(String),
    /// A rule draft names a constraint kind that needs a parameter but gives none.
    #[error("constraint {kind} needs a parameter and at least one value")]
    IncompleteConstraint {
        /// The constraint kind as written in the draft.
        kind: &'static str,
    },
}
