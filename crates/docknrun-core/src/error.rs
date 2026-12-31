use thiserror::Error;

pub type Result<T> = std::result::Result<T, DocknrunError>;

#[derive(Debug, Error)]
pub enum DocknrunError {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Docker error: {0}")]
    Docker(String),

    #[error("ZIP extraction error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("invalid command syntax: {0}")]
    CommandParse(String),

    #[error("{0}")]
    Other(String),
}

impl From<bollard::errors::Error> for DocknrunError {
    fn from(err: bollard::errors::Error) -> Self {
        Self::Docker(err.to_string())
    }
}
