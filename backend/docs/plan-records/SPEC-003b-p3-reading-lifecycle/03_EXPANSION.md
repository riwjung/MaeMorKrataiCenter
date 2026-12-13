---
model: sonnet
effort: medium
reason: Apply the pinned expansion and the distinct customer and trace projections.
---

# Task 03. Expand using the pinned release

A saved stage takes precedence over release reads and entropy. On first expansion, reconstruct Engine A's ready baseline from the pinned release and saved keys and selection. The original saved baseline controls the customer response even if the reconstructed display text differs. The store owns the expansion write and returns the authorized winner.

## Harness

Apply this patch to `client/src/readings/lifecycle/tests/store.rs`.

```diff
--- a/client/src/readings/lifecycle/tests/store.rs
+++ b/client/src/readings/lifecycle/tests/store.rs
@@ -13,6 +13,11 @@
 pub(super) const READING_EXPIRY: u64 = START_TIME + 30 * 24 * 60 * 60;
 pub(super) const READING_KEY: &str = "AQEBAQEBAQEBAQEBAQEBAQ";
 
+pub(super) enum ExpansionReply {
+    Save(Box<AuthorizedReading>),
+    Return(Result<ExpansionCommit, StoreError>),
+}
+
 pub(super) enum Step {
     Confirmation(Confirmation),
     Active(Option<ActiveRelease>),
@@ -23,11 +28,15 @@
         result: RefreshResult,
     },
     Start(Result<Option<StartCommit>, StoreError>),
+    Published(PublishedRelease),
+    Reading(Option<Box<AuthorizedReading>>),
+    Expansion(ExpansionReply),
 }
 
 pub(super) struct ScriptStore {
     steps: Mutex<VecDeque<Step>>,
     pub(super) starts: Mutex<Vec<StartWrite>>,
+    pub(super) expansions: Mutex<Vec<ExpansionWrite>>,
 }
 
 impl ScriptStore {
@@ -35,6 +44,7 @@
         Self {
             steps: Mutex::new(steps.into_iter().collect()),
             starts: Mutex::new(Vec::new()),
+            expansions: Mutex::new(Vec::new()),
         }
     }
 
@@ -60,8 +70,12 @@
         Ok(active)
     }
 
-    async fn load_published(&self, _id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
-        panic!("unexpected pinned-release read")
+    async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
+        let Step::Published(release) = self.next() else {
+            panic!("unexpected pinned-release read")
+        };
+        assert_eq!(release.snapshot.id(), id);
+        Ok(release)
     }
 
     async fn load_policy(&self) -> Result<Option<PolicyRecord>, StoreError> {
@@ -130,14 +144,27 @@
         _id: &ReadingId,
         _proof: &SessionProof,
     ) -> Result<Option<AuthorizedReading>, StoreError> {
-        panic!("unexpected saved-reading read")
+        let Step::Reading(result) = self.next() else {
+            panic!("unexpected saved-reading read")
+        };
+        Ok(result.map(|reading| *reading))
     }
 
-    async fn commit_expansion(
-        &self,
-        _write: ExpansionWrite,
-    ) -> Result<ExpansionCommit, StoreError> {
-        panic!("unexpected expansion")
+    async fn commit_expansion(&self, write: ExpansionWrite) -> Result<ExpansionCommit, StoreError> {
+        let Step::Expansion(reply) = self.next() else {
+            panic!("unexpected expansion")
+        };
+        let result = match reply {
+            ExpansionReply::Save(mut reading) => {
+                assert_eq!(write.id, reading.id);
+                assert_eq!(write.expected_baseline, reading.baseline);
+                reading.expansion = Some(write.expansion.clone());
+                Ok(ExpansionCommit::Created(reading))
+            }
+            ExpansionReply::Return(result) => result,
+        };
+        self.expansions.lock().unwrap().push(write);
+        result
     }
 
     async fn delete_reading(
```

## Tests

Append this Rust block to `client/src/readings/lifecycle/tests.rs`.

