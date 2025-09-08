use thiserror::Error;

#[derive(Error, Debug)]
pub enum BrainstoreError {
    #[error("not found")]
    NotFound,
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}
