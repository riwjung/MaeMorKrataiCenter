---
model: sonnet
effort: medium
reason: "Protect console output while preserving release text and evidence."
---

# Encode terminal controls in local preview

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Commands run from `backend/`. This task uses [the patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Use the built CLI and the existing synthetic launch fixture on isolated local D1. Task 02 supplies the installed toolchain.

## Tests

````diff
--- a/backend/tools/knowledge-local/tests/d1/preview.rs
+++ b/backend/tools/knowledge-local/tests/d1/preview.rs
@@ -70,3 +70,66 @@
     let stderr = String::from_utf8(output.stderr).unwrap();
     assert!(stderr.contains("Missing base_rows/the-emperor/work/texts/default meaning"));
 }
+
+#[test]
+#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
+fn preview_escapes_controls_in_baseline_verdict_and_advice() {
+    let state = State::new();
+    let mut source = launch("console");
+    let rows = source["base_rows"].as_array_mut().unwrap();
+    let past = rows
+        .iter_mut()
+        .find(|row| row["category"] == "work" && row["card_key"] == "the-fool")
+        .unwrap();
+    past["texts"][0]["meaning"] = json!("คำอ่าน\tในอดีต");
+    let expansion = rows
+        .iter_mut()
+        .find(|row| row["category"] == "work" && row["card_key"] == "the-emperor")
+        .unwrap();
+    expansion["texts"][0]["meaning"] = json!("ไพ่ใบที่สี่\rต่อ");
+    expansion["texts"][0]["advice"] = json!("คำแนะนำ\u{85}ต่อ");
+    for verdict in source["verdicts"]
+        .as_array_mut()
+        .unwrap()
+        .iter_mut()
+        .filter(|v| v["category"] == "work")
+    {
+        verdict["text"] = json!("ผลสรุป\u{7f}");
+    }
+    let store = state.load(&source);
+    let key = "console".parse().unwrap();
+    let before = store.load(&key).unwrap().snapshot.canonical_json();
+    let baseline = concat!(
+        "Synthetic card — คำอ่าน\\u{9}ในอดีต\n",
+        "Synthetic card — M\n",
+        "Synthetic card — M\n",
+        "Synthetic card — ไพ่ใบที่สี่\\u{d}ต่อ\n",
+    );
+    for (intent, ending) in [
+        ("outcome", "ผลสรุป\\u{7f}\nคำแนะนำ\\u{85}ต่อ\n"),
+        ("direction", "[future] คำแนะนำ\\u{85}ต่อ\n"),
+    ] {
+        let output = Command::new(env!("CARGO_BIN_EXE_knowledge-local"))
+            .args([
+                "preview",
+                "--release=console",
+                "--category=work",
+                "--past=the-fool",
+                "--present=the-magician",
+                "--future=the-high-priestess",
+                "--expansion=the-emperor",
+            ])
+            .arg(format!("--intent={intent}"))
+            .arg(format!("--state-dir={}", state.0.display()))
+            .output()
+            .unwrap();
+        assert!(
+            output.status.success(),
+            "{}",
+            String::from_utf8_lossy(&output.stderr)
+        );
+        assert_eq!(output.stdout, format!("{baseline}{ending}").as_bytes());
+        assert!(output.stderr.is_empty());
+    }
+    assert_eq!(store.load(&key).unwrap().snapshot.canonical_json(), before);
+}
````

## Red

```sh
cargo test --locked -p knowledge-local --test d1 -- preview::preview_escapes_controls_in_baseline_verdict_and_advice --exact --ignored --test-threads=1
```

The assertion on stdout fails because the CLI emits the original formatting controls.

## Implementation

Only the CLI output boundary changes. Convert each control scalar to Rust's visible Unicode escape and preserve all other scalars. The CLI writes its own newline after each result block.

````diff
--- a/backend/tools/knowledge-local/src/main.rs
+++ b/backend/tools/knowledge-local/src/main.rs
@@ -111,7 +111,16 @@
     lines: impl IntoIterator<Item = impl AsRef<str>>,
 ) -> Result<(), String> {
     for line in lines {
-        writeln!(output, "{}", line.as_ref()).map_err(|_| OUTPUT_ERROR.to_owned())?;
+        let line = line.as_ref();
+        let mut printable = String::with_capacity(line.len());
+        for ch in line.chars() {
+            if ch.is_control() {
+                printable.extend(ch.escape_unicode());
+            } else {
+                printable.push(ch);
+            }
+        }
+        writeln!(output, "{printable}").map_err(|_| OUTPUT_ERROR.to_owned())?;
     }
     Ok(())
 }
````

## Green

```sh
cargo test --locked -p knowledge-local --test d1 -- preview:: --ignored --test-threads=1
cargo fmt --all --check
cargo clippy --locked -p knowledge-local --all-targets -- -D warnings
```

Both preview tests pass. The stdout assertions cover Thai text, escaped control characters, a verdict and an advice target. The preexisting incomplete-draft test still checks its unavailable message and diagnostics.