```rust
use store::ExpansionReply;

fn saved_with_baseline(active: &ActiveRelease, selection: Selection) -> AuthorizedReading {
    let (baseline, _) = projection::calculate_baseline(
        &active.release.snapshot,
        &selection,
        ["card-01", "card-02", "card-76"].map(|key| key.parse().unwrap()),
    )
    .unwrap();
    AuthorizedReading {
        release_id: active.release.snapshot.id().clone(),
        selection,
        baseline,
        ..saved()
    }
}

#[test]
fn expansion_uses_pinned_release_and_preserves_stored_baseline_text() {
    let mut original = saved();
    original.baseline.result = StageText::Ready(vec![
        "ข้อความเดิมหนึ่ง".into(),
        "ข้อความเดิมสอง".into(),
        "ข้อความเดิมสาม".into(),
    ]);
    let pinned = fixture::deck("a", 3, None).release;
    let steps = [
        pending(3, ScreenedSource::Typed),
        Step::Active(Some(fixture::deck("b", 4, None))),
        Step::Policy(Some(policy(6, 1))),
        Step::Refresh {
            from: 3,
            to: 4,
            result: RefreshResult::Refreshed,
        },
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, words) = services(steps, [0]);
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Reconfirm(_)
    ));
    let ExpandOutcome::Ready(reading) = run(service.expand(&original.id, Some(&proof()))).unwrap()
    else {
        panic!("expected saved expansion")
    };
    assert_eq!(reading.baseline, original.baseline);
    let stage = reading.expansion.unwrap();
    assert_eq!(stage.card.display_name, "ไพ่ a card-75");
    assert_eq!(stage.card.position, Position::Expansion);
    assert_eq!(stage.advice_target, None);
    assert_eq!(
        stage.result,
        StageText::Ready(vec!["ข้อสรุป a 1".into(), "ความหมาย a card-75".into()])
    );
    let writes = store.expansions.lock().unwrap();
    assert_eq!(writes[0].expected_baseline, original.baseline);
    assert_eq!(
        writes[0]
            .trace
            .scores
            .iter()
            .map(|score| score.get())
            .collect::<Vec<_>>(),
        [3, 3, 3, 7]
    );
    assert_eq!(
        writes[0].trace.row_keys,
        [
            "base_rows/card-00/work",
            "base_rows/card-77/work",
            "base_rows/card-76/work",
            "base_rows/card-75/work"
        ]
    );
    let weights = writes[0].trace.weights.as_ref().unwrap();
    assert_eq!(
        (&weights.numerators[..], weights.denominator),
        (&[2, 3, 5][..], 10)
    );
    let verdict = writes[0].trace.verdict.as_ref().unwrap();
    assert_eq!(
        (
            verdict.total_numerator,
            verdict.total_denominator,
            verdict.level.get()
        ),
        (30, 10, 1)
    );
    assert_eq!(words.remaining(), 0);
    store.assert_finished();
}

#[test]
fn rollback_draw_uses_older_keys_and_b_expands_with_its_release_only_status() {
    let active_a = fixture::deck("a", 5, None);
    let pinned_b = fixture::deck("b", 4, None);
    assert!(pinned_b
        .release
        .snapshot
        .card_name(&"card-00".parse().unwrap())
        .is_none());
    let original = saved_with_baseline(
        &pinned_b,
        Selection {
            category: Category::Love,
            question_type: Intent::Direction,
            relationship_status: Some("published_new".parse().unwrap()),
        },
    );
    assert!(active_a
        .release
        .snapshot
        .status_label(original.selection.relationship_status.as_ref().unwrap())
        .is_none());
    let steps = [
        pending(5, ScreenedSource::Typed),
        Step::Active(Some(active_a)),
        Step::Policy(Some(policy(6, 1))),
        Step::Start(Ok(None)),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned_b.release),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, _) = services(steps, [0, 0, 0, 0]);
    let ConfirmOutcome::Created(new_reading) =
        execute_confirm(&service, outcome_command(5)).unwrap()
    else {
        panic!("expected a reading after rollback")
    };
    assert_eq!(new_reading.baseline.cards[0].display_name, "ไพ่ a card-00");
    let ExpandOutcome::Ready(expanded) = run(service.expand(&original.id, Some(&proof()))).unwrap()
    else {
        panic!("expected expansion on release b")
    };
    assert_eq!(expanded.release_id.as_str(), "b");
    assert_eq!(expanded.baseline, original.baseline);
    let stage = expanded.expansion.unwrap();
    let StageText::Ready(blocks) = stage.result else {
        panic!("expected a ready advice stage")
    };
    assert_eq!(stage.advice_target, Some(Position::Past));
    assert!(stage.card.display_name.starts_with("ไพ่ b "));
    assert_eq!(
        blocks,
        [
            "ความหมาย b published_new b-only-00",
            "คำแนะนำ b published_new b-only-00"
        ]
    );
    store.assert_finished();
}

#[test]
fn needs_owner_baseline_returns_three_cards_without_a_fourth_draw() {
    let release = fixture::deck("a", 3, Some(0));
    let mut expected = saved();
    let (baseline, trace) = projection::calculate_baseline(
        &release.release.snapshot,
        &expected.selection,
        expected
            .baseline
            .cards
            .each_ref()
            .map(|card| card.card_key.clone()),
    )
    .unwrap();
    expected.baseline = baseline;
    let steps = [
        pending(3, ScreenedSource::Typed),
        Step::Active(Some(release)),
        Step::Policy(Some(policy(6, 1))),
        Step::Start(Ok(None)),
        Step::Reading(Some(Box::new(expected.clone()))),
    ];
    let (service, store, words) = services(steps, [0, 0, 0, 17]);
    let ConfirmOutcome::Created(created) = execute_confirm(&service, outcome_command(3)).unwrap()
    else {
        panic!("the unavailable stage must be saved with its three cards")
    };
    assert_eq!(created.baseline, expected.baseline);
    assert_eq!(created.baseline.result, StageText::NeedsOwner);
    assert_eq!(
        store.starts.lock().unwrap()[0].trace.diagnostics[0].field,
        trace.diagnostics[0].field
    );
    let ExpandOutcome::BaselineNeedsOwner(reading) =
        run(service.expand(&expected.id, Some(&proof()))).unwrap()
    else {
        panic!("the unavailable baseline must be returned")
    };
    assert_eq!(reading.baseline, expected.baseline);
    assert!(reading.expansion.is_none());
    assert_eq!(words.remaining(), 1);
    assert!(store.expansions.lock().unwrap().is_empty());
    store.assert_finished();
}

#[test]
fn needs_owner_expansion_saves_its_card_and_replays_the_same_stage() {
    let original = saved();
    let pinned = fixture::deck("a", 3, Some(75)).release;
    let mut committed = original.clone();
    let baseline = projection::reconstruct_baseline(&pinned.snapshot, &committed).unwrap();
    committed.expansion = Some(
        projection::calculate_expansion(&pinned.snapshot, &baseline, "card-75".parse().unwrap())
            .unwrap()
            .0,
    );
    let steps = [
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
        Step::Reading(Some(Box::new(committed))),
    ];
    let (service, store, words) = services(steps, [0, 91]);
    for _ in 0..2 {
        let ExpandOutcome::Ready(reading) =
            run(service.expand(&original.id, Some(&proof()))).unwrap()
        else {
            panic!("the unavailable expansion must be saved and replayed")
        };
        assert_eq!(reading.baseline, original.baseline);
        let stage = reading.expansion.unwrap();
        assert_eq!(stage.card.card_key.as_str(), "card-75");
        assert_eq!(stage.result, StageText::NeedsOwner);
        assert_eq!(stage.advice_target, None);
    }
    let writes = store.expansions.lock().unwrap();
    assert_eq!(writes.len(), 1);
    assert!(writes[0].trace.scores.is_empty());
    assert_eq!(writes[0].trace.diagnostics[0].field, "score");
    assert_eq!(words.remaining(), 1);
    store.assert_finished();
}

#[test]
fn expansion_returns_the_committed_winner_and_respects_delete_order() {
    let original = saved();
    let pinned = fixture::deck("a", 3, None).release;
    let mut winner = original.clone();
    let baseline = projection::reconstruct_baseline(&pinned.snapshot, &winner).unwrap();
    winner.expansion = Some(
        projection::calculate_expansion(&pinned.snapshot, &baseline, "card-11".parse().unwrap())
            .unwrap()
            .0,
    );
    let steps = [
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned.clone()),
        Step::Expansion(ExpansionReply::Return(Ok(ExpansionCommit::Existing(
            Box::new(winner.clone()),
        )))),
        Step::Reading(Some(Box::new(winner.clone()))),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned),
        Step::Expansion(ExpansionReply::Return(Ok(ExpansionCommit::Inaccessible))),
        Step::Reading(None),
    ];
    let (service, store, _) = services(steps, [0, 0]);
    for _ in 0..2 {
        let ExpandOutcome::Ready(reading) =
            run(service.expand(&original.id, Some(&proof()))).unwrap()
        else {
            panic!("expected the committed winner")
        };
        assert_eq!(reading.expansion, winner.expansion);
    }
    for _ in 0..2 {
        assert!(matches!(
            run(service.expand(&original.id, Some(&proof()))).unwrap(),
            ExpandOutcome::Inaccessible
        ));
    }
    let writes = store.expansions.lock().unwrap();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].expansion.card.card_key.as_str(), "card-75");
    store.assert_finished();
}

#[test]
fn expansion_integrity_and_write_errors_leave_no_returned_candidate() {
    let original = saved();
    let steps = [
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(fixture::deck("a", 3, Some(0)).release),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(fixture::deck("a", 3, None).release),
        Step::Expansion(ExpansionReply::Return(Err(StoreError::Unavailable))),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(fixture::deck("a", 3, None).release),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, entropy) = services(steps, [0, 14]);
    for remaining in [2, 1] {
        assert_eq!(
            run(service.expand(&original.id, Some(&proof()))).unwrap_err(),
            LifecycleError
        );
        assert_eq!(entropy.remaining(), remaining);
    }
    assert!(matches!(
        run(service.expand(&original.id, Some(&proof()))).unwrap(),
        ExpandOutcome::Ready(_)
    ));
    assert_eq!(store.expansions.lock().unwrap().len(), 2);
    store.assert_finished();
}

#[test]
fn advice_target_defaults_to_future_with_exact_engine_text() {
    let pinned = fixture::deck("a", 3, None);
    let active = fixture::deck("b", 4, None);
    let original = saved_with_baseline(
        &pinned,
        Selection {
            category: Category::Love,
            question_type: Intent::Direction,
            relationship_status: Some("single".parse().unwrap()),
        },
    );
    let a_options = reading_options(&pinned, None);
    assert_eq!(a_options.relationship_statuses.len(), 1);
    assert_eq!(a_options.relationship_statuses[0].key.as_str(), "single");
    let b_options = reading_options(&active, None);
    assert!(b_options.relationship_statuses.iter().any(|status| {
        status.key.as_str() == "published_new" && status.label == "สถานะ b published_new"
    }));
    let request = ConfirmCommand {
        release_generation: 4,
        ..command(Category::Love, Some("published_new"))
    };
    let steps = [
        pending_on(&active, ScreenedSource::Typed),
        Step::Active(Some(active)),
        Step::Policy(Some(policy(6, 1))),
        Step::Start(Ok(None)),
        Step::Reading(Some(Box::new(original.clone()))),
        Step::Published(pinned.release),
        Step::Expansion(ExpansionReply::Save(Box::new(original.clone()))),
    ];
    let (service, store, _) = services(steps, [0, 0, 0, 7]);
    let ConfirmOutcome::Created(on_b) = execute_confirm(&service, request.clone()).unwrap() else {
        panic!("expected reading with the published B status")
    };
    assert_eq!(on_b.release_id.as_str(), "b");
    assert_eq!(on_b.selection, request.selection);
    assert!(matches!(
        on_b.baseline.result,
        StageText::Ready(parts) if parts[0] == "ความหมาย b published_new b-only-00"
    ));
    let ExpandOutcome::Ready(result) = run(service.expand(&original.id, Some(&proof()))).unwrap()
    else {
        panic!("expected ready advice stage")
    };
    assert_eq!(result.release_id.as_str(), "a");
    assert_eq!(result.selection, original.selection);
    assert_eq!(result.baseline, original.baseline);
    let stage = result.expansion.unwrap();
    assert_eq!(stage.advice_target, Some(Position::Future));
    assert_eq!(
        stage.result,
        StageText::Ready(vec![
            "ความหมาย a single card-07".into(),
            "คำแนะนำ a single card-07".into(),
        ])
    );
    store.assert_finished();
}
```

