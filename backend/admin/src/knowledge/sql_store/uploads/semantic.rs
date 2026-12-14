use std::collections::BTreeSet;

use backend_engine_a::knowledge::{
    upload_records::{CatalogEntry, Section, UploadCatalog, UploadRecord, ValidatedRecord},
    AnswerMode, CardKey, ContextKey, StatusKey,
};
use backend_knowledge_store::{hex, Param, Stmt};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{corrupt, decode, sql, Job, Scope, SqlKnowledgeStore};
use crate::{
    error::AppError,
    knowledge::{sql::KnowledgeSql, upload_api::UploadStatus},
};

const NEXT_RECORDS: &str = "
WITH candidates AS (
    SELECT r.* FROM knowledge_upload_jobs AS job
    JOIN users AS actor ON actor.id = job.actor_user_id
    JOIN knowledge_upload_records AS r ON r.upload_id = job.upload_id
    WHERE job.upload_id = ?1 AND job.actor_user_id = ?2 AND job.expires_at > CAST(?3 AS INTEGER)
      AND actor.is_active = 1 AND actor.role IN ('admin','owner')
      AND job.state = 'validating' AND job.checkpoint = CAST(?4 AS INTEGER)
      AND r.is_catalog = CAST(?5 AS INTEGER) AND r.ordinal > CAST(?6 AS INTEGER)
    ORDER BY r.ordinal LIMIT 4
), bounded AS (
    SELECT *, sum(length(CAST(record_json AS BLOB))) OVER (ORDER BY ordinal) AS work_bytes,
              row_number() OVER (ORDER BY ordinal) AS work_row
    FROM candidates
), source AS (
    SELECT r.*, parent.record_json AS parent_json
    FROM bounded AS r LEFT JOIN knowledge_upload_records AS parent
      ON r.text_index >= 0 AND parent.upload_id = r.upload_id
        AND parent.section = r.section AND parent.record_index = r.record_index AND parent.text_index = -1
    WHERE r.work_row = 1 OR r.work_bytes <= 4096
), facts AS (
    SELECT *,
      json_extract(coalesce(parent_json, record_json),'$.card_key') AS card_key,
      json_extract(record_json,'$.status_key') AS status_key,
      json_extract(coalesce(parent_json, record_json),'$.category') AS category,
      json_extract(coalesce(parent_json, record_json),'$.intent') AS intent
    FROM source
)
SELECT json_object('ordinal',f.ordinal,'section',f.section,'index',f.record_index,
    'text_index',nullif(f.text_index,-1),'value',json(f.record_json),'parent',json(f.parent_json),
    'card', CASE WHEN cards.record IS NOT NULL THEN f.card_key END,
    'status', CASE WHEN statuses.record IS NOT NULL THEN f.status_key END,
    'category', f.category,'intent',f.intent,'mode',contexts.mode) AS row_json
FROM facts AS f
LEFT JOIN knowledge_upload_identities AS cards ON cards.upload_id = f.upload_id AND cards.record = 'cards/' || f.card_key
LEFT JOIN knowledge_upload_identities AS statuses ON statuses.upload_id = f.upload_id AND statuses.record = 'statuses/' || f.status_key
LEFT JOIN knowledge_upload_identities AS contexts ON contexts.upload_id = f.upload_id AND contexts.record = 'contexts/' || f.category || '/' || f.intent
ORDER BY f.ordinal";

const EXISTING_RECORDS: &str = "
SELECT json_quote(record) AS row_json FROM knowledge_upload_identities
WHERE upload_id = ?1 AND record IN (SELECT value FROM json_each(?2))";

const INSERT_IDENTITIES: &str = "
INSERT INTO knowledge_upload_identities (upload_id,record,mode)
SELECT ?1, json_extract(value,'$.record'), json_extract(value,'$.mode') FROM json_each(?2)";

const INSERT_FIELDS: &str = "
INSERT INTO knowledge_upload_fields (upload_id,record,field,value_digest)
SELECT ?1, json_extract(value,'$[0]'), json_extract(value,'$[1]'), unhex(json_extract(value,'$[2]'))
FROM json_each(?2)";

const UPDATE_CURSOR: &str = "
UPDATE knowledge_upload_jobs SET semantic_cursor = CAST(?2 AS INTEGER),
    checkpoint = checkpoint + 1 WHERE upload_id = ?1";

#[derive(Deserialize)]
struct SemanticRow {
    ordinal: i64,
    section: Section,
    index: u32,
    text_index: Option<u32>,
    value: Value,
    parent: Option<Value>,
    card: Option<CardKey>,
    status: Option<StatusKey>,
    category: Option<backend_engine_a::knowledge::Category>,
    intent: Option<backend_engine_a::knowledge::Intent>,
    mode: Option<AnswerMode>,
}

struct Catalog {
    card: Option<CardKey>,
    status: Option<StatusKey>,
    context: Option<(ContextKey, AnswerMode)>,
}

