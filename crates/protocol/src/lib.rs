//! Messages exchanged between the Pixelplein client and server over a
//! WebSocket, one JSON object per text frame.
//!
//! The message types arrive in milestone M2.

/// Version of the wire protocol. The server refuses clients that speak
/// another version.
pub const PROTOCOL_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_version_starts_at_one() {
        assert_eq!(PROTOCOL_VERSION, 1);
    }
}
