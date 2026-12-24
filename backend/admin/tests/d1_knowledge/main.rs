//! The admin knowledge release store on a real local D1 (SQLite through `npx wrangler`,
//! `tools/d1-local`). Every test is ignored in `cargo test`; run them with
//! `make test-d1-knowledge-admin`. Statements are the shared crate's bound statements,
//! rendered to literals by `Stmt::to_literal_sql` and run as one script per batch, which
//! rolls back on the first failing statement like a D1 batch. The bound path (blobs as
//! `Uint8Array`) is covered by the task 02 spike record and the local smoke run of p4.

mod acceptance;
mod activation;
mod fixtures;
mod parity;
mod reads;
mod spike;
mod support;
mod upload_http;
mod upload_jobs;
mod upload_parts;
mod upload_promotion;
mod writes;
