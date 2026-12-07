use thiserror::Error;
use vg_model::ModelError;
use vg_reason::ReasonError;
use vg_store::StoreError;

/// Errors of the build layer.
#[derive(Debug, Error)]
pub enum BuildError {
    /// The model server could not be reached or answered with an error.
    #[error("model server request to {url} failed: {message}")]
    Server {
        /// The address that was called.
        url: String,
        /// What went wrong.
        message: String,
    },
    /// The model answered, but not in the requested shape.
    #[error("the model output does not match the schema: {0}")]
    BadModelOutput(String),
    /// An item is not usable.
    #[error("invalid item: {0}")]
    Invalid(String),
    /// A store operation failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A model-layer check failed.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// The reasoner failed.
    #[error(transparent)]
    Reason(#[from] ReasonError),
}
