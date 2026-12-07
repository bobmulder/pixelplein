//! Turning messages into WebSocket text frames and back.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Largest text frame either side accepts, in bytes. Big enough for a
/// snapshot of a full Plek, small enough to refuse junk cheaply.
pub const MAX_FRAME_BYTES: usize = 64 * 1024;

/// Encodes a message as the text of one WebSocket frame.
pub fn encode<T: Serialize>(msg: &T) -> String {
    // Our message types contain only strings, numbers, enums and
    // collections of those, so serializing them to JSON cannot fail.
    match serde_json::to_string(msg) {
        Ok(text) => text,
        Err(err) => unreachable!("protocol messages always serialize: {err}"),
    }
}

/// Decodes the text of one WebSocket frame into a message.
pub fn decode<T: DeserializeOwned>(frame: &str) -> Result<T, DecodeError> {
    if frame.len() > MAX_FRAME_BYTES {
        return Err(DecodeError::TooLarge { bytes: frame.len() });
    }
    serde_json::from_str(frame).map_err(|err| DecodeError::Invalid(err.to_string()))
}

/// Why a frame could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The frame is larger than [`MAX_FRAME_BYTES`].
    TooLarge { bytes: usize },
    /// The frame is not valid JSON or not a known message.
    Invalid(String),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { bytes } => {
                write!(f, "frame of {bytes} bytes exceeds {MAX_FRAME_BYTES}")
            }
            Self::Invalid(reason) => write!(f, "invalid message: {reason}"),
        }
    }
}

impl std::error::Error for DecodeError {}
