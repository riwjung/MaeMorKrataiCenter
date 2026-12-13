mod support;

use backend_engine_a::knowledge::parse_release_json;
use backend_knowledge_store::read::{ACTIVE_SQL, CHUNKS_SQL, EVIDENCE_SQL, HEADER_SQL, LIST_SQL};
use backend_knowledge_store::{
    active_stmt, assemble_payload, chunks_stmt, decode_release, evidence_stmt, header_stmt,
    list_stmt, parse_active, parse_evidence, parse_header, parse_list, Active, ChunkReader, Param,
    ReleaseState, StoreError, MAX_RELEASE_BYTES,
};
use support::*;

#[test]
fn read_statements_bind_the_release_id_and_part() {
    let release = id("r1");
    assert_eq!(header_stmt(&release).sql, HEADER_SQL);
    assert_eq!(header_stmt(&release).params, [Param::Text("r1".into())]);
    assert_eq!(evidence_stmt(&release).sql, EVIDENCE_SQL);
    assert_eq!(
        chunks_stmt(&release, 64).params,
        [Param::Text("r1".into()), Param::Int(64)]
    );
    assert_eq!(chunks_stmt(&release, 0).sql, CHUNKS_SQL);
    assert_eq!(list_stmt().sql, LIST_SQL);
    assert_eq!(active_stmt().sql, ACTIVE_SQL);
    assert_bound(&[
        header_stmt(&release),
        chunks_stmt(&release, 3),
        evidence_stmt(&release),
        list_stmt(),
        active_stmt(),
    ]);
}

