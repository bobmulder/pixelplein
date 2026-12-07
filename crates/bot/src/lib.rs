//! Headless Pixelplein test client.
//!
//! Used by the server's integration tests and as a load-test CLI. The
//! WebSocket client arrives in milestone M3.

/// Protocol version this bot speaks.
pub fn protocol_version() -> u32 {
    pixelplein_protocol::PROTOCOL_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_current_protocol() {
        assert_eq!(protocol_version(), pixelplein_protocol::PROTOCOL_VERSION);
    }
}
