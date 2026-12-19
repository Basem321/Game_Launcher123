//! Explicitly disabled FEC boundary; no parity is advertised or transmitted.

use crate::error::{EngineError, Result};

pub trait FecStrategy {
    fn encode_group(&mut self, packets: &[Vec<u8>]) -> Result<Vec<Vec<u8>>>;
    fn recover_group(
        &mut self,
        packets: &[Option<Vec<u8>>],
        parity: &[Vec<u8>],
    ) -> Result<Vec<Vec<u8>>>;
}

#[derive(Debug, Default)]
pub struct DisabledFec;

impl FecStrategy for DisabledFec {
    fn encode_group(&mut self, _packets: &[Vec<u8>]) -> Result<Vec<Vec<u8>>> {
        Err(EngineError::new(
            "FecUnavailable",
            "no negotiated end-to-end FEC mode is implemented",
        ))
    }

    fn recover_group(
        &mut self,
        _packets: &[Option<Vec<u8>>],
        _parity: &[Vec<u8>],
    ) -> Result<Vec<Vec<u8>>> {
        Err(EngineError::new(
            "FecUnavailable",
            "no negotiated end-to-end FEC mode is implemented",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fec_never_claims_protection() {
        assert_eq!(
            DisabledFec.encode_group(&[vec![1]]).unwrap_err().code,
            "FecUnavailable"
        );
    }
}
