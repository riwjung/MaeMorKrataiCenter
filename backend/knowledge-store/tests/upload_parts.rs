use backend_knowledge_store::upload_parts::{
    AcceptPart, PartError, UploadLayout, UploadPart, UploadProgress,
};

#[test]
fn layout_has_exact_lengths_for_full_and_short_final_parts() {
    let layout = UploadLayout::new(838_840, 8192).unwrap();
    assert_eq!(layout.part_count(), 103);
    assert_eq!(
        layout.part(0),
        Some(UploadPart {
            offset: 0,
            length: 8192
        })
    );
    assert_eq!(
        layout.part(102),
        Some(UploadPart {
            offset: 835584,
            length: 3256
        })
    );
    assert_eq!(layout.part(103), None);
    let limit = UploadLayout::new(2_097_152, 8192).unwrap();
    assert_eq!(limit.part_count(), 256);
    assert_eq!(limit.part(255).unwrap().length, 8192);
}

#[test]
fn accepted_parts_are_immutable_and_retries_do_not_advance_progress() {
    let layout = UploadLayout::new(9, 4).unwrap();
    let progress = UploadProgress::new(layout, 1).unwrap();
    assert_eq!(progress.accepted_bytes(), 4);
    assert_eq!(
        progress.accept(0, b"abcd", Some(b"abcd")),
        Ok(AcceptPart::Replay)
    );
    assert_eq!(
        progress.accept(0, b"ABCD", Some(b"abcd")),
        Err(PartError::DifferentReplay)
    );
    assert_eq!(
        progress.accept(0, b"abcd", None),
        Err(PartError::InconsistentStorage)
    );
    assert_eq!(
        progress.accept(2, b"a", None),
        Err(PartError::UnexpectedIndex { expected: 1 })
    );
    assert_eq!(
        progress.accept(1, b"abcd", None),
        Ok(AcceptPart::Append { next_index: 2 })
    );
    assert_eq!(
        progress.accept(1, b"abc", None),
        Err(PartError::WrongLength { expected: 4 })
    );
    assert_eq!(
        progress.accept(1, b"abcd", Some(b"abcd")),
        Err(PartError::InconsistentStorage)
    );
}

#[test]
fn completion_means_exact_declared_size() {
    let layout = UploadLayout::new(9, 4).unwrap();
    assert!(!UploadProgress::new(layout, 2).unwrap().complete());
    let complete = UploadProgress::new(layout, 3).unwrap();
    assert!(complete.complete());
    assert_eq!(complete.accepted_bytes(), 9);
    assert_eq!(complete.accept(2, b"z", Some(b"z")), Ok(AcceptPart::Replay));
    assert_eq!(
        complete.accept(3, b"z", None),
        Err(PartError::UnexpectedIndex { expected: 3 })
    );
    assert_eq!(
        UploadProgress::new(layout, 4),
        Err(PartError::InconsistentStorage)
    );
    assert_eq!(UploadLayout::new(0, 4), Err(PartError::InvalidLayout));
    assert_eq!(
        UploadLayout::new(2_097_153, 4),
        Err(PartError::InvalidLayout)
    );
    assert_eq!(UploadLayout::new(4, 0), Err(PartError::InvalidLayout));
    assert_eq!(UploadLayout::new(4, 8193), Err(PartError::InvalidLayout));
}
