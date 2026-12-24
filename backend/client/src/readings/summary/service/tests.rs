use super::*;
use crate::readings::store::{
    BaselineRecord, ExpansionRecord, ReadingCard, Selection, SessionBearer,
};
use crate::readings::summary::SUMMARY_PROOF_TTL_SECS;
use backend_engine_a::knowledge::{Category, Intent, Position};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::json;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

const NOW: u64 = 20_000 * 86_400 + 3_600;
const QUESTION: &str = "จะได้เงินล้านไหม";
const READING: &str = "AQEBAQEBAQEBAQEBAQEBAQ";

fn run<F: Future>(future: F) -> F::Output {
    match pin!(future)
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("test doubles resolve immediately"),
    }
}

fn session(byte: u8) -> SessionProof {
    SessionBearer::parse(&URL_SAFE_NO_PAD.encode([byte; 32]))
        .unwrap()
        .proof()
}

fn card(key: &str, position: Position, name: &str) -> ReadingCard {
    ReadingCard {
        card_key: key.parse().unwrap(),
        position,
        display_name: name.into(),
    }
}

fn reading() -> AuthorizedReading {
    AuthorizedReading {
        id: READING.parse().unwrap(),
        release_id: "rel-1".parse().unwrap(),
        selection: Selection {
            category: Category::Money,
            question_type: Intent::Direction,
            relationship_status: None,
        },
        started_at: NOW - 60,
        expires_at: NOW + 30 * 86_400,
        baseline: BaselineRecord {
            cards: [
                card("three-of-wands", Position::Past, "3 ไม้"),
                card("ace-of-cups", Position::Present, "1 ถ้วย"),
                card("six-of-swords", Position::Future, "6 ดาบ"),
            ],
            result: StageText::Ready(vec![
                "คุณมองหาโอกาสใหม่".into();
                3
            ]),
        },
        expansion: Some(ExpansionRecord {
            card: card("five-of-swords", Position::Expansion, "5 ดาบ"),
            result: StageText::Ready(vec!["ระวังการเอาชนะจนหมดแรง".into()]),
            advice_target: None,
        }),
    }
}

fn model_output(neurons: f64) -> Value {
    let content = json!({
        "answer_th": "เรื่องเงินที่ถามมา มีโอกาสค่อย ๆ ดีขึ้นค่ะ ถ้าคุณจัดลำดับให้ชัดว่าอะไรสำคัญก่อนหลัง ไพ่ชุดนี้ไม่ได้บอกว่าทางตัน แต่บอกว่าต้องเดินอย่างมีแผน",
        "reasoning_th": "ช่วงที่ผ่านมา (3 ไม้) คุณเฝ้ามองหลายช่องทางและอยากลองไปพร้อมกันหลายอย่าง ตอนนี้ (1 ถ้วย) ใจเริ่มเปิดรับสิ่งใหม่และมีกำลังใจกลับมา แม้ตัวเลขในบัญชียังขยับไม่มาก ข้างหน้า (6 ดาบ) เหมือนการย้ายของจากห้องที่รกไปห้องที่โล่ง ค่อย ๆ ตัดรายจ่ายที่ไม่จำเป็นออกทีละอย่าง ส่วนไพ่ขยาย 5 ดาบ เตือนเรื่องการเทียบตัวเองกับคนอื่นหรือเถียงกันเรื่องเงินในบ้าน ถ้าใช้แรงไปกับการเอาชนะ เงินกับใจจะหมดไปพร้อมกัน",
        "next_step_th": "บทสรุป: เงินโตจากความสม่ำเสมอ ไม่ใช่จากความเร็ว ลองเลือกรายจ่ายหนึ่งรายการที่ตัดได้ทันที แล้วโอนส่วนนั้นเข้าบัญชีแยกทุกครั้งที่ได้เงินนะคะ",
    });
    json!({"choices": [{"message": {"content": content.to_string()}}], "usage": {"neurons": neurons}})
}

struct Readings {
    loads: Mutex<VecDeque<Result<Option<AuthorizedReading>, StoreError>>>,
    generation: Option<u64>,
    seen: Mutex<Vec<[u8; 32]>>,
}

#[async_trait]
impl SummaryReadings for Readings {
    async fn load_reading(
        &self,
        id: &ReadingId,
        proof: &SessionProof,
    ) -> Result<Option<AuthorizedReading>, StoreError> {
        assert_eq!(id.as_str(), READING);
        self.seen.lock().unwrap().push(*proof.digest());
        if *proof.digest() != *session(1).digest() {
            return Ok(None);
        }
        self.loads
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected load")
    }

    async fn typed_policy_generation(&self) -> Result<Option<u64>, StoreError> {
        Ok(self.generation)
    }
}

#[derive(Default)]
struct Ledger {
    used: Mutex<Vec<String>>,
    settled: Mutex<Vec<u32>>,
    full: bool,
}

