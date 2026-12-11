use thiserror::Error;

/// Engine error type. Messages are written for an RF engineer, not a parser.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum Error {
    /// The user's specification is internally contradictory or unbuildable.
    #[error("{0}")]
    InvalidSpec(String),
    /// Synthesis could not produce a network that meets the request.
    #[error("synthesis failed: {0}")]
    Synthesis(String),
    /// Text or file content could not be parsed.
    #[error("parse error: {0}")]
    Parse(String),
    /// Filesystem or transport failure, already formatted for display.
    #[error("{0}")]
    Io(String),
    /// A measurement or imported data set is inconsistent with the request.
    #[error("{0}")]
    Measurement(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Parse(format!("JSON: {e}"))
    }
}
