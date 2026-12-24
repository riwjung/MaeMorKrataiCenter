//! Short-lived proof that ties a typed question to the screening that cleared it (SPEC-006 §3.4).
//! Nothing is stored: the proof carries its expiry and policy generation, and an HMAC covers
//! them together with the session, release, screened pair and question text.

use crate::readings::store::SessionProof;
use backend_engine_a::knowledge::{ContextKey, ReleaseId};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// The proof outlives the 600 s screening so a customer can reveal the fourth card later
/// in the same visit, but not across visits.
pub const SUMMARY_PROOF_TTL_SECS: u64 = 3_600;
const LABEL: &[u8] = b"mmk:summary-proof:v1\0";
const ENCODED_LEN: usize = 64;

pub struct SummaryKey([u8; 32]);

/// What the proof binds. The question is the trimmed text the screening accepted.
pub struct ProofSubject<'a> {
    pub session: &'a SessionProof,
    pub release_id: &'a ReleaseId,
    pub pair: ContextKey,
    pub question: &'a str,
}

/// A proof whose MAC matched. Expiry and policy still need checking by the caller.
#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedProof {
    pub expires_at: u64,
    pub policy_generation: u64,
}

/// HMAC-SHA256 (RFC 2104) for keys up to one block.
fn hmac(key: &[u8], message: &[&[u8]]) -> [u8; 32] {
    debug_assert!(key.len() <= 64);
    let mut inner_pad = [0x36u8; 64];
    let mut outer_pad = [0x5cu8; 64];
    for (i, byte) in key.iter().enumerate() {
        inner_pad[i] ^= byte;
        outer_pad[i] ^= byte;
    }
    let mut inner = Sha256::new().chain_update(inner_pad);
    for part in message {
        inner.update(part);
    }
    Sha256::new()
        .chain_update(outer_pad)
        .chain_update(inner.finalize())
        .finalize()
        .into()
}

fn framed(value: &[u8]) -> Vec<u8> {
    let mut out = (value.len() as u64).to_be_bytes().to_vec();
    out.extend_from_slice(value);
    out
}