#[test]
fn header_rows_decode_and_reject_bad_values() {
    let digest = "AB".repeat(32);
    let good = format!(
        r#"{{"state":"in_review","revision":3,"evidence_generation":2,"payload_bytes":10,"digest":"{digest}"}}"#
    );
    let header = parse_header(std::slice::from_ref(&good)).unwrap();
    assert_eq!(header.state, ReleaseState::InReview);
    assert_eq!(header.revision, 3);
    assert_eq!(header.evidence_generation, 2);
    assert_eq!(header.payload_bytes, 10);
    assert_eq!(header.digest, [0xAB; 32]);

    assert_eq!(parse_header(&[]), Err(StoreError::MissingRelease));
    assert_eq!(
        parse_header(&[good.clone(), good]),
        Err(StoreError::Corrupt)
    );
    for bad in [
        r#"{"state":"gone","revision":3,"evidence_generation":2,"payload_bytes":10,"digest":"00"}"#.to_owned(),
        format!(r#"{{"state":"draft","revision":0,"evidence_generation":2,"payload_bytes":10,"digest":"{digest}"}}"#),
        format!(r#"{{"state":"draft","revision":1,"evidence_generation":2,"payload_bytes":0,"digest":"{digest}"}}"#),
        format!(r#"{{"state":"draft","revision":1,"evidence_generation":2,"payload_bytes":{},"digest":"{digest}"}}"#, MAX_RELEASE_BYTES + 1),
        r#"{"state":"draft","revision":1,"evidence_generation":2,"payload_bytes":10,"digest":"ABCD"}"#.to_owned(),
        format!(r#"{{"state":"draft","revision":1.5,"evidence_generation":2,"payload_bytes":10,"digest":"{digest}"}}"#),
        "not json".to_owned(),
    ] {
        assert_eq!(parse_header(std::slice::from_ref(&bad)), Err(StoreError::Corrupt), "{bad}");
    }
}

#[test]
fn a_one_and_a_half_megabyte_release_reads_back_across_pages() {
    let bytes = padded_release("big", 1_500_000);
    let release = id("big");
    let header = header(&bytes, ReleaseState::Draft, 1, 0);
    let mut reader = ChunkReader::new(&release, &header);
    let mut pages = 0;
    while let Some(stmt) = reader.next_stmt() {
        let Param::Int(from) = stmt.params[1] else {
            panic!("part parameter")
        };
        reader
            .push_page(&chunk_rows(&bytes, usize::try_from(from).unwrap()))
            .unwrap();
        pages += 1;
    }
    assert_eq!(pages, 1);
    assert_eq!(reader.parts().len(), 46);
    assert_eq!(assemble_payload(&header, reader.parts()).unwrap(), bytes);
    let snapshot = decode_release(&release, &header, reader.parts()).unwrap();
    assert_eq!(snapshot.id(), &release);
}

#[test]
fn a_release_larger_than_one_page_needs_a_second_page() {
    let bytes = padded_release("huge", 64 * 32 * 1024 + 1);
    let release = id("huge");
    let header = header(&bytes, ReleaseState::Draft, 1, 0);
    let mut reader = ChunkReader::new(&release, &header);
    let first = reader.next_stmt().unwrap();
    assert_eq!(first.params[1], Param::Int(0));
    reader.push_page(&chunk_rows(&bytes, 0)).unwrap();
    let second = reader.next_stmt().unwrap();
    assert_eq!(second.params[1], Param::Int(64));
    reader.push_page(&chunk_rows(&bytes, 64)).unwrap();
    assert!(reader.next_stmt().is_none());
    assert_eq!(
        decode_release(&release, &header, reader.parts())
            .unwrap()
            .id(),
        &release
    );
}

#[test]
fn chunk_pages_out_of_order_or_empty_are_corrupt() {
    let bytes = padded_release("big", 100_000);
    let release = id("big");
    let header = header(&bytes, ReleaseState::Draft, 1, 0);

    let mut skipped = ChunkReader::new(&release, &header);
    assert_eq!(
        skipped.push_page(&chunk_rows(&bytes, 1)),
        Err(StoreError::Corrupt)
    );

    let mut empty = ChunkReader::new(&release, &header);
    assert_eq!(empty.push_page(&[]), Err(StoreError::Corrupt));

    let mut extra = ChunkReader::new(&release, &header);
    let mut rows = chunk_rows(&bytes, 0);
    rows.push(r#"{"part":4,"payload":"00"}"#.into());
    assert_eq!(extra.push_page(&rows), Err(StoreError::Corrupt));

    let mut bad_hex = ChunkReader::new(&release, &header);
    assert_eq!(
        bad_hex.push_page(&[r#"{"part":0,"payload":"XYZ"}"#.into()]),
        Err(StoreError::Corrupt)
    );
}

#[test]
fn tampered_payload_size_digest_or_id_is_corrupt() {
    let bytes = release("r1", "C01", 7);
    let release_id = id("r1");
    let good = header(&bytes, ReleaseState::Published, 2, 1);
    assert!(decode_release(&release_id, &good, &parts(&bytes)).is_ok());

    let mut flipped = bytes.clone();
    flipped[20] ^= 1;
    let corrupt = |result: Result<_, StoreError>| matches!(result, Err(StoreError::Corrupt));
    assert!(corrupt(decode_release(
        &release_id,
        &good,
        &parts(&flipped)
    )));
    assert!(corrupt(decode_release(&release_id, &good, &[])));
    let mut short = good.clone();
    short.payload_bytes -= 1;
    assert!(corrupt(decode_release(&release_id, &short, &parts(&bytes))));
    assert!(corrupt(decode_release(&id("other"), &good, &parts(&bytes))));
}

#[test]
fn evidence_rows_decode_in_order() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let expected = evidence_for(&snapshot, "cards/c01", "display_name", "staff-1");
    let row = format!(
        r#"{{"record":"cards/c01","field":"display_name","digest":"{}","actor_id":"staff-1","confirmed_at_unix_ms":1700000000000,"review_ref":"ref-staff-1"}}"#,
        upper_hex(&expected.value_digest)
    );
    assert_eq!(parse_evidence(&[row]).unwrap(), [expected]);
    assert_eq!(parse_evidence(&[]).unwrap(), []);
    assert_eq!(
        parse_evidence(&[r#"{"record":"a","field":"b","digest":"00","actor_id":"x","confirmed_at_unix_ms":1,"review_ref":"y"}"#.into()]),
        Err(StoreError::Corrupt)
    );
}

#[test]
fn list_and_active_rows_decode() {
    let digest = "01".repeat(32);
    let rows = vec![
        format!(
            r#"{{"release_id":"a","state":"published","revision":4,"payload_bytes":99,"digest":"{digest}"}}"#
        ),
        format!(
            r#"{{"release_id":"b","state":"draft","revision":1,"payload_bytes":12,"digest":"{digest}"}}"#
        ),
    ];
    let list = parse_list(&rows).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].release_id, id("a"));
    assert_eq!(list[0].state, ReleaseState::Published);
    assert_eq!(list[1].revision, 1);
    assert_eq!(list[1].payload_bytes, 12);
    assert_eq!(
        parse_list(&[format!(
            r#"{{"release_id":"Bad ID","state":"draft","revision":1,"payload_bytes":12,"digest":"{digest}"}}"#
        )]),
        Err(StoreError::Corrupt)
    );

    assert_eq!(parse_active(&[]).unwrap(), Active::NONE);
    assert_eq!(
        parse_active(&[r#"{"release_id":"a","generation":3,"state":"published"}"#.into()]).unwrap(),
        Active {
            release_id: Some(id("a")),
            generation: 3
        }
    );
    for bad in [
        r#"{"release_id":"a","generation":3,"state":"draft"}"#,
        r#"{"release_id":"a","generation":3,"state":null}"#,
        r#"{"release_id":"a","generation":0,"state":"published"}"#,
    ] {
        assert_eq!(
            parse_active(&[bad.into()]),
            Err(StoreError::Corrupt),
            "{bad}"
        );
    }
}
