use thiserror::Error;
use vg_model::ModelError;
use vg_reason::ReasonError;
use vg_store::StoreError;

#[derive(Debug, Error)]
pub enum BuildError {
    #[error("invalid item: {0}")]
    Invalid(String),
    #[error("document extraction failed: {0}")]
    Extraction(String),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error(transparent)]
    Reason(#[from] ReasonError),
}
