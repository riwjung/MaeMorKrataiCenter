use d1_local::{backend_dir, D1Local};

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn upgrade_0004_preserves_0003_and_has_no_default_authority() {
    let db = D1Local::fresh("reading_store_upgrade");
    for file in [
        "0001_init_auth.sql",
        "0002_master_data.sql",
        "0003_reading_knowledge.sql",
    ] {
        db.exec_file(&backend_dir().join("migrations").join(file))
            .unwrap();
    }
    db.exec("INSERT INTO knowledge_releases VALUES ('existing','published',2,3,1,zeroblob(32)); INSERT INTO knowledge_chunks VALUES ('existing',0,x'00'); INSERT INTO knowledge_active VALUES (1,'existing',9);").unwrap();
    let tables = ["knowledge_releases", "knowledge_chunks", "knowledge_active"];
    let before = db.snapshot(&tables);
    db.exec_file(&backend_dir().join("migrations/0004_customer_readings.sql"))
        .unwrap();
    assert_eq!(db.snapshot(&tables), before);
    assert_eq!(db.count("reading_policy_versions"), 0);
    assert_eq!(db.count("reading_policy_activations"), 0);
    assert_eq!(db.count("reading_clearances"), 0);
    assert_eq!(db.count("reading_sessions"), 0);
    assert_eq!(db.count("reading_traces"), 0);
    assert_eq!(db.count("reading_stage_parts"), 0);
}

#[path = "d1_readings_store/atomic.rs"]
mod atomic;
#[path = "d1_readings_store/expansion.rs"]
mod expansion;
#[path = "d1_readings_store/policy.rs"]
mod policy;
#[path = "d1_readings_store/release.rs"]
mod release;
#[path = "d1_readings_store/screening.rs"]
mod screening;
#[path = "d1_readings_store/support.rs"]
mod support;
