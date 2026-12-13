use crate::bridge::{self, local_actor};
use crate::review::check;
use crate::{Active, ReleaseState, Store, StoreError, StoredRelease};
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::publish::{plan_publish, plan_rollback, switched_active};
use backend_knowledge_store::release::Header;
use backend_knowledge_store::stmt::Stmt;

/// A publish batch planned after the readiness check. `commit` re-reads the pointer and the
/// release (`StaleActive`, `StaleRevision`, `WrongState`, `StaleEvidence`) and then runs it; the
/// batch's own guard still rejects a change that lands in between (state, revision, digest, pointer).
pub struct Publication<'db> {
    store: &'db Store,
    id: ReleaseId,
    active: Active,
    header: Header,
    batch: Vec<Stmt>,
}

impl Store {
    pub fn active(&self) -> Result<Active, StoreError> {
        bridge::read_active(&self.db)
    }

    pub fn load_published(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        let stored = self.load(id)?;
        if stored.state != ReleaseState::Published {
            return Err(StoreError::WrongState(stored.state));
        }
        Ok(stored)
    }

    pub fn load_active(&self) -> Result<(Active, Option<StoredRelease>), StoreError> {
        let active = self.active()?;
        let release = active
            .release_id
            .as_ref()
            .map(|id| self.load_published(id))
            .transpose()?;
        Ok((active, release))
    }

    pub fn prepare_publication(
        &self,
        id: &ReleaseId,
        revision: u64,
        expected: &Active,
    ) -> Result<Publication<'_>, StoreError> {
        let current = self.check_active(expected)?;
        let staged = self.review_data(id)?;
        check(&staged.header, revision, ReleaseState::InReview)?;
        let actor = local_actor()?;
        let batch = plan_publish(
            id,
            (&staged.header, &staged.snapshot, &staged.evidence),
            revision,
            &current,
            expected,
            Some(&actor),
        )?;
        Ok(Publication {
            store: self,
            id: id.clone(),
            active: expected.clone(),
            header: staged.header,
            batch,
        })
    }

    pub fn rollback(&self, target: &ReleaseId, expected: &Active) -> Result<Active, StoreError> {
        let current = self.check_active(expected)?;
        let (header, _) = bridge::read_release(&self.db, target)?;
        check(&header, header.revision, ReleaseState::Published)?;
        let actor = local_actor()?;
        let batch = plan_rollback(target, &header, &current, expected, Some(&actor))?;
        self.switch(target, &header, expected, &batch)
    }

    /// Returns the current pointer when it equals `expected`, else `StaleActive` with the current one.
    fn check_active(&self, expected: &Active) -> Result<Active, StoreError> {
        let current = self.active()?;
        if &current != expected {
            return Err(StoreError::StaleActive(current));
        }
        Ok(current)
    }

    /// Names what moved since `header` and `expected` were read, in the CLI's fixed order. The
    /// shared guards compare state, revision, digest and pointer but not the evidence generation,
    /// so `StaleEvidence` exists only here (a confirmation between prepare and commit).
    fn ensure_current(
        &self,
        id: &ReleaseId,
        header: &Header,
        expected: &Active,
    ) -> Result<(), StoreError> {
        self.check_active(expected)?;
        let current = self.header(id)?;
        check(&current, header.revision, header.state)?;
        if current.evidence_generation != header.evidence_generation {
            return Err(StoreError::StaleEvidence);
        }
        Ok(())
    }

    fn switch(
        &self,
        id: &ReleaseId,
        header: &Header,
        expected: &Active,
        batch: &[Stmt],
    ) -> Result<Active, StoreError> {
        if self.db.run_batch(batch).is_err() {
            self.ensure_current(id, header, expected)?;
            return Err(StoreError::Database);
        }
        Ok(switched_active(id, expected))
    }
}

