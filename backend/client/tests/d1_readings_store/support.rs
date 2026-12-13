use async_trait::async_trait;
use backend_client::readings::store::{ReadingSqlPort, SqlParameter, SqlStatement, StoreError};
use d1_local::D1Local;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};

static SERIAL: AtomicUsize = AtomicUsize::new(0);

pub(super) fn run<F: Future>(task: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(task)
}

pub(super) struct LocalSql(pub(super) D1Local);

#[async_trait]
impl ReadingSqlPort for LocalSql {
    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        execute(&self.0, &statements)
    }
}

fn literal(param: &SqlParameter) -> String {
    match param {
        SqlParameter::Text(text) => format!("CAST(x'{}' AS TEXT)", hex(text.as_bytes())),
        SqlParameter::Integer(number) => number.to_string(),
        SqlParameter::Null => "NULL".into(),
    }
}

// All production statement texts are ASCII. Numbered bind markers occur outside SQL literals.
pub(super) fn render(statement: &SqlStatement) -> String {
    let bytes = statement.sql.as_bytes();
    assert!(bytes.is_ascii());
    let mut pos = 0;
    let mut quoted = false;
    let mut rendered = String::new();
    while pos < bytes.len() {
        let next = bytes[pos];
        pos += 1;
        if next == b'\'' {
            quoted = !quoted;
        }
        if next == b'?' && !quoted {
            let start = pos;
            while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                pos += 1;
            }
            let parameter: usize = statement.sql[start..pos].parse().unwrap();
            rendered.push_str(&literal(&statement.parameters[parameter - 1]));
        } else {
            rendered.push(char::from(next));
        }
    }
    rendered
}

pub(super) fn execute(
    db: &D1Local,
    statements: &[SqlStatement],
) -> Result<Vec<Vec<String>>, StoreError> {
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let path = db.state_dir().join(format!("reading-batch-{serial}.sql"));
    let body = statements
        .iter()
        .map(render)
        .collect::<Vec<_>>()
        .join(";\n");
    std::fs::write(&path, body + ";").unwrap();
    let results = db.exec_file(&path);
    std::fs::remove_file(&path).unwrap();
    results
        .map_err(|_| StoreError::Unavailable)?
        .into_iter()
        .map(|rows| {
            rows.into_iter()
                .map(|row| {
                    row["row_json"]
                        .as_str()
                        .map(str::to_owned)
                        .ok_or(StoreError::Corrupt)
                })
                .collect()
        })
        .collect()
}

pub(super) fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut out, "{byte:02X}").unwrap();
    }
    out
}

pub(super) fn seed_release(db: &D1Local, id: &str, state: &str, payload: &[u8]) {
    assert!(id
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte == b'-'));
    assert!(matches!(state, "published" | "draft"));
    let digest = hex(&Sha256::digest(payload));
    let size = payload.len();
    let mut sql = format!(
        "INSERT INTO knowledge_releases VALUES ('{id}','{state}',1,0,{size},x'{digest}');\n"
    );
    for (part, chunk) in payload.chunks(32_768).enumerate() {
        writeln!(
            sql,
            "INSERT INTO knowledge_chunks VALUES ('{id}',{part},x'{}');",
            hex(chunk)
        )
        .unwrap();
    }
    let path = db.state_dir().join("reading-release.sql");
    std::fs::write(&path, sql).unwrap();
    db.exec_file(&path).unwrap();
    std::fs::remove_file(path).unwrap();
}

pub(super) struct TestClock(pub(super) std::sync::atomic::AtomicU64);

impl backend_client::ports::Clock for TestClock {
    fn now_secs(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl TestClock {
    pub(super) fn set(&self, value: u64) {
        self.0.store(value, Ordering::SeqCst);
    }
}

pub(super) struct TestEntropy(AtomicUsize);

impl TestEntropy {
    pub(super) fn new() -> Self {
        Self(AtomicUsize::new(1))
    }
}

impl backend_client::readings::store::ReadingEntropy for TestEntropy {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), StoreError> {
        let nonce = self.0.fetch_add(1, Ordering::SeqCst).to_le_bytes();
        bytes.fill(0);
        bytes[..nonce.len()].copy_from_slice(&nonce);
        Ok(())
    }
}