## Red

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Compilation reports missing `expand`, `ExpandOutcome` and the expansion projection functions.

## Implementation

Append this Rust block to `client/src/readings/lifecycle.rs`.

```rust
use super::store::{ExpansionCommit, ExpansionWrite, ReadingId};

#[derive(Debug)]
pub enum ExpandOutcome {
    Ready(AuthorizedReading),
    BaselineNeedsOwner(AuthorizedReading),
    Inaccessible,
}

impl ReadingService {
    pub async fn expand(
        &self,
        id: &ReadingId,
        proof: Option<&SessionProof>,
    ) -> Result<ExpandOutcome, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(ExpandOutcome::Inaccessible);
        };
        let Some(reading) = self.store.load_reading(id, proof).await? else {
            return Ok(ExpandOutcome::Inaccessible);
        };
        if reading.expansion.is_some() {
            return Ok(ExpandOutcome::Ready(reading));
        }
        if matches!(reading.baseline.result, super::store::StageText::NeedsOwner) {
            return Ok(ExpandOutcome::BaselineNeedsOwner(reading));
        }

        let pinned = self.store.load_published(&reading.release_id).await?;
        let snapshot = &pinned.snapshot;
        let baseline = projection::reconstruct_baseline(snapshot, &reading)?;
        let [key] = draw::draw(snapshot, &baseline.cards, self.entropy.as_ref())?;
        let (expansion, trace) = projection::calculate_expansion(snapshot, &baseline, key)?;
        let write = ExpansionWrite {
            id: id.clone(),
            proof: proof.clone(),
            expected_baseline: reading.baseline,
            expansion,
            trace,
        };
        match self.store.commit_expansion(write).await? {
            ExpansionCommit::Created(reading) | ExpansionCommit::Existing(reading) => {
                Ok(ExpandOutcome::Ready(*reading))
            }
            ExpansionCommit::BaselineIneligible => Err(LifecycleError),
            ExpansionCommit::Inaccessible => Ok(ExpandOutcome::Inaccessible),
        }
    }
}
```