impl Publication<'_> {
    pub fn commit(self) -> Result<Active, StoreError> {
        self.store
            .ensure_current(&self.id, &self.header, &self.active)?;
        self.store
            .switch(&self.id, &self.header, &self.active, &self.batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, DirBuilder};
    use std::os::unix::fs::DirBuilderExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn activation_failure_rolls_back_pointer_and_writes_no_audit() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "knowledge-activation-{}-{stamp}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(path);
        let store = Store::open(&scratch.0).unwrap();
        store
            .import(br#"{"schema_version":1,"release_id":"a"}"#)
            .unwrap();
        store
            .import(br#"{"schema_version":1,"release_id":"b"}"#)
            .unwrap();
        // Fixture publication metadata isolates the failed pointer switch from readiness.
        store.db.run("UPDATE knowledge_releases SET state = 'published'; INSERT INTO knowledge_active VALUES (1, 'a', 1); DELETE FROM audit_events; CREATE TRIGGER fail_switch_update BEFORE UPDATE ON knowledge_active BEGIN SELECT RAISE(ABORT, 'synthetic'); END; CREATE TRIGGER fail_switch_insert BEFORE INSERT ON knowledge_active BEGIN SELECT RAISE(ABORT, 'synthetic'); END;").unwrap();
        let active = store.active().unwrap();
        let target: ReleaseId = "b".parse().unwrap();
        assert!(matches!(
            store.rollback(&target, &active),
            Err(StoreError::Database)
        ));
        assert_eq!(store.active().unwrap(), active);
        assert_eq!(store.load(&target).unwrap().state, ReleaseState::Published);
        let rows = store
            .db
            .run("SELECT id FROM audit_events; SELECT singleton FROM knowledge_write_guard;")
            .unwrap();
        assert!(rows.iter().all(Vec::is_empty));
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn release_metadata_survives_live_rename_delete_and_rollback() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("knowledge-snapshot-{}-{stamp}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(path);
        let store = Store::open(&scratch.0).unwrap();
        store
            .db
            .run(include_str!("../../../migrations/0002_master_data.sql"))
            .unwrap();
        store.db.run("INSERT INTO cards VALUES ('fixture','Old card','K',NULL,1); INSERT INTO love_statuses VALUES ('fixture','Daily','Old status',1,1);").unwrap();
        store.import(br#"{"schema_version":1,"release_id":"a","cards":[{"card_key":"fixture","display_name":"Old card"}],"statuses":[{"status_key":"fixture","label":"Old status"}]}"#).unwrap();
        store.db.run("UPDATE cards SET name='New card' WHERE id='fixture'; UPDATE love_statuses SET reading_label='New status' WHERE key='fixture';").unwrap();
        store.import(br#"{"schema_version":1,"release_id":"b","cards":[{"card_key":"fixture","display_name":"New card"}],"statuses":[{"status_key":"fixture","label":"New status"}]}"#).unwrap();
        // Fixture publication metadata lets this test isolate the physical FK and rollback behavior.
        // The workflow integration tests exercise the real readiness check.
        store.db.run("UPDATE knowledge_releases SET state = 'published'; INSERT INTO knowledge_active VALUES (1,'b',1); DELETE FROM cards WHERE id='fixture'; DELETE FROM love_statuses WHERE key='fixture';").unwrap();
        let active = store.active().unwrap();
        let a: ReleaseId = "a".parse().unwrap();
        let b: ReleaseId = "b".parse().unwrap();
        let card = "fixture".parse().unwrap();
        let status = "fixture".parse().unwrap();
        let newer = store.load_published(&b).unwrap().snapshot;
        assert_eq!(newer.card_name(&card), Some("New card"));
        assert_eq!(newer.status_label(&status), Some("New status"));
        store.rollback(&a, &active).unwrap();
        let older = store.load_active().unwrap().1.unwrap().snapshot;
        assert_eq!(older.id(), &a);
        assert_eq!(older.card_name(&card), Some("Old card"));
        assert_eq!(older.status_label(&status), Some("Old status"));

        let previous = store.active().unwrap();
        assert_eq!(previous.release_id.as_ref(), Some(&a));
        store
            .db
            .run("UPDATE knowledge_chunks SET payload = zeroblob(length(payload)) WHERE release_id = 'b' AND part = 0;")
            .unwrap();
        assert!(matches!(store.load_published(&b), Err(StoreError::Corrupt)));
        assert!(matches!(
            store.rollback(&b, &previous),
            Err(StoreError::Corrupt)
        ));
        let (after, readable) = store.load_active().unwrap();
        assert_eq!(after, previous);
        let readable = readable.unwrap().snapshot;
        assert_eq!(readable.id(), &a);
        assert_eq!(readable.card_name(&card), Some("Old card"));
    }
}
