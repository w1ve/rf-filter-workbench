use thiserror::Error;

/// Errors from the instrument layer. Messages are for the user, not a log.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum DeviceError {
    #[error("{0}")]
    Transport(String),
    #[error("the instrument did not answer within {0} ms")]
    Timeout(u32),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    InvalidConfig(String),
}

pub type Result<T> = std::result::Result<T, DeviceError>;
