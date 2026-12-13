//! Opaque cursor of the owner reading list (SPEC-003c p5, D55).
//!
//! Token = URL-safe base64 (no padding) of a 32-byte payload and its 32-byte HMAC-SHA256 tag:
//! version `1`, filter flag (`0` all, `1` needs_owner), `started_at` as 8 big-endian bytes and
//! the 22-byte reading ID. The payload holds only values the list already shows. The tag key
//! is HMAC-SHA256 of a fixed label under the `KEY_ENCRYPTION_KEY` secret, so no new binding is
//! needed and the derived key is used for nothing else. A cursor issued for one filter is
//! rejected for the other. Every failure is the same `400 VALIDATION_FAILED`.

use crate::error::AppError;
use crate::knowledge::reading_model::{valid_reading_id, Cursor, ReadingFilter};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

const VERSION: u8 = 1;
const KEY_LABEL: &[u8] = b"mmk-admin/reading-list-cursor/v1";
const PAYLOAD_BYTES: usize = 32;
const TOKEN_BYTES: usize = 64;
/// Length of an encoded token: 64 bytes in unpadded base64.
pub const CURSOR_CHARS: usize = 86;
const MAX_STARTED_AT: u64 = 9_007_199_254_740_991;

fn invalid() -> AppError {
    AppError::validation_failed("Query parameter cursor is invalid.")
}

fn mac(secret: &str) -> Result<HmacSha256, AppError> {
    let mut derive = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| AppError::internal("cursor key derivation failed"))?;
    derive.update(KEY_LABEL);
    let key = derive.finalize().into_bytes();
    HmacSha256::new_from_slice(&key).map_err(|_| AppError::internal("cursor key setup failed"))
}

fn flag(filter: ReadingFilter) -> u8 {
    u8::from(filter.needs_owner_only)
}

/// The token for the page after `cursor` in the list filtered by `filter`. A reading ID that
/// is not 22 bytes is a 500: the store only returns IDs it validated.
pub fn encode_cursor(
    secret: &str,
    filter: ReadingFilter,
    cursor: &Cursor,
) -> Result<String, AppError> {
    if !valid_reading_id(&cursor.reading_id) {
        return Err(AppError::internal("cursor reading id is malformed"));
    }
    let mut payload = [0u8; PAYLOAD_BYTES];
    payload[0] = VERSION;
    payload[1] = flag(filter);
    payload[2..10].copy_from_slice(&cursor.started_at.to_be_bytes());
    payload[10..].copy_from_slice(cursor.reading_id.as_bytes());
    let mut mac = mac(secret)?;
    mac.update(&payload);
    let mut token = payload.to_vec();
    token.extend_from_slice(&mac.finalize().into_bytes());
    Ok(URL_SAFE_NO_PAD.encode(token))
}

