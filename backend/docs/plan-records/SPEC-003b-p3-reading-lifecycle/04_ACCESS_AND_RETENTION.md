---
model: sonnet
effort: medium
reason: Apply the saved-reading access and retention service methods.
---

# Task 04. Retrieve, delete and clean up expired state

The service forwards authority to the same store for retrieve and delete. The service requests one bounded purge pass. p4 calls cleanup periodically, and p1 enforces access expiry independently of cleanup success.

## Harness

Apply this patch to `client/src/readings/lifecycle/tests/store.rs`.

```diff
--- a/client/src/readings/lifecycle/tests/store.rs
+++ b/client/src/readings/lifecycle/tests/store.rs
@@ -31,12 +31,15 @@
     Published(PublishedRelease),
     Reading(Option<Box<AuthorizedReading>>),
     Expansion(ExpansionReply),
+    Delete(bool),
+    Purge(Result<PurgeResult, StoreError>),
 }
 
 pub(super) struct ScriptStore {
     steps: Mutex<VecDeque<Step>>,
     pub(super) starts: Mutex<Vec<StartWrite>>,
     pub(super) expansions: Mutex<Vec<ExpansionWrite>>,
+    pub(super) saved_authority: Mutex<Vec<(ReadingId, [u8; 32])>>,
 }
 
 impl ScriptStore {
@@ -45,6 +48,7 @@
             steps: Mutex::new(steps.into_iter().collect()),
             starts: Mutex::new(Vec::new()),
             expansions: Mutex::new(Vec::new()),
+            saved_authority: Mutex::new(Vec::new()),
         }
     }
 
@@ -54,6 +58,14 @@
             .unwrap()
             .pop_front()
             .expect("unexpected store call")
+    }
+
+    fn record_authority(&self, id: &ReadingId, proof: &SessionProof) {
+        let intake_id = super::outcome_command(3).intake_id;
+        self.saved_authority
+            .lock()
+            .unwrap()
+            .push((id.clone(), proof.verifier(&intake_id)));
     }
 
     pub(super) fn assert_finished(&self) {
@@ -141,9 +153,10 @@
 
     async fn load_reading(
         &self,
-        _id: &ReadingId,
-        _proof: &SessionProof,
+        id: &ReadingId,
+        proof: &SessionProof,
     ) -> Result<Option<AuthorizedReading>, StoreError> {
+        self.record_authority(id, proof);
         let Step::Reading(result) = self.next() else {
             panic!("unexpected saved-reading read")
         };
@@ -169,13 +182,20 @@
 
     async fn delete_reading(
         &self,
-        _id: &ReadingId,
-        _proof: &SessionProof,
+        id: &ReadingId,
+        proof: &SessionProof,
     ) -> Result<bool, StoreError> {
-        panic!("unexpected delete")
+        self.record_authority(id, proof);
+        let Step::Delete(result) = self.next() else {
+            panic!("unexpected delete")
+        };
+        Ok(result)
     }
 
     async fn purge_expired(&self) -> Result<PurgeResult, StoreError> {
-        panic!("unexpected cleanup")
-    }
-}
+        let Step::Purge(result) = self.next() else {
+            panic!("unexpected cleanup")
+        };
+        result
+    }
+}
```

## Tests

Append this Rust block to `client/src/readings/lifecycle/tests.rs`.

