//! Host credentials are read by numeric slot, separately from settings and
//! model requests. M0 has no external credential store or real API keys.
use std::{collections::BTreeSet, fmt};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CredentialError {
    #[error("凭据槽位未配置")]
    Missing,
    #[error("凭据无效")]
    Invalid,
}

/// A short-lived value for the model adapter. No Display, serialization or
/// implicit string conversion. Do not retain it in an account or call ledger.
pub struct Credential(String);

impl Credential {
    pub fn new(value: String) -> Result<Self, CredentialError> {
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(CredentialError::Invalid);
        }
        Ok(Self(value))
    }

    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credential([redacted])")
    }
}

pub trait CredentialReader: Send + Sync {
    fn read(&self, slot: u32) -> Result<Credential, CredentialError>;
}

/// Offline test double. Retains only the set of configured slots and generates
/// a synthetic, unusable credential on demand. No environment/file fallback.
#[derive(Default)]
pub struct FakeCredentials {
    slots: BTreeSet<u32>,
}

impl FakeCredentials {
    pub fn new(slots: impl IntoIterator<Item = u32>) -> Self {
        Self {
            slots: slots.into_iter().collect(),
        }
    }
}

impl CredentialReader for FakeCredentials {
    fn read(&self, slot: u32) -> Result<Credential, CredentialError> {
        if !self.slots.contains(&slot) {
            return Err(CredentialError::Missing);
        }
        Credential::new(format!("offline-synthetic-{slot}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_slots_resolve_and_never_fall_back() {
        let reader: &dyn CredentialReader = &FakeCredentials::new([0, 42]);
        assert_eq!(
            reader.read(0).unwrap().expose_secret(),
            "offline-synthetic-0"
        );
        assert_eq!(
            reader.read(42).unwrap().expose_secret(),
            "offline-synthetic-42"
        );
        assert_eq!(reader.read(1).unwrap_err(), CredentialError::Missing);
        assert_eq!(
            FakeCredentials::default().read(0).unwrap_err(),
            CredentialError::Missing
        );
    }

    #[test]
    fn debug_and_errors_never_print_the_secret() {
        let result = Credential::new("sensitive-example".into());
        assert_eq!(format!("{result:?}"), "Ok(Credential([redacted]))");
        for invalid in ["", "   ", "sensitive-example\n", "\0"] {
            let err = Credential::new(invalid.into()).unwrap_err();
            assert_eq!(err, CredentialError::Invalid);
            assert!(!format!("{err:?}{err}").contains("sensitive-example"));
        }
    }
}