/// Verifies the tag in constant time before reading any payload field.
pub fn decode_cursor(secret: &str, filter: ReadingFilter, token: &str) -> Result<Cursor, AppError> {
    if token.len() != CURSOR_CHARS {
        return Err(invalid());
    }
    let bytes = URL_SAFE_NO_PAD.decode(token).map_err(|_| invalid())?;
    if bytes.len() != TOKEN_BYTES {
        return Err(invalid());
    }
    let (payload, tag) = bytes.split_at(PAYLOAD_BYTES);
    let mut mac = mac(secret)?;
    mac.update(payload);
    mac.verify_slice(tag).map_err(|_| invalid())?;
    if payload[0] != VERSION || payload[1] != flag(filter) {
        return Err(invalid());
    }
    let mut started = [0u8; 8];
    started.copy_from_slice(&payload[2..10]);
    let started_at = u64::from_be_bytes(started);
    if !(1..=MAX_STARTED_AT).contains(&started_at) {
        return Err(invalid());
    }
    let reading_id = std::str::from_utf8(&payload[10..])
        .ok()
        .filter(|id| valid_reading_id(id))
        .ok_or_else(invalid)?
        .to_string();
    Ok(Cursor {
        started_at,
        reading_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "ERERERERERERERERERERERERERERERERERERERERERE=";
    const ALL: ReadingFilter = ReadingFilter {
        needs_owner_only: false,
    };
    const NEEDS_OWNER: ReadingFilter = ReadingFilter {
        needs_owner_only: true,
    };

    fn cursor() -> Cursor {
        Cursor {
            started_at: 1_700_000_123,
            reading_id: "AAAAAAAAAAAAAAAAAAAAAA".to_string(),
        }
    }

    fn code(result: Result<Cursor, AppError>) -> &'static str {
        result.expect_err("cursor must be rejected").code
    }

    #[test]
    fn round_trip_for_both_filters() {
        for filter in [ALL, NEEDS_OWNER] {
            let token = encode_cursor(SECRET, filter, &cursor()).unwrap();
            assert_eq!(token.len(), CURSOR_CHARS);
            assert!(token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
            assert_eq!(decode_cursor(SECRET, filter, &token).unwrap(), cursor());
        }
    }

    #[test]
    fn payload_holds_only_list_fields() {
        let token = encode_cursor(SECRET, NEEDS_OWNER, &cursor()).unwrap();
        let bytes = URL_SAFE_NO_PAD.decode(token).unwrap();
        assert_eq!(bytes[0], 1);
        assert_eq!(bytes[1], 1);
        assert_eq!(&bytes[2..10], &1_700_000_123u64.to_be_bytes());
        assert_eq!(&bytes[10..32], b"AAAAAAAAAAAAAAAAAAAAAA");
    }

    #[test]
    fn scenario_33_tampered_cursor_is_rejected() {
        let token = encode_cursor(SECRET, ALL, &cursor()).unwrap();
        for index in [0, 3, 12, 40, 85] {
            let mut chars: Vec<char> = token.chars().collect();
            chars[index] = if chars[index] == 'A' { 'B' } else { 'A' };
            let tampered: String = chars.into_iter().collect();
            assert_eq!(
                code(decode_cursor(SECRET, ALL, &tampered)),
                "VALIDATION_FAILED",
                "index {index}"
            );
        }
    }

    #[test]
    fn cursor_is_bound_to_filter_and_key() {
        let token = encode_cursor(SECRET, ALL, &cursor()).unwrap();
        assert_eq!(
            code(decode_cursor(SECRET, NEEDS_OWNER, &token)),
            "VALIDATION_FAILED"
        );
        assert_eq!(
            code(decode_cursor("another-secret", ALL, &token)),
            "VALIDATION_FAILED"
        );
    }

    #[test]
    fn malformed_tokens_are_rejected() {
        let token = encode_cursor(SECRET, ALL, &cursor()).unwrap();
        let padded = format!("{token}==");
        let plus = token.replacen(|c: char| c.is_ascii_alphanumeric(), "+", 1);
        for bad in ["", "abc", &token[..85], padded.as_str(), plus.as_str()] {
            assert_eq!(code(decode_cursor(SECRET, ALL, bad)), "VALIDATION_FAILED");
        }
    }

    #[test]
    fn a_correctly_signed_out_of_range_payload_is_rejected() {
        let zero = Cursor {
            started_at: 0,
            ..cursor()
        };
        let token = encode_cursor(SECRET, ALL, &zero).unwrap();
        assert_eq!(
            code(decode_cursor(SECRET, ALL, &token)),
            "VALIDATION_FAILED"
        );
    }

    #[test]
    fn encoding_a_malformed_reading_id_is_an_internal_error() {
        let bad = Cursor {
            reading_id: "short".to_string(),
            ..cursor()
        };
        assert_eq!(
            encode_cursor(SECRET, ALL, &bad).unwrap_err().code,
            "INTERNAL_ERROR"
        );
    }
}
