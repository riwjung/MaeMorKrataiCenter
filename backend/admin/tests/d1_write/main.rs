//! Admin master-data SQL on a real local D1 (SQLite through `npx wrangler`, `tools/d1-local`).
//! Every test is ignored in `cargo test`; run them with `make test-d1-write`. One binary;
//! each plan owns one module (p1 `engine`, p2 `taxonomy`, p3 `cards`, p4 `daily`).

mod cards;
mod daily;
mod engine;
mod support;
mod taxonomy;
