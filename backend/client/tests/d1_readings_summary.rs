use backend_client::readings::summary::ledger_sql as sql;
use d1_local::D1Local;

const DAY: i64 = 20_000;

fn bind(statement: &str, parameters: &[String]) -> String {
    let mut rendered = String::new();
    let mut rest = statement;
    while let Some((before, parameter)) = rest.split_once('?') {
        rendered.push_str(before);
        let digits = parameter.bytes().take_while(u8::is_ascii_digit).count();
        let position = parameter[..digits].parse::<usize>().unwrap();
        rendered.push_str(&parameters[position - 1]);
        rest = &parameter[digits..];
    }
    rendered.push_str(rest);
    rendered
}

fn id(n: u32) -> String {
    format!("{n:0>22}")
}

fn at(statement: String, seconds: i64) -> String {
    statement.replace("unixepoch('now')", &(DAY * 86_400 + seconds).to_string())
}

fn reserve(reading: &str, neurons: u32, seconds: i64) -> String {
    at(
        bind(
            sql::RESERVE_SUMMARY,
            &[format!("'{reading}'"), neurons.to_string()],
        ),
        seconds,
    )
}

fn settle(reading: &str, day: i64, neurons: u32) -> String {
    bind(
        sql::SETTLE_SUMMARY,
        &[format!("'{reading}'"), day.to_string(), neurons.to_string()],
    )
}

/// Insert readings that expire well after the test clock, on a minimal published release.
fn readings(db: &D1Local, count: u32) {
    let mut statements = String::from(
        "INSERT INTO knowledge_releases VALUES ('r','published',2,3,1,zeroblob(32)); INSERT INTO knowledge_chunks VALUES ('r',0,x'00');",
    );
    for n in 1..=count {
        statements.push_str(&format!(
            "INSERT INTO reading_sessions VALUES('{0}','{0}','{1}','r','{{}}','{{}}',NULL,{2},{3});",
            id(n),
            "v".repeat(43),
            DAY * 86_400,
            DAY * 86_400 + 2_592_000,
        ));
    }
    db.exec(&statements).unwrap();
}

#[test]
#[ignore = "requires the installed Wrangler and isolated local D1"]
fn one_attempt_per_reading_within_the_daily_cap() {
    let db = D1Local::migrated("summary_ledger");
    readings(&db, 14);

    // The same reading reserves once, however often it is asked.
    db.exec(&reserve(&id(1), 120, 3_600)).unwrap();
    db.exec(&reserve(&id(1), 120, 3_601)).unwrap();
    db.exec(&reserve(&id(1), 1, 86_000)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 1);

    // Unknown or expired readings never reserve.
    db.exec(&reserve(&id(99), 120, 3_600)).unwrap();
    db.exec(&reserve(&id(2), 120, 2_592_000 + 1)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 1);

    // 12 × 120 = 1,440 fits the 1,500 cap; the 13th does not.
    for n in 2..=13 {
        db.exec(&reserve(&id(n), 120, 3_600)).unwrap();
    }
    assert_eq!(db.count("reading_summary_reservation"), 12);

    // Settling the real charge frees room for another reading the same day.
    db.exec(&settle(&id(1), DAY, 57)).unwrap();
    db.exec(&settle(&id(1), DAY, 10)).unwrap(); // already settled: unchanged
    db.exec(&settle(&id(2), DAY + 1, 10)).unwrap(); // wrong day: unchanged
    db.exec(&settle(&id(3), DAY, 121)).unwrap(); // above the hold: unchanged
    let rows = db.query(&format!(
        "SELECT reading_id, neurons, settled FROM reading_summary_reservation WHERE reading_id IN ('{}','{}','{}') ORDER BY reading_id",
        id(1), id(2), id(3)
    ));
    assert_eq!(rows[0]["neurons"], 57);
    assert_eq!(rows[0]["settled"], 1);
    assert_eq!(rows[1]["settled"], 0);
    assert_eq!(rows[2]["neurons"], 120);
    db.exec(&reserve(&id(13), 120, 3_600)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 13);

    // Deleting a reading removes its row with it.
    db.exec(&format!(
        "DELETE FROM reading_sessions WHERE reading_id = '{}'",
        id(14)
    ))
    .unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 13);
    db.exec(&format!(
        "DELETE FROM reading_sessions WHERE reading_id = '{}'",
        id(13)
    ))
    .unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 12);

    // Bounds and constraints.
    db.exec(&reserve(&id(14), 0, 3_600)).unwrap();
    db.exec(&reserve(&id(14), 1_501, 3_600)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 12);
    db.assert_rejected(
        &format!(
            "INSERT INTO reading_summary_reservation VALUES('{}', {DAY}, 0, 0)",
            id(14)
        ),
        "CHECK",
    );
}

#[test]
#[ignore = "requires the installed Wrangler and isolated local D1"]
fn yesterdays_pending_holds_count_for_five_minutes() {
    let db = D1Local::migrated("summary_rollover");
    readings(&db, 3);
    db.exec(&format!(
        "INSERT INTO reading_summary_reservation VALUES('{}', {}, 1400, 0);",
        id(1),
        DAY - 1
    ))
    .unwrap();
    db.exec(&reserve(&id(2), 120, 299)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 1);
    db.exec(&reserve(&id(2), 120, 300)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 2);
    // Settled rows from yesterday never count today.
    db.exec(&format!(
        "UPDATE reading_summary_reservation SET settled = 1 WHERE reading_id = '{}'",
        id(1)
    ))
    .unwrap();
    db.exec(&reserve(&id(3), 1_380, 10)).unwrap();
    assert_eq!(db.count("reading_summary_reservation"), 3);
}
