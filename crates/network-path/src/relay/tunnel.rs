//! Authenticated loopback tunnel relay boundary. Non-loopback activation is
//! rejected until an authenticated remote enrollment/handshake exists.

use crate::error::{EngineError, Result};

pub struct TunnelRelay;

impl TunnelRelay {
    pub fn reject_remote() -> Result<Self> {
        Err(EngineError::remote_disabled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_tunnel_activation_stays_disabled() {
        let error = TunnelRelay::reject_remote()
            .err()
            .expect("remote tunnel activation must be rejected");
        assert_eq!(error.code, "RemoteModeDisabled");
    }
}
