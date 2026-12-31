pub mod classifier;
pub mod download;
pub mod feed_fetch;
pub mod ffmpeg;
pub mod transcribe;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("HTTP request failed: {0}")]
    Http(String),
    #[error("I/O failed: {0}")]
    Io(String),
    #[error("media process failed: {0}")]
    Process(String),
    #[error("could not parse response: {0}")]
    Parse(String),
    #[error("unexpected HTTP status: {0}")]
    Status(String),
}
