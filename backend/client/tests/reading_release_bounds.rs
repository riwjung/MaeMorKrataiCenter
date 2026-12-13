use async_trait::async_trait;
use backend_client::readings::store::{
    ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement, StoreError,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

const CHUNK: usize = 32_768;
const MAX: usize = 16_777_216;

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        write!(out, "{byte:02X}").unwrap();
    }
    out
}

struct PagedRelease {
    bytes: Vec<u8>,
    calls: AtomicUsize,
}

#[async_trait]
impl ReadingSqlPort for PagedRelease {
    async fn batch(&self, batch: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        let call = self.calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(batch.len(), 1);
        let rows = if call == 0 {
            assert!(batch[0].sql.contains("knowledge_active"));
            vec![json!({
                "id": "profile", "generation": 9, "state":"published",
                "bytes": self.bytes.len(), "digest": hex(&Sha256::digest(&self.bytes))
            })
            .to_string()]
        } else {
            assert!(batch[0].sql.contains("ORDER BY part LIMIT 64"));
            let [SqlParameter::Text(id), SqlParameter::Integer(start)] =
                batch[0].parameters.as_slice()
            else {
                panic!("chunk query must bind release and start part")
            };
            assert_eq!(id, "profile");
            assert_eq!(*start as usize, (call - 1) * 64);
            self.bytes
                .chunks(CHUNK)
                .enumerate()
                .skip(*start as usize)
                .take(64)
                .map(|(part, bytes)| json!({"part": part,"bytes":hex(bytes)}).to_string())
                .collect()
        };
        Ok(vec![rows])
    }
}

#[test]
fn full_envelope_uses_at_most_eight_chunk_pages() {
    let mut data = br#"{"schema_version":1,"release_id":"profile"}"#.to_vec();
    data.resize(MAX, b' ');
    check_release(data, 0);
}

#[test]
fn dense_published_fixture_loads_all_cards_and_labeled_statuses() {
    let statuses = ["single", "talking", "partnered", "complicated"];
    let term = "ก".repeat(682);
    let cards: Vec<_> = (0..78)
        .map(|i| {
            json!({
                "card_key": format!("c{i}"), "display_name": "ชื่อไพ่"
            })
        })
        .collect();
    let mut rows = Vec::new();
    for card in &cards {
        for category in ["love", "work", "money", "life"] {
            let text = json!({
                "keyword": term, "meaning": term, "condition": term,
                "person_trait": term, "advice": term
            });
            let texts = if category == "love" {
                statuses
                    .iter()
                    .map(|status| {
                        let mut item = text.clone();
                        item["status_key"] = json!(status);
                        item
                    })
                    .collect()
            } else {
                vec![text]
            };
            rows.push(json!({
                "card_key": card["card_key"], "category": category, "score": 6,
                "texts": texts
            }));
        }
    }
    let data = serde_json::to_vec(&json!({
        "schema_version": 1, "release_id": "profile", "cards": cards,
        "statuses": statuses.map(|key| json!({"status_key": key,"label": "สถานะ"})),
        "base_rows": rows
    }))
    .unwrap();
    assert!(data.len() > 5_000_000);
    check_release(data, 78);
}

fn check_release(data: Vec<u8>, cards: usize) {
    let size = data.len();
    let parts = size.div_ceil(CHUNK);
    let pages = if parts == MAX / CHUNK {
        parts / 64
    } else {
        parts / 64 + 1
    };
    let db = Arc::new(PagedRelease {
        bytes: data,
        calls: AtomicUsize::new(0),
    });
    let store = SqlReadingStore::new(db.clone());
    let start = std::time::Instant::now();
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let active = rt.block_on(store.load_active()).unwrap().unwrap();
    assert_eq!(active.generation, 9);
    assert_eq!(active.release.snapshot.id().as_str(), "profile");
    assert_eq!(active.release.snapshot.card_keys().count(), cards);
    assert_eq!(db.calls.load(Ordering::Relaxed), pages + 1);
    eprintln!(
        "{size} release bytes, {pages} chunk pages, host elapsed {:?}",
        start.elapsed()
    );
}
