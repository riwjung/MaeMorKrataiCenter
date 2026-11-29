//! Master-data rows, read SQL and row parsers shared by the `client` and `admin` Workers
//! (D16). The crate has no `worker` dependency and no `#[event]` export, so both Workers
//! link it, and it compiles for the host and for wasm32.

pub mod order;
pub mod parse;
pub mod rows;
pub mod sql;
