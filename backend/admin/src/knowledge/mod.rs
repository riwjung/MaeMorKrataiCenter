//! Knowledge release admin (SPEC-003c): the store ports, their values, the rules shared by
//! every adapter and the SQL-port release store. Release logic lives in the shared crate
//! `backend_knowledge_store`; this module only orchestrates reads, plans and batches.

pub mod cursor;
pub mod dto;
pub mod http_error;
pub mod model;
pub mod quota;
pub mod reading_model;
pub mod reading_routes;
pub mod reading_sql;
pub mod release_routes;
pub mod rules;
pub mod sql;
pub mod sql_store;
pub mod store;
pub mod upload_api;
pub mod upload_routes;

#[cfg(test)]
pub mod test_support;