impl SummaryKey {
    pub fn parse_hex(value: &str) -> Option<Self> {
        let bytes = value.trim().as_bytes();
        if bytes.len() != 64 || !value.trim().is_ascii() {
            return None;
        }
        let mut key = [0; 32];
        for (pair, output) in bytes.chunks_exact(2).zip(&mut key) {
            *output = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        (key != [0; 32]).then_some(Self(key))
    }

    fn mac(&self, subject: &ProofSubject<'_>, expires_at: u64, policy_generation: u64) -> [u8; 32] {
        hmac(
            &self.0,
            &[
                LABEL,
                subject.session.digest(),
                &expires_at.to_be_bytes(),
                &policy_generation.to_be_bytes(),
                &framed(subject.release_id.as_str().as_bytes()),
                &framed(subject.pair.category.as_str().as_bytes()),
                &framed(subject.pair.intent.as_str().as_bytes()),
                &framed(subject.question.trim().as_bytes()),
            ],
        )
    }

    pub fn issue(&self, subject: &ProofSubject<'_>, now: u64, policy_generation: u64) -> String {
        let expires_at = now + SUMMARY_PROOF_TTL_SECS;
        let mut raw = Vec::with_capacity(48);
        raw.extend_from_slice(&expires_at.to_be_bytes());
        raw.extend_from_slice(&policy_generation.to_be_bytes());
        raw.extend_from_slice(&self.mac(subject, expires_at, policy_generation));
        URL_SAFE_NO_PAD.encode(raw)
    }

    pub fn verify(&self, proof: &str, subject: &ProofSubject<'_>) -> Option<VerifiedProof> {
        if proof.len() != ENCODED_LEN {
            return None;
        }
        let raw = URL_SAFE_NO_PAD.decode(proof).ok()?;
        let (expires, rest) = raw.split_first_chunk::<8>()?;
        let (generation, mac) = rest.split_first_chunk::<8>()?;
        let expires_at = u64::from_be_bytes(*expires);
        let policy_generation = u64::from_be_bytes(*generation);
        let expected = self.mac(subject, expires_at, policy_generation);
        bool::from(expected.ct_eq(mac)).then_some(VerifiedProof {
            expires_at,
            policy_generation,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::readings::store::SessionBearer;
    use backend_engine_a::knowledge::{Category, Intent};

    fn key() -> SummaryKey {
        SummaryKey::parse_hex(&"ab".repeat(32)).unwrap()
    }

    fn session(byte: u8) -> SessionProof {
        SessionBearer::parse(&URL_SAFE_NO_PAD.encode([byte; 32]))
            .unwrap()
            .proof()
    }

    #[test]
    fn hmac_matches_rfc_4231_test_case_2() {
        let mac = hmac(b"Jefe", &[b"what do ya want ", b"for nothing?"]);
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn round_trip_binds_every_field() {
        let release: ReleaseId = "rel-1".parse().unwrap();
        let other_release: ReleaseId = "rel-2".parse().unwrap();
        let s = session(7);
        let pair = ContextKey {
            category: Category::Money,
            intent: Intent::Direction,
        };
        let subject = ProofSubject {
            session: &s,
            release_id: &release,
            pair,
            question: " จะได้เงินล้านไหม ",
        };
        let proof = key().issue(&subject, 100, 9);
        assert_eq!(proof.len(), ENCODED_LEN);
        assert_eq!(
            key().verify(&proof, &subject),
            Some(VerifiedProof {
                expires_at: 100 + SUMMARY_PROOF_TTL_SECS,
                policy_generation: 9
            })
        );
        let trimmed = ProofSubject {
            question: "จะได้เงินล้านไหม",
            ..subject
        };
        assert!(key().verify(&proof, &trimmed).is_some());

        let other = session(8);
        let changes = [
            ProofSubject {
                question: "จะได้เงินสิบล้านไหม",
                ..trimmed
            },
            ProofSubject {
                session: &other,
                ..trimmed
            },
            ProofSubject {
                release_id: &other_release,
                ..trimmed
            },
            ProofSubject {
                pair: ContextKey {
                    category: Category::Work,
                    intent: Intent::Direction,
                },
                ..trimmed
            },
            ProofSubject {
                pair: ContextKey {
                    category: Category::Money,
                    intent: Intent::Outcome,
                },
                ..trimmed
            },
        ];
        for changed in changes {
            assert!(key().verify(&proof, &changed).is_none());
        }
        let other_key = SummaryKey::parse_hex(&"cd".repeat(32)).unwrap();
        assert!(other_key.verify(&proof, &trimmed).is_none());
    }

    #[test]
    fn tampered_or_malformed_proofs_fail() {
        let release: ReleaseId = "rel-1".parse().unwrap();
        let s = session(7);
        let pair = ContextKey {
            category: Category::Money,
            intent: Intent::Direction,
        };
        let subject = ProofSubject {
            session: &s,
            release_id: &release,
            pair,
            question: "q",
        };
        let proof = key().issue(&subject, 100, 9);
        let mut raw = URL_SAFE_NO_PAD.decode(&proof).unwrap();
        raw[7] ^= 1; // extend the expiry
        assert!(key()
            .verify(&URL_SAFE_NO_PAD.encode(&raw), &subject)
            .is_none());
        let mut raw = URL_SAFE_NO_PAD.decode(&proof).unwrap();
        raw[15] ^= 1; // claim another policy generation
        assert!(key()
            .verify(&URL_SAFE_NO_PAD.encode(&raw), &subject)
            .is_none());
        for bad in ["", "x", &proof[..63], &format!("{proof}A"), &"!".repeat(64)] {
            assert!(key().verify(bad, &subject).is_none(), "{bad}");
        }
    }

    #[test]
    fn key_parsing_rejects_weak_or_malformed_keys() {
        assert!(SummaryKey::parse_hex(&"00".repeat(32)).is_none());
        assert!(SummaryKey::parse_hex("abcd").is_none());
        assert!(SummaryKey::parse_hex(&"zz".repeat(32)).is_none());
        assert!(SummaryKey::parse_hex(&format!(" {} ", "ab".repeat(32))).is_some());
    }
}
