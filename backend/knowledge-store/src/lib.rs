//! Release-store rules shared by the admin Worker and `knowledge-local`: statement planning,
//! row decoding and the write guards. No I/O; callers execute the statements.

pub mod audit;
pub mod error;
pub mod guard;
pub mod hex;
pub mod publish;
pub mod read;
pub mod release;
pub mod review;
pub mod stmt;
pub mod upload_checkpoint;
pub mod upload_parts;
pub mod upload_promotion;
pub mod upload_validation;
pub mod write;

pub use audit::{Audit, AuditActor};
pub use error::StoreError;
pub use guard::{check, check_active};
pub use publish::{plan_publish, plan_rollback, switched_active};
pub use read::{
    active_stmt, assemble_payload, chunks_stmt, decode_release, evidence_stmt, header_stmt,
    list_stmt, parse_active, parse_evidence, parse_header, parse_list, ChunkReader,
};
pub use release::{
    Active, Header, ReleaseState, ReleaseSummary, CHUNK_BYTES, CHUNK_PAGE_PARTS, MAX_RELEASE_BYTES,
    MAX_SAFE_INTEGER,
};
pub use review::{
    plan_confirm, plan_delete, plan_transition, resolve_selection, valid_label, Confirmation,
};
pub use stmt::{Param, Stmt};
pub use write::{evidence_inserts, plan_upload, validate_upload};
