//! D1 binding of the `KnowledgeSql` port. Text and null bind like the master-data adapter;
//! integers bind as JS numbers after the 2^53 check; blobs bind as `Uint8Array`, the
//! documented D1 BLOB input. Chunk uploads bind hex text to avoid converting the entire
//! release into JavaScript number arrays. Results are read
//! from the `row_json` column only. Errors are formatted through `D1Error::cause()`.

use crate::knowledge::sql::{classify_failure, safe_number, KnowledgeSql, SqlFailure};
use async_trait::async_trait;
use backend_knowledge_store::{write::CHUNK_INSERT_SQL, Param, Stmt};
use serde::Deserialize;
use worker::d1::{D1PreparedStatement, D1Result};
use worker::js_sys::Uint8Array;
use worker::send::{SendFuture, SendWrapper};
use worker::wasm_bindgen::JsValue;
use worker::D1Database;

pub struct D1KnowledgeSql {
    db: SendWrapper<D1Database>,
}

impl D1KnowledgeSql {
    pub fn new(db: D1Database) -> Self {
        Self {
            db: SendWrapper::new(db),
        }
    }
}

#[derive(Deserialize)]
struct RowJson {
    #[serde(default)]
    row_json: Option<String>,
}

fn js_param(param: &Param) -> Result<JsValue, SqlFailure> {
    Ok(match param {
        Param::Text(text) => JsValue::from_str(text),
        Param::Int(value) => JsValue::from_f64(safe_number(*value)?),
        Param::Blob(bytes) => Uint8Array::from(bytes.as_slice()).into(),
        Param::HexBlob(bytes) => Uint8Array::from(bytes.as_slice()).to_hex().into(),
        Param::Null => JsValue::NULL,
    })
}

fn prepare(db: &D1Database, stmt: &Stmt) -> Result<D1PreparedStatement, SqlFailure> {
    if let (CHUNK_INSERT_SQL, [release, part, Param::Blob(payload)]) =
        (stmt.sql, stmt.params.as_slice())
    {
        let encoded = Uint8Array::from(payload.as_slice()).to_hex();
        return db
            .prepare("INSERT INTO knowledge_chunks (release_id, part, payload) VALUES (?1, CAST(?2 AS INTEGER), unhex(?3))")
            .bind(&[js_param(release)?, js_param(part)?, encoded.into()])
            .map_err(|e| SqlFailure::Bind(format!("D1 bind error: {e}")));
    }
    let values = stmt
        .params
        .iter()
        .map(js_param)
        .collect::<Result<Vec<_>, _>>()?;
    db.prepare(stmt.sql)
        .bind(&values)
        .map_err(|e| SqlFailure::Bind(format!("D1 bind error: {e}")))
}

fn d1_cause(err: &worker::Error) -> String {
    match err {
        worker::Error::D1(d1) => d1.cause(),
        other => other.to_string(),
    }
}

fn rows(result: &D1Result) -> Result<Vec<String>, SqlFailure> {
    result
        .results::<RowJson>()
        .map(|rows| rows.into_iter().filter_map(|row| row.row_json).collect())
        .map_err(|e| SqlFailure::Unavailable(format!("D1 result decode error: {e}")))
}

#[async_trait]
impl KnowledgeSql for D1KnowledgeSql {
    async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
        let db: &D1Database = &self.db;
        SendFuture::new(async move {
            let prepared = stmts
                .iter()
                .map(|stmt| prepare(db, stmt))
                .collect::<Result<Vec<_>, _>>()?;
            let results = db
                .batch(prepared)
                .await
                .map_err(|e| classify_failure(&d1_cause(&e)))?;
            results.iter().map(rows).collect()
        })
        .await
    }
}
