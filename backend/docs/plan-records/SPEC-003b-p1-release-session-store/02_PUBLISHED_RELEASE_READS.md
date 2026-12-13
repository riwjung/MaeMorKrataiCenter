---
model: sonnet
effort: medium
reason: "Build release-local accessors and bound D1 payload verification."
---

# Read verified published releases

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Run from `backend/` after Task 01. Follow its [patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Use the local D1 adapter in the test patch. Its token scanner replaces only numbered bind markers outside SQL strings. The separate host adapter captures page count and builds two large synthetic payloads.

```diff
diff --git a/client/tests/d1_readings_store/support.rs b/client/tests/d1_readings_store/support.rs
new file mode 100644
index 0000000..f191d76
--- /dev/null
+++ b/client/tests/d1_readings_store/support.rs
@@ -0,0 +1,122 @@
+use async_trait::async_trait;
+use backend_client::readings::store::{ReadingSqlPort, SqlParameter, SqlStatement, StoreError};
+use d1_local::D1Local;
+use sha2::{Digest, Sha256};
+use std::fmt::Write as _;
+use std::future::Future;
+use std::sync::atomic::{AtomicUsize, Ordering};
+
+static SERIAL: AtomicUsize = AtomicUsize::new(0);
+
+pub(super) fn run<F: Future>(task: F) -> F::Output {
+    tokio::runtime::Builder::new_current_thread()
+        .build()
+        .unwrap()
+        .block_on(task)
+}
+
+pub(super) struct LocalSql(pub(super) D1Local);
+
+#[async_trait]
+impl ReadingSqlPort for LocalSql {
+    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
+        execute(&self.0, &statements)
+    }
+}
+
+fn literal(param: &SqlParameter) -> String {
+    match param {
+        SqlParameter::Text(text) => format!("CAST(x'{}' AS TEXT)", hex(text.as_bytes())),
+        SqlParameter::Integer(number) => number.to_string(),
+        SqlParameter::Null => "NULL".into(),
+    }
+}
+
+// All production statement texts are ASCII. Numbered bind markers occur outside SQL literals.
+fn render(statement: &SqlStatement) -> String {
+    let bytes = statement.sql.as_bytes();
+    assert!(bytes.is_ascii());
+    let mut pos = 0;
+    let mut quoted = false;
+    let mut rendered = String::new();
+    while pos < bytes.len() {
+        let next = bytes[pos];
+        pos += 1;
+        if next == b'\'' {
+            quoted = !quoted;
+        }
+        if next == b'?' && !quoted {
+            let start = pos;
+            while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
+                pos += 1;
+            }
+            let parameter: usize = statement.sql[start..pos].parse().unwrap();
+            rendered.push_str(&literal(&statement.parameters[parameter - 1]));
+        } else {
+            rendered.push(char::from(next));
+        }
+    }
+    rendered
+}
+
+pub(super) fn execute(
+    db: &D1Local,
+    statements: &[SqlStatement],
+) -> Result<Vec<Vec<String>>, StoreError> {
+    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
+    let path = db.state_dir().join(format!("reading-batch-{serial}.sql"));
+    let body = statements
+        .iter()
+        .map(render)
+        .collect::<Vec<_>>()
+        .join(";\n");
+    std::fs::write(&path, body + ";").unwrap();
+    let results = db.exec_file(&path);
+    std::fs::remove_file(&path).unwrap();
+    results
+        .map_err(|_| StoreError::Unavailable)?
+        .into_iter()
+        .map(|rows| {
+            rows.into_iter()
+                .map(|row| {
+                    row["row_json"]
+                        .as_str()
+                        .map(str::to_owned)
+                        .ok_or(StoreError::Corrupt)
+                })
+                .collect()
+        })
+        .collect()
+}
+
+pub(super) fn hex(bytes: &[u8]) -> String {
+    let mut out = String::with_capacity(bytes.len() * 2);
+    for byte in bytes {
+        write!(&mut out, "{byte:02X}").unwrap();
+    }
+    out
+}
+
+pub(super) fn seed_release(db: &D1Local, id: &str, state: &str, payload: &[u8]) {
+    assert!(id
+        .bytes()
+        .all(|byte| byte.is_ascii_lowercase() || byte == b'-'));
+    assert!(matches!(state, "published" | "draft"));
+    let digest = hex(&Sha256::digest(payload));
+    let size = payload.len();
+    let mut sql = format!(
+        "INSERT INTO knowledge_releases VALUES ('{id}','{state}',1,0,{size},x'{digest}');\n"
+    );
+    for (part, chunk) in payload.chunks(32_768).enumerate() {
+        writeln!(
+            sql,
+            "INSERT INTO knowledge_chunks VALUES ('{id}',{part},x'{}');",
+            hex(chunk)
+        )
+        .unwrap();
+    }
+    let path = db.state_dir().join("reading-release.sql");
+    std::fs::write(&path, sql).unwrap();
+    db.exec_file(&path).unwrap();
+    std::fs::remove_file(path).unwrap();
+}
```

## Tests

```diff
diff --git a/client/tests/d1_readings_store.rs b/client/tests/d1_readings_store.rs
index 52473f9..f14cc67 100644
--- a/client/tests/d1_readings_store.rs
+++ b/client/tests/d1_readings_store.rs
@@ -25,3 +25,8 @@ fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
     assert_eq!(db.count("reading_traces"), 0);
     assert_eq!(db.count("reading_stage_parts"), 0);
 }
+
+#[path = "d1_readings_store/release.rs"]
+mod release;
+#[path = "d1_readings_store/support.rs"]
+mod support;
diff --git a/client/tests/d1_readings_store/release.rs b/client/tests/d1_readings_store/release.rs
new file mode 100644
index 0000000..0b09e72
--- /dev/null
+++ b/client/tests/d1_readings_store/release.rs
@@ -0,0 +1,149 @@
+use super::support::{run, seed_release, LocalSql};
+use backend_client::readings::store::{SqlReadingStore, StoreError};
+use backend_engine_a::knowledge::{AnswerMode, Category, Intent};
+use d1_local::D1Local;
+use serde_json::json;
+use std::sync::Arc;
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn published_read_uses_release_local_names_and_activation_generation() {
+    run(async {
+        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_release")));
+        let store = SqlReadingStore::new(db.clone());
+        assert!(store.load_active().await.unwrap().is_none());
+        let a = serde_json::to_vec(&json!({
+            "schema_version": 1, "release_id": "a",
+            "cards": [{"card_key": "retired", "display_name": "ชื่อเดิม"}],
+            "statuses": [{"status_key": "single", "label": "คนโสด"}],
+            "contexts": [{"category": "life", "intent": "direction", "mode": "advice"}]
+        }))
+        .unwrap();
+        let b = serde_json::to_vec(&json!({
+            "schema_version": 1, "release_id": "b",
+            "cards": [{"card_key": "other", "display_name": "ชื่อใหม่"}],
+            "statuses": [{"status_key": "new-status", "label": "สถานะใหม่"}],
+        }))
+        .unwrap();
+        seed_release(&db.0, "a", "published", &a);
+        seed_release(&db.0, "b", "published", &b);
+        seed_release(
+            &db.0,
+            "draft",
+            "draft",
+            br#"{"schema_version":1,"release_id":"draft"}"#,
+        );
+        assert_eq!(
+            store
+                .load_published(&"draft".parse().unwrap())
+                .await
+                .unwrap_err(),
+            StoreError::MissingRelease
+        );
+        db.0.exec("INSERT INTO knowledge_active VALUES (1,'a',1)")
+            .unwrap();
+        let first = store.load_active().await.unwrap().unwrap();
+        let snapshot = &first.release.snapshot;
+        assert_eq!(
+            snapshot
+                .card_keys()
+                .map(|key| key.as_str())
+                .collect::<Vec<_>>(),
+            ["retired"]
+        );
+        assert_eq!(
+            snapshot.card_name(&"retired".parse().unwrap()),
+            Some("ชื่อเดิม")
+        );
+        assert_eq!(
+            snapshot
+                .status_options()
+                .map(|(key, label)| (key.as_str(), label))
+                .collect::<Vec<_>>(),
+            [("single", "คนโสด")]
+        );
+        assert_eq!(
+            snapshot
+                .contexts()
+                .map(|(key, mode)| (key.category, key.intent, mode))
+                .collect::<Vec<_>>(),
+            [(Category::Life, Intent::Direction, AnswerMode::Advice)]
+        );
+        db.0.exec("UPDATE knowledge_active SET release_id='b', generation=2")
+            .unwrap();
+        let active_b = store.load_active().await.unwrap().unwrap();
+        assert!(active_b
+            .release
+            .snapshot
+            .supports_status(&"new-status".parse().unwrap()));
+        assert!(!snapshot.supports_status(&"new-status".parse().unwrap()));
+        db.0.exec("UPDATE knowledge_active SET release_id='a', generation=3")
+            .unwrap();
+        let reloaded = SqlReadingStore::new(db.clone())
+            .load_active()
+            .await
+            .unwrap()
+            .unwrap();
+        assert_eq!(reloaded.release.digest, first.release.digest);
+        assert_eq!(reloaded.generation, 3);
+        assert_eq!(
+            store
+                .load_published(&"b".parse().unwrap())
+                .await
+                .unwrap()
+                .snapshot
+                .id()
+                .as_str(),
+            "b"
+        );
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn rejects_manifest_chunk_id_and_decoder_corruption() {
+    run(async {
+        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_corruption")));
+        let store = SqlReadingStore::new(db.clone());
+        let good = br#"{"schema_version":1,"release_id":"wrong"}"#;
+        seed_release(&db.0, "wrong", "published", good);
+        seed_release(&db.0, "bad-id", "published", good);
+        seed_release(&db.0, "bad-json", "published", b"not json");
+        seed_release(&db.0, "extra", "published", good);
+        seed_release(&db.0, "gap", "published", good);
+        seed_release(&db.0, "short", "published", good);
+        db.0.exec("UPDATE knowledge_releases SET payload_digest=zeroblob(32) WHERE release_id='wrong'; INSERT INTO knowledge_chunks VALUES ('extra',1,x'00'); UPDATE knowledge_chunks SET part=2 WHERE release_id='gap'; UPDATE knowledge_releases SET payload_bytes=payload_bytes+1 WHERE release_id='short';").unwrap();
+        for id in ["bad-id", "bad-json", "wrong", "extra", "gap", "short"] {
+            assert_eq!(
+                store
+                    .load_published(&id.parse().unwrap())
+                    .await
+                    .unwrap_err(),
+                StoreError::Corrupt,
+                "{id}"
+            );
+        }
+        db.0.exec("INSERT INTO knowledge_active VALUES (1,'wrong',1)")
+            .unwrap();
+        assert_eq!(store.load_active().await.unwrap_err(), StoreError::Corrupt);
+    });
+}
+
+#[test]
+#[ignore = "needs local Wrangler and D1; run with make test-d1"]
+fn full_sixty_four_chunk_page_round_trips_local_d1() {
+    run(async {
+        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_full_page")));
+        let mut payload = br#"{"schema_version":1,"release_id":"profile"}"#.to_vec();
+        payload.resize(64 * 32_768, b' ');
+        seed_release(&db.0, "profile", "published", &payload);
+        db.0.exec("INSERT INTO knowledge_active VALUES (1,'profile',1)")
+            .unwrap();
+        let release = SqlReadingStore::new(db)
+            .load_active()
+            .await
+            .unwrap()
+            .unwrap();
+        assert_eq!(release.release.snapshot.id().as_str(), "profile");
+    });
+}
diff --git a/client/tests/reading_release_bounds.rs b/client/tests/reading_release_bounds.rs
new file mode 100644
index 0000000..d65c495
--- /dev/null
+++ b/client/tests/reading_release_bounds.rs
@@ -0,0 +1,141 @@
+use async_trait::async_trait;
+use backend_client::readings::store::{
+    ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement, StoreError,
+};
+use serde_json::json;
+use sha2::{Digest, Sha256};
+use std::fmt::Write;
+use std::sync::{
+    atomic::{AtomicUsize, Ordering},
+    Arc,
+};
+
+const CHUNK: usize = 32_768;
+const MAX: usize = 16_777_216;
+
+fn hex(bytes: &[u8]) -> String {
+    let mut out = String::with_capacity(2 * bytes.len());
+    for byte in bytes {
+        write!(out, "{byte:02X}").unwrap();
+    }
+    out
+}
+
+struct PagedRelease {
+    bytes: Vec<u8>,
+    calls: AtomicUsize,
+}
+
+#[async_trait]
+impl ReadingSqlPort for PagedRelease {
+    async fn batch(&self, batch: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
+        let call = self.calls.fetch_add(1, Ordering::Relaxed);
+        assert_eq!(batch.len(), 1);
+        let rows = if call == 0 {
+            assert!(batch[0].sql.contains("knowledge_active"));
+            vec![json!({
+                "id": "profile", "generation": 9, "state":"published",
+                "bytes": self.bytes.len(), "digest": hex(&Sha256::digest(&self.bytes))
+            })
+            .to_string()]
+        } else {
+            assert!(batch[0].sql.contains("ORDER BY part LIMIT 64"));
+            let [SqlParameter::Text(id), SqlParameter::Integer(start)] =
+                batch[0].parameters.as_slice()
+            else {
+                panic!("chunk query must bind release and start part")
+            };
+            assert_eq!(id, "profile");
+            assert_eq!(*start as usize, (call - 1) * 64);
+            self.bytes
+                .chunks(CHUNK)
+                .enumerate()
+                .skip(*start as usize)
+                .take(64)
+                .map(|(part, bytes)| json!({"part": part,"bytes":hex(bytes)}).to_string())
+                .collect()
+        };
+        Ok(vec![rows])
+    }
+}
+
+#[test]
+fn full_envelope_uses_at_most_eight_chunk_pages() {
+    let mut data = br#"{"schema_version":1,"release_id":"profile"}"#.to_vec();
+    data.resize(MAX, b' ');
+    check_release(data, 0);
+}
+
+#[test]
+fn dense_published_fixture_loads_all_cards_and_labeled_statuses() {
+    let statuses = ["single", "talking", "partnered", "complicated"];
+    let term = "ก".repeat(682);
+    let cards: Vec<_> = (0..78)
+        .map(|i| {
+            json!({
+                "card_key": format!("c{i}"), "display_name": "ชื่อไพ่"
+            })
+        })
+        .collect();
+    let mut rows = Vec::new();
+    for card in &cards {
+        for category in ["love", "work", "money", "life"] {
+            let text = json!({
+                "keyword": term, "meaning": term, "condition": term,
+                "person_trait": term, "advice": term
+            });
+            let texts = if category == "love" {
+                statuses
+                    .iter()
+                    .map(|status| {
+                        let mut item = text.clone();
+                        item["status_key"] = json!(status);
+                        item
+                    })
+                    .collect()
+            } else {
+                vec![text]
+            };
+            rows.push(json!({
+                "card_key": card["card_key"], "category": category, "score": 6,
+                "texts": texts
+            }));
+        }
+    }
+    let data = serde_json::to_vec(&json!({
+        "schema_version": 1, "release_id": "profile", "cards": cards,
+        "statuses": statuses.map(|key| json!({"status_key": key,"label": "สถานะ"})),
+        "base_rows": rows
+    }))
+    .unwrap();
+    assert!(data.len() > 5_000_000);
+    check_release(data, 78);
+}
+
+fn check_release(data: Vec<u8>, cards: usize) {
+    let size = data.len();
+    let parts = size.div_ceil(CHUNK);
+    let pages = if parts == MAX / CHUNK {
+        parts / 64
+    } else {
+        parts / 64 + 1
+    };
+    let db = Arc::new(PagedRelease {
+        bytes: data,
+        calls: AtomicUsize::new(0),
+    });
+    let store = SqlReadingStore::new(db.clone());
+    let start = std::time::Instant::now();
+    let rt = tokio::runtime::Builder::new_current_thread()
+        .build()
+        .unwrap();
+    let active = rt.block_on(store.load_active()).unwrap().unwrap();
+    assert_eq!(active.generation, 9);
+    assert_eq!(active.release.snapshot.id().as_str(), "profile");
+    assert_eq!(active.release.snapshot.card_keys().count(), cards);
+    assert_eq!(db.calls.load(Ordering::Relaxed), pages + 1);
+    eprintln!(
+        "{size} release bytes, {pages} chunk pages, host elapsed {:?}",
+        start.elapsed()
+    );
+}
```

## Red

```sh
cargo test --locked -p backend-client --test reading_release_bounds -- --nocapture --test-threads=1
cargo test --locked -p backend-client --test d1_readings_store release:: -- --ignored --test-threads=1
```

Both test binaries fail to compile because the SQL port and store exports do not exist.

## Implementation

Add the transport and release loader. Limit each page to 64 parts. Check exact byte lengths, digest, decoder and snapshot ID even when reading a historical published ID. Keep publication readiness with the publication writer.

```diff
diff --git a/client/src/readings/store.rs b/client/src/readings/store.rs
index ef538dc..a574b19 100644
--- a/client/src/readings/store.rs
+++ b/client/src/readings/store.rs
@@ -8,9 +8,12 @@ use serde::{Deserialize, Serialize};
 use std::sync::Arc;
 
 mod proof;
+mod release;
+mod sql;
 pub use proof::{
     IntakeId, ReadingEntropy, ReadingId, SecureReadingEntropy, SessionBearer, SessionProof,
 };
+pub use sql::{ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement};
 
 pub const SCREENING_TTL_SECS: u64 = 600;
 pub const READING_TTL_SECS: u64 = 30 * 24 * 60 * 60;
diff --git a/client/src/readings/store/release.rs b/client/src/readings/store/release.rs
new file mode 100644
index 0000000..f2e5ed7
--- /dev/null
+++ b/client/src/readings/store/release.rs
@@ -0,0 +1,145 @@
+use super::{
+    sql::{one, MAX_INTEGER},
+    ActiveRelease, PublishedRelease, SqlReadingStore, SqlStatement, StoreError,
+};
+use backend_engine_a::knowledge::{parse_release_json, ReleaseId};
+use serde::Deserialize;
+use sha2::{Digest, Sha256};
+use std::sync::Arc;
+
+const CHUNK_BYTES: usize = 32768;
+const MAX_BYTES: usize = 16 * 1024 * 1024;
+const PAGE_PARTS: usize = 64;
+
+const ACTIVE: &str = "
+    SELECT json_object('id', a.release_id, 'generation', a.generation, 'state', r.state,
+                       'bytes', r.payload_bytes, 'digest', hex(r.payload_digest)) AS row_json
+    FROM knowledge_active a LEFT JOIN knowledge_releases r ON r.release_id = a.release_id
+    WHERE a.singleton = 1";
+const PUBLISHED: &str = "
+    SELECT json_object('id', release_id, 'state', state, 'bytes', payload_bytes,
+                       'digest', hex(payload_digest)) AS row_json
+    FROM knowledge_releases WHERE release_id = ?1 AND state = 'published'";
+const CHUNKS: &str = "
+    SELECT json_object('part', part, 'bytes', hex(payload)) AS row_json
+    FROM knowledge_chunks WHERE release_id = ?1 AND part >= CAST(?2 AS INTEGER)
+    ORDER BY part LIMIT 64";
+
+#[derive(Deserialize)]
+struct Header {
+    id: ReleaseId,
+    generation: Option<u64>,
+    state: String,
+    bytes: usize,
+    digest: String,
+}
+
+#[derive(Deserialize)]
+struct Chunk {
+    part: usize,
+    bytes: String,
+}
+
+fn from_hex(hex: &[u8], buffer: &mut Vec<u8>) -> Result<(), StoreError> {
+    fn digit(byte: u8) -> Result<u8, StoreError> {
+        match byte {
+            b'0'..=b'9' => Ok(byte - b'0'),
+            b'A'..=b'F' => Ok(byte - b'A' + 10),
+            _ => Err(StoreError::Corrupt),
+        }
+    }
+    if hex.len() % 2 != 0 {
+        return Err(StoreError::Corrupt);
+    }
+    for pair in hex.chunks_exact(2) {
+        buffer.push((digit(pair[0])? << 4) | digit(pair[1])?);
+    }
+    Ok(())
+}
+
+pub(super) fn decode_hex_digest(hex: &str) -> Result<[u8; 32], StoreError> {
+    if hex.len() != 64 {
+        return Err(StoreError::Corrupt);
+    }
+    let mut digest = Vec::with_capacity(32);
+    from_hex(hex.as_bytes(), &mut digest)?;
+    digest.try_into().map_err(|_| StoreError::Corrupt)
+}
+
+impl SqlReadingStore {
+    pub async fn load_active(&self) -> Result<Option<ActiveRelease>, StoreError> {
+        let Some(header) = one(self.query::<Header>(SqlStatement::new(ACTIVE, [])).await?)? else {
+            return Ok(None);
+        };
+        let generation = header
+            .generation
+            .filter(|value| (1..=MAX_INTEGER).contains(value))
+            .ok_or(StoreError::Corrupt)?;
+        let release = self.read_release(header).await?;
+        Ok(Some(ActiveRelease {
+            generation,
+            release,
+        }))
+    }
+
+    pub async fn load_published(&self, id: &ReleaseId) -> Result<PublishedRelease, StoreError> {
+        let header = one(self
+            .query::<Header>(SqlStatement::new(PUBLISHED, [id.as_str().into()]))
+            .await?)?
+        .ok_or(StoreError::MissingRelease)?;
+        if &header.id != id {
+            return Err(StoreError::Corrupt);
+        }
+        self.read_release(header).await
+    }
+
+    async fn read_release(&self, header: Header) -> Result<PublishedRelease, StoreError> {
+        if header.state != "published" || !(1..=MAX_BYTES).contains(&header.bytes) {
+            return Err(StoreError::Corrupt);
+        }
+        let digest = decode_hex_digest(&header.digest)?;
+        let part_count = header.bytes.div_ceil(CHUNK_BYTES);
+        let mut bytes = Vec::with_capacity(header.bytes);
+        let mut part = 0;
+        loop {
+            let page = self
+                .query::<Chunk>(SqlStatement::new(
+                    CHUNKS,
+                    [header.id.as_str().into(), (part as u64).into()],
+                ))
+                .await?;
+            if page.is_empty() {
+                break;
+            }
+            if page.len() > PAGE_PARTS {
+                return Err(StoreError::Corrupt);
+            }
+            let page_len = page.len();
+            for chunk in page {
+                if part >= part_count
+                    || chunk.part != part
+                    || chunk.bytes.len() != 2 * (header.bytes - bytes.len()).min(CHUNK_BYTES)
+                {
+                    return Err(StoreError::Corrupt);
+                }
+                from_hex(chunk.bytes.as_bytes(), &mut bytes)?;
+                part += 1;
+            }
+            if page_len < PAGE_PARTS || part == MAX_BYTES / CHUNK_BYTES {
+                break;
+            }
+        }
+        if part != part_count || bytes.len() != header.bytes || Sha256::digest(&bytes)[..] != digest
+        {
+            return Err(StoreError::Corrupt);
+        }
+        let snapshot = parse_release_json(&bytes).map_err(|_| StoreError::Corrupt)?;
+        if snapshot.id() != &header.id {
+            return Err(StoreError::Corrupt);
+        }
+        Ok(PublishedRelease {
+            snapshot: Arc::new(snapshot),
+            digest,
+        })
+    }
+}
diff --git a/client/src/readings/store/sql.rs b/client/src/readings/store/sql.rs
new file mode 100644
index 0000000..2af78de
--- /dev/null
+++ b/client/src/readings/store/sql.rs
@@ -0,0 +1,157 @@
+use super::StoreError;
+use async_trait::async_trait;
+use serde::de::DeserializeOwned;
+use serde::Deserialize;
+use std::sync::Arc;
+use worker::send::SendFuture;
+use worker::{D1Database, D1SessionConstraint, D1Type};
+
+pub enum SqlParameter {
+    Text(String),
+    Integer(u64),
+    Null,
+}
+
+impl From<&str> for SqlParameter {
+    fn from(value: &str) -> Self {
+        Self::Text(value.into())
+    }
+}
+
+impl From<String> for SqlParameter {
+    fn from(value: String) -> Self {
+        Self::Text(value)
+    }
+}
+
+impl From<u64> for SqlParameter {
+    fn from(value: u64) -> Self {
+        Self::Integer(value)
+    }
+}
+
+pub struct SqlStatement {
+    pub sql: &'static str,
+    pub parameters: Vec<SqlParameter>,
+}
+
+impl SqlStatement {
+    pub fn new(sql: &'static str, parameters: impl Into<Vec<SqlParameter>>) -> Self {
+        Self {
+            sql,
+            parameters: parameters.into(),
+        }
+    }
+}
+
+#[async_trait]
+pub trait ReadingSqlPort: Send + Sync {
+    /// Execute one atomic batch against current primary state. Each query returns row_json TEXT.
+    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError>;
+}
+
+pub struct SqlReadingStore {
+    pub(super) db: Arc<dyn ReadingSqlPort>,
+}
+
+impl SqlReadingStore {
+    pub fn new(db: Arc<dyn ReadingSqlPort>) -> Self {
+        Self { db }
+    }
+
+    pub fn from_d1(db: D1Database) -> Self {
+        Self::new(Arc::new(WorkerReadingSql(db)))
+    }
+
+    pub(super) async fn run(
+        &self,
+        statements: Vec<SqlStatement>,
+    ) -> Result<Vec<Vec<String>>, StoreError> {
+        let expected = statements.len();
+        let sets = self.db.batch(statements).await?;
+        if sets.len() != expected {
+            return Err(StoreError::Corrupt);
+        }
+        Ok(sets)
+    }
+
+    pub(super) async fn query<T: DeserializeOwned>(
+        &self,
+        statement: SqlStatement,
+    ) -> Result<Vec<T>, StoreError> {
+        let mut results = self.run(vec![statement]).await?;
+        decode(results.pop().ok_or(StoreError::Corrupt)?)
+    }
+}
+
+pub(super) fn decode<T: DeserializeOwned>(rows: Vec<String>) -> Result<Vec<T>, StoreError> {
+    rows.iter()
+        .map(|row| serde_json::from_str(row).map_err(|_| StoreError::Corrupt))
+        .collect()
+}
+
+pub(super) fn one<T>(mut rows: Vec<T>) -> Result<Option<T>, StoreError> {
+    if rows.len() > 1 {
+        return Err(StoreError::Corrupt);
+    }
+    Ok(rows.pop())
+}
+
+pub(super) const MAX_INTEGER: u64 = 9_007_199_254_740_991;
+
+struct WorkerReadingSql(D1Database);
+
+#[derive(Deserialize)]
+struct Row {
+    row_json: String,
+}
+
+#[async_trait]
+impl ReadingSqlPort for WorkerReadingSql {
+    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
+        SendFuture::new(async {
+            let session = self
+                .0
+                .with_session_constraint(D1SessionConstraint::FirstPrimary)
+                .map_err(|_| StoreError::Unavailable)?;
+            let prepared = statements
+                .iter()
+                .map(|statement| {
+                    let args = statement
+                        .parameters
+                        .iter()
+                        .map(|argument| match argument {
+                            SqlParameter::Null => Ok(D1Type::Null),
+                            SqlParameter::Text(text) => Ok(D1Type::Text(text)),
+                            SqlParameter::Integer(value) if *value <= MAX_INTEGER => {
+                                Ok(D1Type::Real(*value as f64))
+                            }
+                            SqlParameter::Integer(_) => Err(StoreError::InvalidInput),
+                        })
+                        .collect::<Result<Vec<_>, _>>()?;
+                    session
+                        .prepare(statement.sql)
+                        .bind_refs(&args)
+                        .map_err(|_| StoreError::Unavailable)
+                })
+                .collect::<Result<Vec<_>, _>>()?;
+            let results = session
+                .batch(prepared)
+                .await
+                .map_err(|_| StoreError::Unavailable)?;
+            results
+                .iter()
+                .map(|result| {
+                    if !result.success() {
+                        return Err(StoreError::Unavailable);
+                    }
+                    result
+                        .results::<Row>()
+                        .map(|rows| rows.into_iter().map(|row| row.row_json).collect())
+                        .map_err(|_| StoreError::Corrupt)
+                })
+                .collect()
+        })
+        .await
+    }
+}
diff --git a/engine-a/src/knowledge/snapshot.rs b/engine-a/src/knowledge/snapshot.rs
index 930b7c5..0fc3f2b 100644
--- a/engine-a/src/knowledge/snapshot.rs
+++ b/engine-a/src/knowledge/snapshot.rs
@@ -40,6 +40,17 @@ impl ReleaseSnapshot {
     pub fn canonical_json(&self) -> Vec<u8> {
         self.canonical.clone()
     }
+    pub fn card_keys(&self) -> impl Iterator<Item = &CardKey> {
+        self.cards.keys()
+    }
+    pub fn contexts(&self) -> impl Iterator<Item = (ContextKey, AnswerMode)> + '_ {
+        self.contexts.iter().map(|(&key, &mode)| (key, mode))
+    }
+    pub fn status_options(&self) -> impl Iterator<Item = (&StatusKey, &str)> {
+        self.statuses
+            .iter()
+            .filter_map(|(key, label)| Some((key, label.as_deref()?)))
+    }
     pub fn card_name(&self, key: &CardKey) -> Option<&str> {
         self.cards.get(key)?.as_deref()
     }
```

## Green

```sh
cargo test --locked -p backend-client --test reading_release_bounds -- --nocapture --test-threads=1
cargo test --locked -p backend-client --test d1_readings_store release:: -- --ignored --test-threads=1
```

Two host boundary tests and three ignored local D1 release cases pass. The 16 MiB envelope uses one manifest query and eight chunk pages. The dense fixture loads 78 cards and its released relationship labels.

## Standards

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-client -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-client -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

Expect all commands to exit successfully.
