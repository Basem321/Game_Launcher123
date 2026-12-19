//! Structured, secret-free errors shared by transport, commands, and tests.

use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineError {
    pub code: String,
    pub message: String,
}

impl EngineError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("InvalidConfiguration", message)
    }

    pub fn rejected(message: impl Into<String>) -> Self {
        Self::new("Rejected", message)
    }

    pub fn io(context: &str, error: &std::io::Error) -> Self {
        Self::new("SocketError", format!("{context}: {error}"))
    }

    pub fn remote_disabled() -> Self {
        Self::new(
            "RemoteModeDisabled",
            "custom non-loopback peers require a production authenticated handshake; only the local simulator is enabled",
        )
    }
}

impl Display for EngineError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for EngineError {}

pub type Result<T> = std::result::Result<T, EngineError>;