#[async_trait]
impl SummaryLedger for Ledger {
    async fn reserve(
        &self,
        reading: &ReadingId,
        neurons: u32,
    ) -> Result<Option<SummaryReservation>, super::super::LedgerError> {
        assert_eq!(neurons, SUMMARY_RESERVE_NEURONS);
        let mut used = self.used.lock().unwrap();
        if self.full || used.iter().any(|id| id == reading.as_str()) {
            return Ok(None);
        }
        used.push(reading.as_str().into());
        Ok(Some(SummaryReservation {
            reading_id: reading.clone(),
            utc_day: (NOW / 86_400) as u32,
        }))
    }

    async fn settle(
        &self,
        _reservation: &SummaryReservation,
        neurons: u32,
    ) -> Result<(), super::super::LedgerError> {
        self.settled.lock().unwrap().push(neurons);
        Ok(())
    }
}

struct Model {
    reply: Mutex<VecDeque<Result<Value, ModelError>>>,
    inputs: Mutex<Vec<Value>>,
}

#[async_trait]
impl SummaryModel for Model {
    async fn run(&self, input: Value) -> Result<Value, ModelError> {
        self.inputs.lock().unwrap().push(input);
        self.reply
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected model call")
    }
}

struct Fixed(u64);

impl Clock for Fixed {
    fn now_secs(&self) -> u64 {
        self.0
    }
}

struct Case {
    readings: Arc<Readings>,
    ledger: Arc<Ledger>,
    model: Arc<Model>,
    key: Arc<SummaryKey>,
    now: u64,
}

impl Case {
    fn new(
        loads: impl IntoIterator<Item = Result<Option<AuthorizedReading>, StoreError>>,
        replies: impl IntoIterator<Item = Result<Value, ModelError>>,
    ) -> Self {
        Self {
            readings: Arc::new(Readings {
                loads: Mutex::new(loads.into_iter().collect()),
                generation: Some(4),
                seen: Mutex::new(Vec::new()),
            }),
            ledger: Arc::new(Ledger::default()),
            model: Arc::new(Model {
                reply: Mutex::new(replies.into_iter().collect()),
                inputs: Mutex::new(Vec::new()),
            }),
            key: Arc::new(SummaryKey::parse_hex(&"5a".repeat(32)).unwrap()),
            now: NOW,
        }
    }

    fn proof_for(
        &self,
        question: &str,
        pair_category: Category,
        issued: u64,
        generation: u64,
    ) -> String {
        let r = reading();
        let s = session(1);
        self.key.issue(
            &ProofSubject {
                session: &s,
                release_id: &r.release_id,
                pair: backend_engine_a::knowledge::ContextKey {
                    category: pair_category,
                    intent: Intent::Direction,
                },
                question,
            },
            issued,
            generation,
        )
    }

    fn proof(&self) -> String {
        self.proof_for(QUESTION, Category::Money, NOW - 60, 4)
    }

    fn summarize(&self, session_byte: u8, question: &str, proof: String) -> SummaryOutcome {
        let service = SummaryService::new(
            self.readings.clone(),
            self.ledger.clone(),
            self.model.clone(),
            self.key.clone(),
            Some("  ".into()),
            Arc::new(Fixed(self.now)),
        );
        run(service.summarize(
            &READING.parse().unwrap(),
            &session(session_byte),
            SummaryRequest {
                question_text: question.into(),
                summary_proof: proof,
            },
        ))
    }

    fn calls(&self) -> (usize, usize) {
        (
            self.ledger.used.lock().unwrap().len(),
            self.model.inputs.lock().unwrap().len(),
        )
    }
}

#[test]
fn a_cleared_question_gets_one_checked_summary_and_settles_the_real_charge() {
    let case = Case::new(
        [Ok(Some(reading())), Ok(Some(reading()))],
        [Ok(model_output(56.2))],
    );
    let outcome = case.summarize(1, &format!(" {QUESTION} "), case.proof());
    let SummaryOutcome::Ready(summary) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(summary.evidence_positions, ["past", "expansion"]);
    assert_eq!(case.calls(), (1, 1));
    assert_eq!(*case.ledger.settled.lock().unwrap(), [57]);
    let input = case.model.inputs.lock().unwrap()[0].to_string();
    assert!(input.contains(QUESTION));
    assert!(
        !input.contains(READING),
        "the reading id never reaches the model"
    );
    assert!(!input.contains("rel-1"), "nor the release id");
}

#[test]
fn a_second_request_for_the_same_reading_never_calls_the_model() {
    let case = Case::new(
        [
            Ok(Some(reading())),
            Ok(Some(reading())),
            Ok(Some(reading())),
        ],
        [Ok(model_output(50.0))],
    );
    assert!(matches!(
        case.summarize(1, QUESTION, case.proof()),
        SummaryOutcome::Ready(_)
    ));
    assert_eq!(
        case.summarize(1, QUESTION, case.proof()),
        SummaryOutcome::Skipped(Skip::NotReserved)
    );
    assert_eq!(case.calls(), (1, 1));
}

