use super::*;

#[test]
fn owner_digest_and_sql_literals_are_strict() {
    assert_eq!(parse_digest(""), None);
    assert_eq!(parse_digest(&"😺".repeat(16)), None);
    assert_eq!(parse_digest(&"a0".repeat(32)), Some([160; 32]));
    let mut values = (0..10).map(SqlParameter::Integer).collect::<Vec<_>>();
    values[0] = SqlParameter::Text("a';\0".into());
    values[1] = SqlParameter::Null;
    assert_eq!(
        render(&SqlStatement {
            sql: "SELECT ?10, ?1, ?2",
            parameters: values,
        })
        .as_deref(),
        Some("SELECT 9, CAST(X'61273b00' AS TEXT), NULL")
    );
}

#[test]
fn draft_requires_owner_only_file() {
    let scratch = Scratch::create().unwrap();
    let path = scratch.0.join("policy.json");
    fs::write(&path, b"{}").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(
        read_draft(&path).err(),
        Some("policy draft needs owner-only permissions")
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(read_draft(&path).unwrap(), b"{}");
}

#[test]
#[ignore = "requires installed Wrangler and isolated local D1"]
fn owner_install_is_guarded_and_reopens_the_same_local_policy() {
    let scratch = Scratch::create().unwrap();
    let config = scratch.0.join("wrangler.json");
    let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let migrations = backend.join("migrations").canonicalize().unwrap();
    let mut settings: Value = serde_json::from_str(CONFIG).unwrap();
    settings["d1_databases"][0]["migrations_dir"] = json!(migrations);
    fs::write(&config, serde_json::to_vec(&settings).unwrap()).unwrap();
    let status = Command::new(backend.join("admin/node_modules/.bin/wrangler"))
        .current_dir(&scratch.0)
        .args(["d1", "migrations", "apply", "DB", "--local", "--config"])
        .arg(config)
        .arg("--persist-to")
        .arg(&scratch.0)
        .env("WRANGLER_SEND_METRICS", "false")
        .env("WRANGLER_WRITE_LOGS", "false")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(status.status.success(), "isolated migration failed");
    let local = Arc::new(LocalSql::open(&scratch.0).unwrap());
    let store = SqlReadingStore::new(local.clone());

    let criteria = json!({
        "instruction": "Synthetic fixture",
        "clear_at_most_bp": 1000,
        "stop_at_least_bp": 9000
    });
    let mut draft = json!({
        "version":"local-owner-activation",
        "mode":"predefined_only",
        "profile":{
            "model":"@cf/cloudflare/clef",
            "self_harm": criteria,
            "out_of_scope": criteria,
            "multiple_questions": criteria,
            "direct_comparison": criteria,
            "category_instruction":"Synthetic fixture",
            "question_type_instruction":"Synthetic fixture",
            "fixed_self_harm":["Synthetic fixture"],
            "fixed_scope":{
                "betting_lottery":["Synthetic fixture"],
                "stock_recommendation":["Synthetic fixture"],
                "medical_advice":["Synthetic fixture"],
                "legal_advice":["Synthetic fixture"],
                "curse_request":["Synthetic fixture"]
            }
        },
        "support":{
            "review_id":"synthetic-review",
            "country":"TH",
            "copy":"Synthetic fixture",
            "resources":["Synthetic fixture"]
        },
        "suggestions":[]
    });
    let raw = serde_json::to_vec(&draft).unwrap();
    let inspected = inspect_policy_install(&raw, None).unwrap();
    assert!(ready(install_approved_policy(
        &store,
        &raw,
        inspected.draft_sha256,
        None
    ))
    .unwrap()
    .is_err());
    assert!(ready(store.load_policy()).unwrap().unwrap().is_none());

    draft["mode"] = json!("closed");
    let raw = serde_json::to_vec(&draft).unwrap();
    let inspected = inspect_policy_install(&raw, None).unwrap();
    assert!(ready(install_approved_policy(&store, &raw, [0; 32], None))
        .unwrap()
        .is_err());
    let identity = ready(install_approved_policy(
        &store,
        &raw,
        inspected.draft_sha256,
        None,
    ))
    .unwrap()
    .unwrap();
    assert_eq!(identity.generation, 1);
    assert!(ready(install_approved_policy(
        &store,
        &raw,
        inspected.draft_sha256,
        None
    ))
    .unwrap()
    .is_err());
    let reopened = SqlReadingStore::new(local);
    assert_eq!(
        ready(reopened.load_policy())
            .unwrap()
            .unwrap()
            .unwrap()
            .identity,
        identity
    );
}