Append this Rust block to `client/src/readings/lifecycle/projection.rs`.

```rust
use super::super::store::{AuthorizedReading, ExpansionRecord, TraceVerdict, TraceWeights};
use backend_engine_a::evaluation::{expand, Baseline, Conclusion, FollowUpOutcome, VerdictTrace};

pub(super) fn reconstruct_baseline(
    release: &ReleaseSnapshot,
    reading: &AuthorizedReading,
) -> Result<Box<Baseline>, LifecycleError> {
    if release.id() != &reading.release_id {
        return Err(LifecycleError);
    }
    let keys = reading
        .baseline
        .cards
        .each_ref()
        .map(|card| card.card_key.clone());
    match baseline(release, &reading.selection.context(), keys).map_err(|_| LifecycleError)? {
        BaselineOutcome::Ready(baseline) => Ok(baseline),
        BaselineOutcome::NeedsOwner(_) => Err(LifecycleError),
    }
}

fn verdict_trace(verdict: &VerdictTrace) -> Result<TraceVerdict, LifecycleError> {
    Ok(TraceVerdict {
        total_numerator: i64::try_from(verdict.total.numerator).map_err(|_| LifecycleError)?,
        total_denominator: u64::try_from(verdict.total.denominator).map_err(|_| LifecycleError)?,
        rounded_hundredths: verdict.rounded_hundredths,
        level: verdict.level,
        level_before_turn: verdict.level_before_turn,
    })
}

pub(super) fn calculate_expansion(
    release: &ReleaseSnapshot,
    baseline: &Baseline,
    key: CardKey,
) -> Result<(ExpansionRecord, TraceRecord), LifecycleError> {
    let card = card(release, key.clone(), Position::Expansion);
    let (result, advice_target, trace) =
        match expand(release, baseline, key).map_err(|_| LifecycleError)? {
            FollowUpOutcome::Ready(follow_up) => {
                let result = StageText::Ready(
                    follow_up
                        .display_parts()
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                );
                let advice_target = match &follow_up.conclusion {
                    Conclusion::Advice { target, .. } => Some(*target),
                    Conclusion::Verdict { .. } => None,
                };
                let private = follow_up.trace;
                let weights = private.verdict.as_ref().map(|verdict| TraceWeights {
                    numerators: verdict.weights.numerators.clone(),
                    denominator: verdict.weights.denominator,
                });
                (
                    result,
                    advice_target,
                    TraceRecord {
                        scores: private.scores.into(),
                        row_keys: private
                            .row_keys
                            .into_iter()
                            .map(|key| key.record())
                            .collect(),
                        role: Some(private.role),
                        weights,
                        verdict: private.verdict.as_ref().map(verdict_trace).transpose()?,
                        diagnostics: Vec::new(),
                    },
                )
            }
            FollowUpOutcome::NeedsOwner { missing, .. } => {
                (StageText::NeedsOwner, None, missing_trace(missing))
            }
        };
    Ok((
        ExpansionRecord {
            card,
            result,
            advice_target,
        },
        trace,
    ))
}
```

Run `rustfmt --edition 2021 --config skip_children=true client/src/readings/lifecycle.rs client/src/readings/lifecycle/tests.rs client/src/readings/lifecycle/tests/store.rs client/src/readings/lifecycle/projection.rs`.

## Green

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Expect 25 tests to pass. The cases exercise pinned names and text, original baseline preservation, the strict-crossing conclusion order and weights, the default and chosen advice targets, the two missing-knowledge stages, replay, returned commit winners and redacted failures. p1 verifies persistent delete and expansion ordering.

Run `cargo test --locked -p backend-client` and the standards checks in [00_OVERVIEW](00_OVERVIEW.md). Expect success.
