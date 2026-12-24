use super::StoreError;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::{fmt, str::FromStr};
use subtle::ConstantTimeEq;

pub trait ReadingEntropy: Send + Sync {
    fn fill(&self, dest: &mut [u8]) -> Result<(), StoreError>;
}

pub struct SecureReadingEntropy;

impl ReadingEntropy for SecureReadingEntropy {
    fn fill(&self, dest: &mut [u8]) -> Result<(), StoreError> {
        getrandom::getrandom(dest).map_err(|_| StoreError::Unavailable)
    }
}

macro_rules! opaque_id {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn generate(entropy: &dyn ReadingEntropy) -> Result<Self, StoreError> {
                let mut bytes = [0; 16];
                entropy.fill(&mut bytes)?;
                Ok(Self(URL_SAFE_NO_PAD.encode(bytes)))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = StoreError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                if value.len() == 22
                    && URL_SAFE_NO_PAD
                        .decode(value)
                        .is_ok_and(|bytes| bytes.len() == 16)
                {
                    Ok(Self(value.into()))
                } else {
                    Err(StoreError::InvalidInput)
                }
            }
        }
    };
}

opaque_id!(IntakeId);
opaque_id!(ReadingId);

pub struct SessionBearer([u8; 32]);

impl fmt::Debug for SessionBearer {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("SessionBearer([redacted])")
    }
}

impl SessionBearer {
    pub fn generate(entropy: &dyn ReadingEntropy) -> Result<Self, StoreError> {
        let mut bytes = [0; 32];
        entropy.fill(&mut bytes)?;
        Ok(Self(bytes))
    }

    pub fn parse(value: &str) -> Option<Self> {
        if value.len() != 43 {
            return None;
        }
        Some(Self(URL_SAFE_NO_PAD.decode(value).ok()?.try_into().ok()?))
    }

    pub fn into_response_secret(self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }

    pub fn proof(&self) -> SessionProof {
        SessionProof(Sha256::digest(self.0).into())
    }
}

#[derive(Clone)]
pub struct SessionProof([u8; 32]);

impl fmt::Debug for SessionProof {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("SessionProof([redacted])")
    }
}

impl SessionProof {
    pub fn verifier(&self, id: &IntakeId) -> [u8; 32] {
        Sha256::new()
            .chain_update(b"mmk:reading-session:v1\0")
            .chain_update(id.as_str().as_bytes())
            .chain_update(self.0)
            .finalize()
            .into()
    }

    /// The SHA-256 of the bearer, for binding other short-lived proofs to this session.
    pub fn digest(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn matches(&self, id: &IntakeId, verifier: &[u8; 32]) -> bool {
        bool::from(self.verifier(id).ct_eq(verifier))
    }
}
