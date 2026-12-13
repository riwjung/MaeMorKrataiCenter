use backend_knowledge_store::stmt::Stmt;
use serde_json::{Map, Value};
use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const CONFIG: &str = r#"{"name":"knowledge-local","compatibility_date":"2026-01-01","d1_databases":[{"binding":"DB","database_name":"knowledge-local","database_id":"00000000-0000-0000-0000-000000000001"}]}"#;
const VERSION: &str = "4.172.1";
// 0001 provides `audit_events`, which every shared write batch appends to. All of its
// statements are `IF NOT EXISTS`, so repeated migration is a no-op.
const AUTH_MIGRATION: &str = include_str!("../../../migrations/0001_init_auth.sql");
const KNOWLEDGE_MIGRATION: &str = include_str!("../../../migrations/0003_reading_knowledge.sql");
static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

pub(crate) type Row = Map<String, Value>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DbError {
    UnsafePath,
    MissingTool,
    Failed,
}

pub(crate) struct Db {
    state: PathBuf,
}

pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new() -> Result<Self, DbError> {
        let base = env::temp_dir()
            .canonicalize()
            .map_err(|_| DbError::UnsafePath)?;
        check_outside_checkout(&base)?;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| DbError::Failed)?
            .as_nanos();
        let serial = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!(
            "mmk-knowledge-{}-{time}-{serial}",
            std::process::id()
        ));
        DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|_| DbError::Failed)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn backend_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check_outside_checkout(path: &Path) -> Result<(), DbError> {
    let checkout = backend_dir()
        .join("..")
        .canonicalize()
        .map_err(|_| DbError::UnsafePath)?;
    if path.starts_with(checkout) || path.parent().is_none() {
        return Err(DbError::UnsafePath);
    }
    Ok(())
}

impl Db {
    pub(crate) fn open(state: &Path) -> Result<Self, DbError> {
        let state = state.canonicalize().map_err(|_| DbError::UnsafePath)?;
        check_outside_checkout(&state)?;
        let metadata = state.metadata().map_err(|_| DbError::UnsafePath)?;
        if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
            return Err(DbError::UnsafePath);
        }
        // Miniflare stores D1 under these child directories. Reject a substituted path.
        for relative in [
            "v3",
            "v3/d1",
            "v3/d1/miniflare-D1DatabaseObject",
            "v3/cache",
            "v3/cache/miniflare-CacheObject",
        ] {
            let child = state.join(relative);
            match child.symlink_metadata() {
                Ok(info) if !info.is_dir() || info.file_type().is_symlink() => {
                    return Err(DbError::UnsafePath);
                }
                Ok(_) => {
                    let contents = fs::read_dir(&child).map_err(|_| DbError::UnsafePath)?;
                    for entry in contents {
                        let entry = entry.map_err(|_| DbError::UnsafePath)?;
                        if entry
                            .file_type()
                            .map_err(|_| DbError::UnsafePath)?
                            .is_symlink()
                        {
                            return Err(DbError::UnsafePath);
                        }
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(DbError::UnsafePath),
            }
        }
        Ok(Self { state })
    }

    pub(crate) fn migrate(&self) -> Result<(), DbError> {
        self.run(&format!("{AUTH_MIGRATION}\n{KNOWLEDGE_MIGRATION}"))
            .map(|_| ())
    }

    fn lock_state(&self) -> Result<File, DbError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.state.join(".knowledge-lock"))
            .map_err(|_| DbError::UnsafePath)?;
        let info = file.metadata().map_err(|_| DbError::UnsafePath)?;
        if !info.is_file() || info.permissions().mode() & 0o077 != 0 {
            return Err(DbError::UnsafePath);
        }
        loop {
            // SAFETY: The live File owns this descriptor for the duration of flock.
            let code = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if code == 0 {
                return Ok(file);
            }
            if std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
                return Err(DbError::Failed);
            }
        }
    }

    pub(crate) fn run(&self, sql: &str) -> Result<Vec<Vec<Row>>, DbError> {
        // Two Wrangler processes can contend on the Miniflare state even before SQL runs.
        let _lock = self.lock_state()?;
        let scratch = Scratch::new()?;
        let config = scratch.0.join("wrangler.json");
        let file = scratch.0.join("batch.sql");
        fs::write(&config, CONFIG).map_err(|_| DbError::Failed)?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)
            .and_then(|mut file| file.write_all(sql.as_bytes()))
            .map_err(|_| DbError::Failed)?;

        let admin_modules = backend_dir().join("admin/node_modules");
        let local_manifest = admin_modules.join("wrangler/package.json");
        let installed = fs::read(local_manifest)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|manifest| manifest["version"] == VERSION);
        if !installed {
            return Err(DbError::MissingTool);
        }
        let mut cmd = Command::new(admin_modules.join(".bin/wrangler"));
        cmd.current_dir(&scratch.0).env_clear();
        for key in ["PATH", "HOME"] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        let output = cmd
            .args(["d1", "execute", "DB", "--local", "--json", "--config"])
            .arg(config)
            .arg("--persist-to")
            .arg(&self.state)
            .arg("--file")
            .arg(file)
            .env("WRANGLER_SEND_METRICS", "false")
            .env("WRANGLER_WRITE_LOGS", "false")
            .env("npm_config_logs_max", "0")
            .stdin(Stdio::null())
            .output()
            .map_err(|_| DbError::Failed)?;
        if !output.status.success() {
            return Err(DbError::Failed);
        }
        let sets: Value = serde_json::from_slice(&output.stdout).map_err(|_| DbError::Failed)?;
        sets.as_array()
            .ok_or(DbError::Failed)?
            .iter()
            .map(|set| {
                let rows = set["results"].as_array().ok_or(DbError::Failed)?;
                rows.iter()
                    .map(|row| row.as_object().cloned().ok_or(DbError::Failed))
                    .collect()
            })
            .collect()
    }

    /// Runs one shared batch as a single Wrangler script. Wrangler executes a script atomically,
    /// so a failing guard or statement commits nothing. Returns one row set per statement.
    pub(crate) fn run_batch(&self, batch: &[Stmt]) -> Result<Vec<Vec<Row>>, DbError> {
        if batch.is_empty() {
            return Ok(Vec::new());
        }
        self.run(&script(batch))
    }
}