impl UploadCatalog for Catalog {
    fn has_card(&self, key: &CardKey) -> bool {
        self.card.as_ref() == Some(key)
    }
    fn has_status(&self, key: &StatusKey) -> bool {
        self.status.as_ref() == Some(key)
    }
    fn mode_for(&self, key: ContextKey) -> Option<AnswerMode> {
        self.context
            .filter(|(stored, _)| *stored == key)
            .map(|(_, mode)| mode)
    }
}

#[derive(Serialize)]
struct Identity<'a> {
    record: &'a str,
    mode: Option<AnswerMode>,
}

fn json_arg<T: Serialize>(value: T) -> Result<Param, AppError> {
    serde_json::to_string(&value)
        .map(Param::Text)
        .map_err(|_| corrupt())
}

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    pub(super) async fn validate_upload_records(
        &self,
        scope: Scope<'_>,
        job: Job,
    ) -> Result<UploadStatus, AppError> {
        let catalog_phase = match job.phase.as_str() {
            "catalog" => true,
            "records" => false,
            _ => return Err(corrupt()),
        };
        let mut args = sql::scope_args(scope);
        args.extend([
            Param::Int(job.checkpoint as i64),
            Param::Int(i64::from(catalog_phase)),
            Param::Int(job.cursor),
        ]);
        let rows = self.upload_rows(Stmt::new(NEXT_RECORDS, args)).await?;
        if rows.is_empty() {
            let mutation = if catalog_phase {
                sql::FINISH_CATALOG
            } else {
                sql::FINISH_RECORDS
            };
            return self
                .upload_change(scope, &job, sql::update(scope, &job, mutation))
                .await;
        }

        let mut last = job.cursor;
        let mut checked = Vec::with_capacity(rows.len());
        for row in rows {
            let row: SemanticRow = decode(&row)?;
            last = row.ordinal;
            let parent = row
                .parent
                .map(|value| UploadRecord::from_storage(row.section, row.index, None, value));
            let context = row
                .category
                .zip(row.intent)
                .zip(row.mode)
                .map(|((category, intent), mode)| (ContextKey { category, intent }, mode));
            let catalog = Catalog {
                card: row.card,
                status: row.status,
                context,
            };
            let record =
                UploadRecord::from_storage(row.section, row.index, row.text_index, row.value);
            match record.validate(parent.as_ref(), &catalog) {
                Ok(record) => checked.push(record),
                Err(diagnostic) => return self.fail_upload(scope, &job, diagnostic).await,
            }
        }

        // The primary key checks identity uniqueness in the guarded write.
        // Only a rejected page needs a second read to locate a duplicate.
        let stmts = semantic_step(scope, &job, last, &checked)?;
        if let Some(updated) = self.write_upload_batch(scope, stmts).await? {
            return updated.status();
        }
        let current = self.upload_job(scope).await?;
        if current.checkpoint != job.checkpoint || current.state != job.state {
            return current.status();
        }
        let names = checked
            .iter()
            .map(|row| row.record.as_str())
            .collect::<Vec<_>>();
        let mut existing: BTreeSet<String> = self
            .upload_rows(Stmt::new(
                EXISTING_RECORDS,
                vec![sql::text(scope.id), json_arg(names)?],
            ))
            .await?
            .iter()
            .map(|row| decode(row))
            .collect::<Result<_, _>>()?;
        for record in &checked {
            if !existing.insert(record.record.clone()) {
                return self
                    .fail_upload(scope, &job, record.duplicate_diagnostic())
                    .await;
            }
        }

        Err(current.conflict("Upload or release changed during the request."))
    }
}

fn semantic_step(
    scope: Scope<'_>,
    job: &Job,
    cursor: i64,
    checked: &[ValidatedRecord],
) -> Result<Vec<Stmt>, AppError> {
    let identities = checked
        .iter()
        .map(|row| Identity {
            record: &row.record,
            mode: match row.catalog_entry {
                Some(CatalogEntry::Context(_, mode)) => Some(mode),
                _ => None,
            },
        })
        .collect::<Vec<_>>();
    let fields = checked
        .iter()
        .flat_map(|row| {
            row.fields()
                .map(|(key, digest)| (key.record.as_str(), key.field.as_str(), hex::encode(digest)))
        })
        .collect::<Vec<_>>();
    let mut changes = vec![Stmt::new(
        INSERT_IDENTITIES,
        vec![sql::text(scope.id), json_arg(identities)?],
    )];
    if !fields.is_empty() {
        changes.push(Stmt::new(
            INSERT_FIELDS,
            vec![sql::text(scope.id), json_arg(fields)?],
        ));
    }
    changes.push(Stmt::new(
        UPDATE_CURSOR,
        vec![sql::text(scope.id), Param::Int(cursor)],
    ));
    Ok(sql::guarded(scope, job, changes))
}
