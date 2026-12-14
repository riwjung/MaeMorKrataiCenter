use backend_knowledge_store::upload_checkpoint::{UploadHash, UploadHashError};
use sha2::{Digest, Sha256};

#[test]
fn resumed_hash_matches_one_shot_at_byte_and_block_boundaries() {
    let pattern = "จำลองแยกตัวอักษรไทยและอีโมจิ🌙".as_bytes();
    let input: Vec<u8> = pattern.iter().copied().cycle().take(2_097_152).collect();
    for size in [1, 63, 64, 65, 8191, 8192, 8193, 838_840, 2_097_152] {
        let expected = <[u8; 32]>::from(Sha256::digest(&input[..size]));
        let mut hash = UploadHash::new(size).unwrap();
        for bytes in input[..size].chunks(8191) {
            let offset = hash.offset();
            hash.advance(offset, bytes).unwrap();
            hash = UploadHash::resume(size, offset + bytes.len(), &hash.checkpoint()).unwrap();
        }
        assert_eq!(hash.finish(expected), Ok(()), "{size} bytes");
    }
}

#[test]
fn rejects_stale_or_invalid_work_without_advancing() {
    assert!(matches!(
        UploadHash::new(0),
        Err(UploadHashError::InvalidSize)
    ));
    assert!(matches!(
        UploadHash::new(2_097_153),
        Err(UploadHashError::InvalidSize)
    ));
    let mut hash = UploadHash::new(8193).unwrap();
    assert_eq!(
        hash.advance(1, b"a"),
        Err(UploadHashError::UnexpectedOffset)
    );
    assert_eq!(hash.advance(0, &[]), Err(UploadHashError::InvalidSlice));
    assert_eq!(
        hash.advance(0, &[0; 8193]),
        Err(UploadHashError::InvalidSlice)
    );
    assert_eq!(hash.offset(), 0);
    assert_eq!(
        UploadHash::resume(8193, 0, &hash.checkpoint())
            .unwrap()
            .finish([0; 32]),
        Err(UploadHashError::Incomplete)
    );
    hash.advance(0, &[0; 8192]).unwrap();
    assert_eq!(
        hash.advance(8192, b"ab"),
        Err(UploadHashError::InvalidSlice)
    );
    assert_eq!(hash.offset(), 8192);
    hash.advance(8192, b"a").unwrap();
    assert_eq!(hash.finish([0; 32]), Err(UploadHashError::DigestMismatch));
}

#[test]
fn rejects_unrecognized_checkpoints_and_mismatched_metadata() {
    let mut hash = UploadHash::new(12).unwrap();
    hash.advance(0, b"abcd").unwrap();
    let mut saved = hash.checkpoint();
    assert!(matches!(
        UploadHash::resume(12, 3, &saved),
        Err(UploadHashError::InvalidCheckpoint)
    ));
    assert!(matches!(
        UploadHash::resume(13, 4, &saved),
        Err(UploadHashError::InvalidCheckpoint)
    ));
    assert!(matches!(
        UploadHash::resume(12, 4, &saved[..20]),
        Err(UploadHashError::InvalidCheckpoint)
    ));
    saved[0] = u8::MAX;
    assert!(matches!(
        UploadHash::resume(12, 4, &saved),
        Err(UploadHashError::InvalidCheckpoint)
    ));
}
