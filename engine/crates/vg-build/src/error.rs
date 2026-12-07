use thiserror::Error;
use vg_model::ModelError;
use vg_reason::ReasonError;
use vg_store::StoreError;

#[derive(Debug, Error)]
pub enum BuildError {
    #[error("model server request to {url} failed: {message}")]
    Server { url: String, message: String },
    #[error("the model output does not match the schema: {0}")]
    BadModelOutput(String),
    #[error("invalid item: {0}")]
    Invalid(String),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error(transparent)]
    Reason(#[from] ReasonError),
}
