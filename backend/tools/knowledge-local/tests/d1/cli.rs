use super::{minimal, State};
use serde_json::json;
use std::path::Path;
use std::process::{Command, Output};

fn cli(args: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_knowledge-local"))
        .args(args)
        .output()
        .unwrap()
}

fn import(input: &Path, state: &Path) -> Output {
    cli(&[
        "import".into(),
        format!("--input={}", input.display()),
        format!("--state-dir={}", state.display()),
    ])
}

fn failed_with(output: &Output, message: &str) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!("knowledge-local: {message}\n")
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn import_and_preview_messages_are_unchanged() {
    let state = State::new();
    let input = state.0.join("release.json");

    std::fs::write(
        &input,
        br#"{"schema_version":1,"release_id":"cli","cards":[{"card_key":"k"},{"card_key":"k"}]}"#,
    )
    .unwrap();
    let invalid = import(&input, &state.0);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    let stderr = String::from_utf8(invalid.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert!(lines.len() >= 2, "{stderr}");
    assert_eq!(
        lines.last(),
        Some(&"knowledge-local: invalid release knowledge")
    );

    std::fs::write(&input, minimal("cli").to_string()).unwrap();
    let first = import(&input, &state.0);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, b"loaded\n");
    assert!(first.stderr.is_empty());

    let replay = import(&input, &state.0);
    assert!(replay.status.success());
    assert_eq!(replay.stdout, b"already loaded\n");
    assert!(replay.stderr.is_empty());

    let mut changed = minimal("cli");
    changed["cards"][0]["display_name"] = json!("Changed card");
    std::fs::write(&input, changed.to_string()).unwrap();
    failed_with(
        &import(&input, &state.0),
        "release ID conflict; use a new ID",
    );

    let preview = cli(&[
        "preview".into(),
        "--release=absent".into(),
        "--category=work".into(),
        "--intent=outcome".into(),
        "--past=the-fool".into(),
        "--present=the-fool".into(),
        "--future=the-fool".into(),
        format!("--state-dir={}", state.0.display()),
    ]);
    failed_with(&preview, "release not found");
}

#[test]
fn state_directory_inside_the_checkout_is_refused() {
    let state = State::new();
    let input = state.0.join("release.json");
    std::fs::write(&input, minimal("cli").to_string()).unwrap();
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR"));
    failed_with(
        &import(&input, checkout),
        "state directory must be private and outside the checkout",
    );
}
