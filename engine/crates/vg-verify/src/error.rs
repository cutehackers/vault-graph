use thiserror::Error;

#[derive(Debug, Error)]
pub enum VerifyError {
    #[error("cannot read {what} as Turtle: {message}")]
    Rdf { what: &'static str, message: String },
    #[error("the rules are not valid SHACL: {0}")]
    Shapes(String),
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("action {action} has an invalid pattern: {message}")]
    Pattern { action: String, message: String },
    #[error(transparent)]
    Store(#[from] vg_store::StoreError),
}
