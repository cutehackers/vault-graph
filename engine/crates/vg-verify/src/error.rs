use thiserror::Error;

#[derive(Debug, Error)]
pub enum VerifyError {
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("action {action} has an invalid pattern: {message}")]
    Pattern { action: String, message: String },
    #[error(transparent)]
    Store(#[from] vg_store::StoreError),
}
