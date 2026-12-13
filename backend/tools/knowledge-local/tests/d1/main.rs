mod cli;
mod fixtures;
mod import;
mod preview;
mod workflow;

use knowledge_local::{ImportOutcome, Store};
use serde_json::{json, Value};
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

struct State(PathBuf);

impl State {
    fn new() -> Self {
        let serial = NEXT_PATH.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mmk-knowledge-test-{}-{nanos}-{serial}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> Store {
        Store::open(&self.0).unwrap()
    }

    fn load(&self, release: &Value) -> Store {
        let store = self.open();
        assert_eq!(
            store.import(&release.to_string().into_bytes()).unwrap(),
            ImportOutcome::Loaded
        );
        store
    }
}

impl Drop for State {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn minimal(id: &str) -> Value {
    json!({
        "schema_version": 1,
        "release_id": id,
        "cards": [{"card_key":"fixture","display_name":"Synthetic card"}],
        "base_rows": [{"card_key":"fixture","category":"work","score":5}]
    })
}
