use super::{fixtures::launch, State};
use serde_json::json;
use std::process::Command;

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn explicit_local_preview_keeps_baseline_if_expansion_text_is_missing() {
    let state = State::new();
    let mut source = launch("preview");
    let rows = source["base_rows"].as_array_mut().unwrap();
    let missing = rows
        .iter_mut()
        .find(|row| row["category"] == "work" && row["card_key"] == "the-emperor")
        .unwrap();
    missing["texts"][0]["meaning"] = json!(null);
    let path = state.0.join("draft.json");
    std::fs::write(&path, source.to_string()).unwrap();
    let import = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_knowledge-local"))
            .args(["import"])
            .arg(format!("--input={}", path.display()))
            .arg(format!("--state-dir={}", state.0.display()))
            .args(extra)
            .output()
            .unwrap()
    };
    let invalid = import(&["--remote=true"]);
    assert!(!invalid.status.success());
    let first = import(&[]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, b"loaded\n");
    let replay = import(&[]);
    assert!(replay.status.success());
    assert_eq!(replay.stdout, b"already loaded\n");
    let store = state.open();
    assert!(store.active().unwrap().release_id.is_none());
    let output = Command::new(env!("CARGO_BIN_EXE_knowledge-local"))
        .args([
            "preview",
            "--release=preview",
            "--category=work",
            "--intent=outcome",
            "--past=the-fool",
            "--present=the-magician",
            "--future=the-high-priestess",
            "--expansion=the-emperor",
        ])
        .arg(format!("--state-dir={}", state.0.display()))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        [
            "Synthetic card — M",
            "Synthetic card — M",
            "Synthetic card — M",
            "ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม"
        ]
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Missing base_rows/the-emperor/work/texts/default meaning"));
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn preview_escapes_controls_in_baseline_verdict_and_advice() {
    let state = State::new();
    let mut source = launch("console");
    let rows = source["base_rows"].as_array_mut().unwrap();
    let past = rows
        .iter_mut()
        .find(|row| row["category"] == "work" && row["card_key"] == "the-fool")
        .unwrap();
    past["texts"][0]["meaning"] = json!("คำอ่าน\tในอดีต");
    let expansion = rows
        .iter_mut()
        .find(|row| row["category"] == "work" && row["card_key"] == "the-emperor")
        .unwrap();
    expansion["texts"][0]["meaning"] = json!("ไพ่ใบที่สี่\rต่อ");
    expansion["texts"][0]["advice"] = json!("คำแนะนำ\u{85}ต่อ");
    for verdict in source["verdicts"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|v| v["category"] == "work")
    {
        verdict["text"] = json!("ผลสรุป\u{7f}");
    }
    let store = state.load(&source);
    let key = "console".parse().unwrap();
    let before = store.load(&key).unwrap().snapshot.canonical_json();
    let baseline = concat!(
        "Synthetic card — คำอ่าน\\u{9}ในอดีต\n",
        "Synthetic card — M\n",
        "Synthetic card — M\n",
        "Synthetic card — ไพ่ใบที่สี่\\u{d}ต่อ\n",
    );
    for (intent, ending) in [
        ("outcome", "ผลสรุป\\u{7f}\nคำแนะนำ\\u{85}ต่อ\n"),
        ("direction", "[future] คำแนะนำ\\u{85}ต่อ\n"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_knowledge-local"))
            .args([
                "preview",
                "--release=console",
                "--category=work",
                "--past=the-fool",
                "--present=the-magician",
                "--future=the-high-priestess",
                "--expansion=the-emperor",
            ])
            .arg(format!("--intent={intent}"))
            .arg(format!("--state-dir={}", state.0.display()))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, format!("{baseline}{ending}").as_bytes());
        assert!(output.stderr.is_empty());
    }
    assert_eq!(store.load(&key).unwrap().snapshot.canonical_json(), before);
}