```rust
#[test]
fn missing_bearer_never_resolves_authority_or_draws() {
    let (service, store, _) = services([], []);
    let id = saved().id;
    assert!(matches!(
        run(service.confirm(outcome_command(3), None)).unwrap(),
        ConfirmOutcome::Inaccessible
    ));
    assert!(run(service.retrieve(&id, None)).unwrap().is_none());
    assert!(matches!(
        run(service.expand(&id, None)).unwrap(),
        ExpandOutcome::Inaccessible
    ));
    assert!(!run(service.delete(&id, None)).unwrap());
    store.assert_finished();
}

#[test]
fn invalid_proof_is_inaccessible_and_valid_proof_can_delete_without_a_challenge() {
    let original = saved();
    let wrong = SessionBearer::parse("AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE")
        .unwrap()
        .proof();
    let (service, store, _) = services(
        [
            Step::Reading(None),
            Step::Reading(None),
            Step::Delete(false),
            Step::Reading(Some(Box::new(original.clone()))),
            Step::Delete(true),
            Step::Reading(None),
            Step::Reading(None),
            Step::Delete(false),
            Step::Confirmation(Confirmation::Inaccessible),
        ],
        [],
    );
    assert!(run(service.retrieve(&original.id, Some(&wrong)))
        .unwrap()
        .is_none());
    assert!(matches!(
        run(service.expand(&original.id, Some(&wrong))).unwrap(),
        ExpandOutcome::Inaccessible
    ));
    assert!(!run(service.delete(&original.id, Some(&wrong))).unwrap());
    let authorized = proof();
    let reading = run(service.retrieve(&original.id, Some(&authorized)))
        .unwrap()
        .unwrap();
    assert_eq!(reading.baseline, original.baseline);
    assert!(run(service.delete(&original.id, Some(&authorized))).unwrap());
    assert!(run(service.retrieve(&original.id, Some(&authorized)))
        .unwrap()
        .is_none());
    assert!(matches!(
        run(service.expand(&original.id, Some(&authorized))).unwrap(),
        ExpandOutcome::Inaccessible
    ));
    assert!(!run(service.delete(&original.id, Some(&authorized))).unwrap());
    assert!(matches!(
        execute_confirm(&service, outcome_command(3)).unwrap(),
        ConfirmOutcome::Inaccessible
    ));
    let intake_id = outcome_command(3).intake_id;
    let expected = [wrong.verifier(&intake_id); 3]
        .into_iter()
        .chain([authorized.verifier(&intake_id); 5])
        .map(|verifier| (original.id.clone(), verifier))
        .collect::<Vec<_>>();
    assert_eq!(*store.saved_authority.lock().unwrap(), expected);
    store.assert_finished();
}

#[test]
fn cleanup_failure_leaves_access_closed_and_another_pass_can_retry() {
    let original = saved();
    let (service, store, _) = services(
        [
            Step::Reading(None),
            Step::Purge(Err(StoreError::Unavailable)),
            Step::Reading(None),
            Step::Purge(Ok(PurgeResult {
                pending: 100,
                readings: 100,
            })),
            Step::Purge(Ok(PurgeResult {
                pending: 0,
                readings: 0,
            })),
        ],
        [],
    );
    assert!(run(service.retrieve(&original.id, Some(&proof())))
        .unwrap()
        .is_none());
    assert_eq!(run(service.cleanup()).unwrap_err(), LifecycleError);
    assert!(run(service.retrieve(&original.id, Some(&proof())))
        .unwrap()
        .is_none());
    let first_success = run(service.cleanup()).unwrap();
    assert_eq!((first_success.pending, first_success.readings), (100, 100));
    let following_pass = run(service.cleanup()).unwrap();
    assert_eq!((following_pass.pending, following_pass.readings), (0, 0));
    store.assert_finished();
}
```

## Red

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Compilation reports missing `retrieve`, `delete` and `cleanup` methods on `ReadingService`.

## Implementation

Append this Rust block to `client/src/readings/lifecycle.rs`.

```rust
use super::store::PurgeResult;

impl ReadingService {
    pub async fn retrieve(
        &self,
        id: &ReadingId,
        proof: Option<&SessionProof>,
    ) -> Result<Option<AuthorizedReading>, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(None);
        };
        Ok(self.store.load_reading(id, proof).await?)
    }

    pub async fn delete(
        &self,
        id: &ReadingId,
        proof: Option<&SessionProof>,
    ) -> Result<bool, LifecycleError> {
        let Some(proof) = proof else {
            return Ok(false);
        };
        Ok(self.store.delete_reading(id, proof).await?)
    }

    pub async fn cleanup(&self) -> Result<PurgeResult, LifecycleError> {
        Ok(self.store.purge_expired().await?)
    }
}
```

Run `rustfmt --edition 2021 --config skip_children=true client/src/readings/lifecycle.rs client/src/readings/lifecycle/tests.rs client/src/readings/lifecycle/tests/store.rs`.

## Green

Run `cargo test --locked -p backend-client --lib readings::lifecycle::tests`. Expect 28 tests to pass. The scripted adapter exercises missing and inaccessible authority, post-deletion replay suppression, and forwarding of retryable cleanup failures. Read/write timing and physical deletions are covered by the p1 D1 suite. p4 checks the uniform public response, authorized deletion status and scheduler.

Run `cargo test --locked -p backend-client` and the standards checks in [00_OVERVIEW](00_OVERVIEW.md). Expect success.
