use backend_client::readings::intake::admission_sql as sql;
use d1_local::D1Local;
use uuid::Uuid;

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

fn ip_statement(key: &str) -> String {
    assert_eq!(key.len(), 64);
    assert!(key.bytes().all(|byte| byte.is_ascii_hexdigit()));
    bind(sql::ADMIT_IP, &[format!("'{key}'")])
}

fn reserve_statement(id: Uuid, units: u32) -> String {
    bind(sql::RESERVE_CLEF, &[format!("'{id}'"), units.to_string()])
}

fn settle_statement(id: Uuid, day: i64, units: u32) -> String {
    bind(
        sql::SETTLE_CLEF,
        &[format!("'{id}'"), day.to_string(), units.to_string()],
    )
}

#[test]
#[ignore = "requires the installed Wrangler and isolated local D1"]
fn enforces_last_slots_and_holds_unknown_cost_at_midnight() {
    let db = D1Local::migrated("customer_admission");
    let key = "1".repeat(64);
    let insert_ip = ip_statement(&key);
    db.exec(&format!("{};", insert_ip.trim()).repeat(14))
        .unwrap();

    db.exec(&insert_ip).unwrap();
    db.exec(&insert_ip).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 15);
    db.exec(&insert_ip).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 15);

    let exact = ip_statement(&"2".repeat(64)).replace("unixepoch('subsec') * 1000", "1000000");
    db.exec(&format!("{};", exact.trim()).repeat(15)).unwrap();
    db.exec(&exact.replace("1000000", "1599999")).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 30);
    db.exec(&exact.replace("1000000", "1600000")).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 31);
    db.exec(sql::PURGE_IP).unwrap();
    assert_eq!(db.count("reading_ip_admission"), 15);

    let first_id = Uuid::new_v4();
    let second_id = Uuid::new_v4();
    let first = reserve_statement(first_id, 5000);
    let second = reserve_statement(second_id, 5000);
    db.exec(&first).unwrap();
    db.exec(&second).unwrap();
    let rows = db.query("SELECT reservation_id, utc_day FROM reading_clef_reservation");
    assert_eq!(rows.len(), 1);
    let winner = rows[0]["reservation_id"].as_str().unwrap().parse().unwrap();
    let day = rows[0]["utc_day"].as_i64().unwrap();

    db.exec("UPDATE reading_clef_reservation SET utc_day = utc_day - 1")
        .unwrap();
    let blocked = reserve_statement(Uuid::new_v4(), 4000);
    db.exec(&blocked).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 1);
    db.exec(sql::PURGE_SETTLED_CLEF).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 1);
    db.exec(&settle_statement(winner, day + 1, 20)).unwrap();
    assert_eq!(
        db.query("SELECT settled FROM reading_clef_reservation")[0]["settled"],
        0
    );
    db.exec(&settle_statement(winner, day, 20)).unwrap();
    db.exec(&settle_statement(winner, day, 0)).unwrap();
    assert_eq!(
        db.query("SELECT neurons FROM reading_clef_reservation")[0]["neurons"],
        20
    );
    db.exec(&blocked).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 2);

    let exhausted = reserve_statement(Uuid::new_v4(), 3981);
    db.exec(&exhausted).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 2);
    db.exec("UPDATE reading_clef_reservation SET utc_day = utc_day - 1")
        .unwrap();
    db.exec(&exhausted).unwrap();
    assert_eq!(db.count("reading_clef_reservation"), 3);
}
