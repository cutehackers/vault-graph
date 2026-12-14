use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModelError {
    #[error("cannot make an identifier from {0:?}")]
    EmptySlug(String),
    #[error("constraint {kind} needs a parameter and at least one value")]
    IncompleteConstraint { kind: &'static str },
    #[error("cannot read trace record: {0}")]
    InvalidTrace(String),
}
