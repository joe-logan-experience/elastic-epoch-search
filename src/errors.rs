use thiserror::Error;

#[derive(Error, Debug)]
pub enum TantivystoreError {
    #[error("not found")]
    NotFound,
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}