#[test]
fn altered_questions_foreign_proofs_and_other_sessions_look_inaccessible() {
    for (session_byte, question, proof) in [
        (1, "จะได้เงินสิบล้านไหม", None),
        (1, QUESTION, Some("x".repeat(64))),
        (1, QUESTION, Some(String::new())),
        (2, QUESTION, None),
        (1, "", None),
        (1, &"ก".repeat(301), None),
    ] {
        let case = Case::new([Ok(Some(reading()))], []);
        let proof = proof.unwrap_or_else(|| case.proof());
        assert_eq!(
            case.summarize(session_byte, question, proof),
            SummaryOutcome::Inaccessible,
            "{question}"
        );
        assert_eq!(case.calls(), (0, 0));
    }
    // A proof for another screened pair cannot be attached to this reading.
    let case = Case::new([Ok(Some(reading()))], []);
    let proof = case.proof_for(QUESTION, Category::Work, NOW - 60, 4);
    assert_eq!(
        case.summarize(1, QUESTION, proof),
        SummaryOutcome::Inaccessible
    );
    assert_eq!(case.calls(), (0, 0));
}

#[test]
fn stale_proofs_policies_and_unanswered_stages_make_no_call() {
    let expired = Case::new([Ok(Some(reading()))], []);
    let proof = expired.proof_for(QUESTION, Category::Money, NOW - SUMMARY_PROOF_TTL_SECS, 4);
    assert_eq!(
        expired.summarize(1, QUESTION, proof),
        SummaryOutcome::Skipped(Skip::Ineligible)
    );

    let old_policy = Case::new([Ok(Some(reading()))], []);
    let proof = old_policy.proof_for(QUESTION, Category::Money, NOW - 60, 3);
    assert_eq!(
        old_policy.summarize(1, QUESTION, proof),
        SummaryOutcome::Skipped(Skip::Ineligible)
    );

    let mut closed = Case::new([Ok(Some(reading()))], []);
    Arc::get_mut(&mut closed.readings).unwrap().generation = None;
    assert_eq!(
        closed.summarize(1, QUESTION, closed.proof()),
        SummaryOutcome::Skipped(Skip::Ineligible)
    );

    let mut unrevealed = reading();
    unrevealed.expansion = None;
    let mut needs_owner = reading();
    needs_owner.expansion.as_mut().unwrap().result = StageText::NeedsOwner;
    let mut baseline_owner = reading();
    baseline_owner.baseline.result = StageText::NeedsOwner;
    for stage in [unrevealed, needs_owner, baseline_owner] {
        let case = Case::new([Ok(Some(stage))], []);
        assert_eq!(
            case.summarize(1, QUESTION, case.proof()),
            SummaryOutcome::Skipped(Skip::Ineligible)
        );
        assert_eq!(case.calls(), (0, 0));
    }
    for case in [expired, old_policy, closed] {
        assert_eq!(case.calls(), (0, 0));
    }
}

#[test]
fn a_full_cap_or_store_failure_skips_the_model() {
    let mut full = Case::new([Ok(Some(reading()))], []);
    Arc::get_mut(&mut full.ledger).unwrap().full = true;
    assert_eq!(
        full.summarize(1, QUESTION, full.proof()),
        SummaryOutcome::Skipped(Skip::NotReserved)
    );
    assert_eq!(full.model.inputs.lock().unwrap().len(), 0);

    let broken = Case::new([Err(StoreError::Unavailable)], []);
    assert_eq!(
        broken.summarize(1, QUESTION, broken.proof()),
        SummaryOutcome::Skipped(Skip::StoreFailure)
    );
}

#[test]
fn timeouts_and_provider_errors_keep_the_hold_and_show_nothing() {
    for (reply, skip) in [
        (ModelError::Deadline, Skip::ProviderTimeout),
        (ModelError::Unavailable, Skip::ProviderFailure),
    ] {
        let case = Case::new([Ok(Some(reading()))], [Err(reply)]);
        assert_eq!(
            case.summarize(1, QUESTION, case.proof()),
            SummaryOutcome::Skipped(skip)
        );
        assert_eq!(case.calls(), (1, 1));
        assert!(case.ledger.settled.lock().unwrap().is_empty());
    }
}

#[test]
fn a_late_answer_for_a_deleted_reading_is_dropped() {
    let case = Case::new([Ok(Some(reading())), Ok(None)], [Ok(model_output(50.0))]);
    assert_eq!(
        case.summarize(1, QUESTION, case.proof()),
        SummaryOutcome::Inaccessible
    );
}

#[test]
fn unsafe_output_is_rejected_whole_and_odd_usage_is_not_settled() {
    let mut bad = model_output(500.0);
    let content = bad["choices"][0]["message"]["content"]
        .as_str()
        .unwrap()
        .replace("มีโอกาส", "จะได้แน่นอน");
    bad["choices"][0]["message"]["content"] = Value::String(content);
    let case = Case::new([Ok(Some(reading())), Ok(Some(reading()))], [Ok(bad)]);
    assert_eq!(
        case.summarize(1, QUESTION, case.proof()),
        SummaryOutcome::Skipped(Skip::Rejected(Rejection::Guarantee))
    );
    assert!(
        case.ledger.settled.lock().unwrap().is_empty(),
        "500 exceeds the hold"
    );
}