/// Renders one shared statement batch as a Wrangler script: one statement per line, each ending in `;`.
pub(crate) fn script(batch: &[Stmt]) -> String {
    let mut sql = String::new();
    for stmt in batch {
        let rendered = stmt.to_literal_sql();
        sql.push_str(rendered.trim_end().trim_end_matches(';'));
        sql.push_str(";\n");
    }
    sql
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_inside_checkout_or_public_directory_is_rejected() {
        assert!(matches!(Db::open(&backend_dir()), Err(DbError::UnsafePath)));
        let scratch = Scratch::new().unwrap();
        let outside = scratch.0.join("public");
        DirBuilder::new().mode(0o755).create(&outside).unwrap();
        assert!(matches!(Db::open(&outside), Err(DbError::UnsafePath)));
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn upgrade_preserves_populated_0002_and_batch_failure_rolls_back() {
        let scratch = Scratch::new().unwrap();
        let db = Db::open(&scratch.0).unwrap();
        db.run(include_str!("../../../migrations/0002_master_data.sql"))
            .unwrap();
        db.run("INSERT INTO love_statuses VALUES ('fixture', 'daily', 'reading', 1, 1);")
            .unwrap();
        let before = db.run("SELECT * FROM love_statuses;").unwrap();
        db.migrate().unwrap();
        db.migrate().unwrap();
        assert_eq!(db.run("SELECT * FROM love_statuses;").unwrap(), before);
        let read = "SELECT * FROM knowledge_releases;";
        assert!(db.run(read).unwrap()[0].is_empty());
        assert!(db.run("INSERT INTO knowledge_write_guard VALUES (1,1); INSERT INTO knowledge_write_guard VALUES (1,0);").is_err());
        assert!(db.run("SELECT * FROM knowledge_write_guard;").unwrap()[0].is_empty());
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn valid_import_rolls_back_after_second_chunk_write_fails() {
        let scratch = Scratch::new().unwrap();
        let store = crate::Store::open(&scratch.0).unwrap();
        store.db.migrate().unwrap();
        store.db.run("CREATE TRIGGER fail_chunk BEFORE INSERT ON knowledge_chunks WHEN NEW.part = 1 BEGIN SELECT RAISE(ABORT, 'synthetic'); END;").unwrap();
        let mut input = br#"{"schema_version":1,"release_id":"interrupted"}"#.to_vec();
        input.resize(32769, b' ');
        assert!(matches!(
            store.import(&input),
            Err(crate::StoreError::Database)
        ));
        let rows = store.db.run("SELECT release_id FROM knowledge_releases; SELECT release_id FROM knowledge_chunks; SELECT id FROM audit_events; SELECT singleton FROM knowledge_write_guard;").unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(Vec::is_empty));
    }
}
