//! D1 SQL tests for the taxonomy writes (SPEC-002b p2). Each test runs the production statement
//! builders on a seeded local D1 through `support::run_stmts`.

mod categories;
mod cross_cutting;
mod positions;
mod situations;
mod suggestions;

use backend_admin::master_data::write::WriteCtx;

pub fn ctx() -> WriteCtx {
    WriteCtx {
        actor_user_id: "u-admin".to_string(),
        request_id: "req-test".to_string(),
        now_secs: 1_700_000_000,
        today: "2023-11-14".to_string(),
    }
}
