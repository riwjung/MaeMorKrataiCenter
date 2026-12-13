use super::screening::{trace, Fixture};
use super::support::{run, TestEntropy};
use backend_client::readings::store::*;
use backend_engine_a::knowledge::Position;

pub(super) fn expand(
    reading: &AuthorizedReading,
    proof: SessionProof,
    card: &str,
) -> ExpansionWrite {
    ExpansionWrite {
        id: reading.id.clone(),
        proof,
        expected_baseline: reading.baseline.clone(),
        expansion: ExpansionRecord {
            card: ReadingCard {
                card_key: card.parse().unwrap(),
                position: Position::Expansion,
                display_name: "ไพ่ใบที่สี่".into(),
            },
            result: StageText::NeedsOwner,
            advice_target: None,
        },
        trace: trace(),
    }
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn expansion_needs_authority_and_preserves_the_saved_baseline_and_fourth_card() {
    run(async {
        let f = Fixture::new("reading_store_expansion").await;
        let grant = f.issue(ScreenedSource::Typed).await;
        let proof = grant.bearer.proof();
        let StartCommit::Created(reading) = f
            .store
            .commit_start(f.start(&grant, ScreenedSource::Typed))
            .await
            .unwrap()
        else {
            panic!("start failed")
        };
        let wrong = SessionBearer::generate(&TestEntropy::new())
            .unwrap()
            .proof();
        assert!(f
            .store
            .load_reading(&reading.id, &wrong)
            .await
            .unwrap()
            .is_none());
        assert!(matches!(
            f.store
                .commit_expansion(expand(&reading, wrong, "d"))
                .await
                .unwrap(),
            ExpansionCommit::Inaccessible
        ));
        assert_eq!(
            f.store
                .commit_expansion(expand(&reading, proof.clone(), "a"))
                .await
                .unwrap_err(),
            StoreError::InvalidInput
        );
        assert_eq!(f.db.0.count("reading_traces"), 1);
        f.db.0
            .exec("UPDATE knowledge_active SET release_id='b',generation=2")
            .unwrap();
        let ExpansionCommit::Created(expanded) = f
            .store
            .commit_expansion(expand(&reading, proof.clone(), "d"))
            .await
            .unwrap()
        else {
            panic!("expand failed")
        };
        assert_eq!(expanded.baseline, reading.baseline);
        assert_eq!(expanded.release_id, reading.release_id);
        assert_eq!(
            expanded
                .expansion
                .as_ref()
                .unwrap()
                .result
                .unavailable_message(),
            Some("ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม")
        );
        let ExpansionCommit::Existing(retry) = f
            .store
            .commit_expansion(expand(&reading, proof.clone(), "e"))
            .await
            .unwrap()
        else {
            panic!("expand retry failed")
        };
        assert_eq!(retry, expanded);
        assert_eq!(
            f.store
                .load_reading(&reading.id, &proof)
                .await
                .unwrap()
                .unwrap(),
            *expanded
        );
        assert_eq!(f.db.0.count("reading_traces"), 2);
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn needs_owner_baseline_cannot_be_expanded() {
    run(async {
        let f = Fixture::new("reading_store_needs_owner").await;
        let grant = f.issue(ScreenedSource::Typed).await;
        let mut start = f.start(&grant, ScreenedSource::Typed);
        start.baseline.result = StageText::NeedsOwner;
        let StartCommit::Created(reading) = f.store.commit_start(start).await.unwrap() else {
            panic!("start failed")
        };
        let outcome = f
            .store
            .commit_expansion(expand(&reading, grant.bearer.proof(), "d"))
            .await
            .unwrap();
        assert!(matches!(outcome, ExpansionCommit::BaselineIneligible));
        assert_eq!(f.db.0.count("reading_traces"), 1);
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn large_utf8_expansion_and_advice_target_round_trip_and_replay() {
    run(async {
        use backend_engine_a::knowledge::Position;
        let fixture = Fixture::new("reading_store_large_expansion").await;
        let grant = fixture.issue(ScreenedSource::Typed).await;
        let proof = grant.bearer.proof();
        let StartCommit::Created(reading) = fixture
            .store
            .commit_start(fixture.start(&grant, ScreenedSource::Typed))
            .await
            .unwrap()
        else {
            panic!("start failed")
        };
        let mut input = expand(&reading, proof.clone(), "d");
        let text = "คำแนะนำจำลอง".repeat(18_000);
        assert!(text.len() > 524_288);
        input.expansion.result = StageText::Ready(vec![text]);
        input.expansion.advice_target = Some(Position::Past);
        let expected = input.expansion.clone();
        let ExpansionCommit::Created(committed) =
            fixture.store.commit_expansion(input).await.unwrap()
        else {
            panic!("large expansion did not commit")
        };
        assert_eq!(committed.expansion.as_ref(), Some(&expected));
        let ExpansionCommit::Existing(replayed) = fixture
            .store
            .commit_expansion(expand(&reading, proof, "e"))
            .await
            .unwrap()
        else {
            panic!("large expansion did not replay")
        };
        assert_eq!(committed, replayed);
        assert_eq!(replayed.baseline, reading.baseline);
        assert_eq!(fixture.db.0.count("reading_traces"), 2);
    });
}
