use crate::support::{block_on, LocalSql};
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::auth::jwt::Role;
use backend_admin::auth::password::hash_password;
use backend_admin::build_router;
use backend_admin::config::Environment;
use backend_admin::knowledge::sql_store::SqlKnowledgeStore;
use backend_admin::ports::UserRecord;
use backend_knowledge_store::hex;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tower::ServiceExt;

const PASSWORD: &str = "long-synthetic-password";
const PEPPER: &str = "synthetic-pepper";
const EMAIL: &str = "staff@example.test";
const ORIGIN: &str = "https://admin.maemorkratai.test";
const UPLOADS: &str = "/v1/admin/knowledge/uploads";
const RELEASE: &str = "/v1/admin/knowledge/releases/routed-release/content";

async fn request_json(
    app: &Router,
    token: Option<&str>,
    method: Method,
    path: &str,
    body: Option<(&str, Vec<u8>)>,
    expected: StatusCode,
) -> Value {
    let mut request = Request::builder()
        .method(method.clone())
        .uri(path)
        .header(header::ORIGIN, ORIGIN);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some((media_type, bytes)) => {
            request = request.header(header::CONTENT_TYPE, media_type);
            Body::from(bytes)
        }
        None => Body::empty(),
    };
    let reply = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = reply.status();
    assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(reply.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], ORIGIN);
    let bytes = axum::body::to_bytes(reply.into_body(), 64 * 1024)
        .await
        .unwrap();
    assert_eq!(
        status,
        expected,
        "{method} {path}: {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).unwrap()
}

fn json_body(value: Value) -> Option<(&'static str, Vec<u8>)> {
    Some(("application/json", serde_json::to_vec(&value).unwrap()))
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn authenticated_upload_routes_commit_exactly_one_draft_and_return_the_same_receipt() {
    block_on(async {
        let store = Arc::new(SqlKnowledgeStore::new(LocalSql::migrated(
            "knowledge_http_upload",
        )));
        store.sql().db.query(
            "INSERT INTO users VALUES ('http-staff','staff@example.test','hash','admin',1,0,0)",
        );
        let auth = MemoryStore::new(PEPPER, STANDARD.encode([17; 32]));
        let password_hash = hash_password(PASSWORD, PEPPER).await.unwrap();
        auth.users.lock().unwrap().insert(
            "http-staff".into(),
            UserRecord {
                id: "http-staff".into(),
                email: EMAIL.into(),
                password_hash,
                role: Role::Admin,
                is_active: true,
            },
        );
        let mut ports = auth.into_ports(Environment::Dev);
        ports.uploads = store.clone();
        ports.knowledge = store.clone();
        let app = build_router(ports);
        let login = request_json(
            &app,
            None,
            Method::POST,
            "/v1/auth/login",
            json_body(json!({"email":EMAIL,"password":PASSWORD})),
            StatusCode::OK,
        )
        .await;
        let token = login["access_token"].as_str();
        assert!(token.is_some());

        let raw = br#"{"base_rows":[{"category":"work","card_key":"a","texts":[{"keyword":"sample"}]}],"schema_version":1,"release_id":"routed-release","cards":[{"card_key":"a"}]}"#;
        let mut exact_bytes = raw.to_vec();
        exact_bytes.resize(8195, b' ');
        let intent = json!({
            "idempotency_key": "http-upload-1",
            "release_id": "routed-release",
            "payload_bytes": exact_bytes.len(),
            "sha256": hex::encode(&Sha256::digest(&exact_bytes)),
        });
        let started = request_json(
            &app,
            token,
            Method::POST,
            UPLOADS,
            json_body(intent.clone()),
            StatusCode::OK,
        )
        .await;
        assert_eq!(started["state"], "receiving");
        let job = format!("{UPLOADS}/{}", started["upload_id"].as_str().unwrap());
        let listing = request_json(&app, token, Method::GET, UPLOADS, None, StatusCode::OK).await;
        assert_eq!(listing, json!([started]));

        for (index, bytes) in exact_bytes
            .chunks(started["part_bytes"].as_u64().unwrap() as usize)
            .enumerate()
        {
            let progress = request_json(
                &app,
                token,
                Method::PUT,
                &format!("{job}/parts/{index}"),
                Some(("application/octet-stream", bytes.to_vec())),
                StatusCode::OK,
            )
            .await;
            assert_eq!(progress["next_part"], index + 1);
        }
        let sealed = request_json(
            &app,
            token,
            Method::POST,
            &format!("{job}/seal"),
            None,
            StatusCode::OK,
        )
        .await;
        assert_eq!(sealed["state"], "validating");
        assert_eq!(sealed["accepted_bytes"], exact_bytes.len());
        let absent = request_json(
            &app,
            token,
            Method::GET,
            RELEASE,
            None,
            StatusCode::NOT_FOUND,
        )
        .await;
        assert_eq!(absent["code"], "NOT_FOUND");

        let advance = format!("{job}/advance");
        let mut progress = sealed;
        let mut previous_checkpoint = 0;
        for _ in 0..32 {
            if progress["state"] == "committed" {
                break;
            }
            assert!(
                matches!(progress["state"].as_str(), Some("validating" | "verified")),
                "{progress}"
            );
            previous_checkpoint = progress["checkpoint"].as_u64().unwrap();
            progress = request_json(
                &app,
                token,
                Method::POST,
                &advance,
                json_body(json!({"checkpoint": previous_checkpoint})),
                StatusCode::OK,
            )
            .await;
            assert!(progress["checkpoint"].as_u64().unwrap() > previous_checkpoint);
        }
        assert_eq!(progress["state"], "committed", "{progress}");
        assert_eq!(progress["committed_revision"], 1);
        assert_eq!(progress["diagnostics"], json!([]));
        assert_eq!(
            request_json(
                &app,
                token,
                Method::POST,
                &advance,
                json_body(json!({"checkpoint": previous_checkpoint})),
                StatusCode::OK,
            )
            .await,
            progress
        );
        assert_eq!(
            request_json(
                &app,
                token,
                Method::POST,
                UPLOADS,
                json_body(intent),
                StatusCode::OK
            )
            .await,
            progress
        );
        let content = request_json(&app, token, Method::GET, RELEASE, None, StatusCode::OK).await;
        assert_eq!(content["state"], "draft");
        assert_eq!(content["revision"], 1);
        assert_eq!(
            content["release"],
            serde_json::from_slice::<Value>(raw).unwrap()
        );
        let chunks = store.sql().db.query(
            "SELECT hex(payload) AS bytes FROM knowledge_chunks WHERE release_id = 'routed-release' ORDER BY part",
        );
        assert_eq!(chunks[0]["bytes"], hex::encode(&exact_bytes));
        let audits = store.sql().db.query(
            "SELECT actor_user_id, target_id FROM audit_events WHERE event_type='knowledge.release.upload'",
        );
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0]["actor_user_id"], "http-staff");
        assert_eq!(audits[0]["target_id"], "routed-release");
    });
}
