---
model: sonnet
effort: medium
reason: "Connects the Engine A output to the local CLI and adds locked verification gates."
---

# Expose local import and preview commands

Read [00_OVERVIEW.md](00_OVERVIEW.md). Commands run from `backend/` unless specified.

## Harness

Write `tools/knowledge-local/src/main.rs`.

````rust
use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

fn run(
    _args: impl IntoIterator<Item = OsString>,
    _stdout: &mut impl Write,
    _stderr: &mut impl Write,
) -> Result<(), String> {
    Err("preview implementation pending".into())
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match run(env::args_os().skip(1), &mut stdout, &mut stderr) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(stderr, "knowledge-local: {error}");
            ExitCode::FAILURE
        }
    }
}
````


## Tests

Replace `tools/knowledge-local/tests/d1/main.rs`.

````rust
mod fixtures;
mod import;
mod preview;
mod workflow;

use knowledge_local::{ImportOutcome, Store};
use serde_json::{json, Value};
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_PATH: AtomicUsize = AtomicUsize::new(0);

struct State(PathBuf);

impl State {
    fn new() -> Self {
        let serial = NEXT_PATH.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mmk-knowledge-test-{}-{nanos}-{serial}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> Store {
        Store::open(&self.0).unwrap()
    }

    fn load(&self, release: &Value) -> Store {
        let store = self.open();
        assert_eq!(
            store.import(&release.to_string().into_bytes()).unwrap(),
            ImportOutcome::Loaded
        );
        store
    }
}

impl Drop for State {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn minimal(id: &str) -> Value {
    json!({
        "schema_version": 1,
        "release_id": id,
        "cards": [{"card_key":"fixture","display_name":"Synthetic card"}],
        "base_rows": [{"card_key":"fixture","category":"work","score":5}]
    })
}
````


Write `tools/knowledge-local/tests/d1/preview.rs`.

````rust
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
````


## Red

Run `cargo test --locked -p knowledge-local --test d1 -- preview --ignored --test-threads=1`. The CLI stub returns a failure exit code and the preview assertion fails.

## Implementation

Write `tools/knowledge-local/src/main.rs`.

````rust
use backend_engine_a::evaluation::{
    baseline, expand, Baseline, BaselineOutcome, Conclusion, FollowUpOutcome, UNAVAILABLE_ANSWER,
};
use backend_engine_a::knowledge::{CardKey, ContextKey, Diagnostic, ReadingContext, ReleaseId};
use knowledge_local::{ImportOutcome, Store, StoreError, MAX_INPUT_BYTES};
use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: knowledge-local import --input=<path> --state-dir=<path>\n       knowledge-local preview --release=<id> --category=<key> --intent=<key> --past=<card> --present=<card> --future=<card> [--status=<key>] [--expansion=<card>] --state-dir=<path>";
const OUTPUT_ERROR: &str = "could not write output";

enum Operation {
    Import(PathBuf),
    Preview {
        release: ReleaseId,
        context: ReadingContext,
        cards: [CardKey; 3],
        expansion: Option<CardKey>,
    },
}

fn options(args: impl IntoIterator<Item = OsString>) -> Result<(Operation, PathBuf), &'static str> {
    let mut args = args.into_iter();
    let verb = args.next().ok_or(USAGE)?;
    let mut flags = BTreeMap::new();
    for arg in args {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let bytes = arg.into_vec();
        let separator = bytes.iter().position(|&byte| byte == b'=').ok_or(USAGE)?;
        let name = std::str::from_utf8(&bytes[..separator]).map_err(|_| USAGE)?;
        let name = name.strip_prefix("--").ok_or(USAGE)?;
        let value = &bytes[separator + 1..];
        if value.is_empty()
            || flags
                .insert(name.to_owned(), OsStr::from_bytes(value).to_owned())
                .is_some()
        {
            return Err(USAGE);
        }
    }
    let state = PathBuf::from(flags.remove("state-dir").ok_or(USAGE)?);
    let result = match verb.to_str() {
        Some("import") => Operation::Import(PathBuf::from(flags.remove("input").ok_or(USAGE)?)),
        Some("preview") => Operation::Preview {
            release: checked(&mut flags, "release")?,
            context: ReadingContext {
                key: ContextKey {
                    category: checked(&mut flags, "category")?,
                    intent: checked(&mut flags, "intent")?,
                },
                status: optional(&mut flags, "status")?,
            },
            cards: [
                checked(&mut flags, "past")?,
                checked(&mut flags, "present")?,
                checked(&mut flags, "future")?,
            ],
            expansion: optional(&mut flags, "expansion")?,
        },
        _ => return Err(USAGE),
    };
    if !flags.is_empty() {
        return Err(USAGE);
    }
    Ok((result, state))
}

fn optional<T: std::str::FromStr>(
    flags: &mut BTreeMap<String, OsString>,
    key: &str,
) -> Result<Option<T>, &'static str> {
    flags
        .remove(key)
        .map(|value| value.to_str().ok_or(USAGE)?.parse().map_err(|_| USAGE))
        .transpose()
}

fn checked<T: std::str::FromStr>(
    flags: &mut BTreeMap<String, OsString>,
    key: &str,
) -> Result<T, &'static str> {
    optional(flags, key)?.ok_or(USAGE)
}

fn read_input(path: &Path) -> Result<Vec<u8>, &'static str> {
    let file = File::open(path).map_err(|_| "could not read input")?;
    if !file
        .metadata()
        .map_err(|_| "could not read input")?
        .is_file()
    {
        return Err("input must be a regular file");
    }
    let mut bytes = Vec::new();
    file.take(MAX_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read input")?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err("InvalidValue $ input_size");
    }
    Ok(bytes)
}

fn print_lines(
    output: &mut impl Write,
    lines: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<(), String> {
    for line in lines {
        writeln!(output, "{}", line.as_ref()).map_err(|_| OUTPUT_ERROR.to_owned())?;
    }
    Ok(())
}

fn print_baseline(output: &mut impl Write, value: &Baseline) -> Result<(), String> {
    print_lines(
        output,
        value.readings.iter().map(|reading| reading.text.as_str()),
    )
}

fn diagnostic_token(value: &str) -> String {
    value
        .chars()
        .take(256)
        .flat_map(char::escape_default)
        .collect()
}

fn print_diagnostics(error: &mut impl Write, diagnostics: &[Diagnostic]) -> Result<(), String> {
    for diagnostic in diagnostics {
        let record = diagnostic_token(&diagnostic.record);
        let field = diagnostic_token(&diagnostic.field);
        writeln!(error, "{:?} {record} {field}", diagnostic.code)
            .map_err(|_| OUTPUT_ERROR.to_owned())?;
    }
    Ok(())
}

fn storage_error(error: StoreError, stderr: &mut impl Write) -> String {
    match error {
        StoreError::InvalidKnowledge(issues) => match print_diagnostics(stderr, &issues) {
            Ok(()) => "invalid release knowledge".into(),
            Err(error) => error,
        },
        StoreError::UnsafePath => "state directory must be private and outside the checkout".into(),
        StoreError::MissingTool => "install pinned Wrangler 4.168.0 in backend/admin".into(),
        StoreError::MissingRelease => "release not found".into(),
        StoreError::Corrupt => "local release data is corrupt".into(),
        _ => "local D1 operation failed".into(),
    }
}

fn run(
    args: impl IntoIterator<Item = OsString>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> Result<(), String> {
    let (operation, state) = options(args)?;
    let store = Store::open(&state).map_err(|error| storage_error(error, stderr))?;
    match operation {
        Operation::Import(input) => {
            let bytes = read_input(&input)?;
            match store
                .import(&bytes)
                .map_err(|error| storage_error(error, stderr))?
            {
                ImportOutcome::Loaded => print_lines(stdout, ["loaded"]),
                ImportOutcome::AlreadyLoaded => print_lines(stdout, ["already loaded"]),
                ImportOutcome::Conflict => Err("release ID conflict; use a new ID".into()),
            }
        }
        Operation::Preview {
            release,
            context,
            cards,
            expansion,
        } => {
            store
                .initialize()
                .map_err(|error| storage_error(error, stderr))?;
            let stored = store
                .load(&release)
                .map_err(|error| storage_error(error, stderr))?;
            let base = match baseline(&stored.snapshot, &context, cards) {
                Ok(BaselineOutcome::Ready(base)) => base,
                Ok(BaselineOutcome::NeedsOwner(missing)) => {
                    print_diagnostics(stderr, &missing.diagnostics)?;
                    return print_lines(stdout, [UNAVAILABLE_ANSWER]);
                }
                Err(_) => return Err("invalid reading selection".into()),
            };
            print_baseline(stdout, &base)?;
            let Some(card) = expansion else { return Ok(()) };
            match expand(&stored.snapshot, &base, card) {
                Ok(FollowUpOutcome::Ready(follow_up)) => {
                    let parts = follow_up.display_parts();
                    if let Conclusion::Advice { action, target } = &follow_up.conclusion {
                        return print_lines(
                            stdout,
                            [parts[0].to_owned(), format!("[{target}] {action}")],
                        );
                    }
                    print_lines(stdout, parts)
                }
                Ok(FollowUpOutcome::NeedsOwner { missing, .. }) => {
                    print_diagnostics(stderr, &missing.diagnostics)?;
                    print_lines(stdout, [UNAVAILABLE_ANSWER])
                }
                Err(_) => Err("invalid reading selection".into()),
            }
        }
    }
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    match run(env::args_os().skip(1), &mut stdout, &mut stderr) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(stderr, "knowledge-local: {error}");
            ExitCode::FAILURE
        }
    }
}
````


Insert the following block immediately after `test-d1: test-d1-write` in `Makefile`.


````makefile
# Release storage checks run only on isolated local D1 with the pinned Wrangler.
.PHONY: test-d1-knowledge
test-d1-knowledge: ## Run Engine A release storage and local preview tests
	cargo test --locked -p knowledge-local -- --ignored --test-threads=1

test-d1: test-d1-knowledge
````


## Green

Run `make test-d1-knowledge`. All twelve ignored tests pass. This target runs the temporary migration upgrade and failed write cases as well as the import, review, activation and preview cases. Run `make check`, `cargo test --workspace --locked` and `git diff --check`. Each exits successfully.


## Checks

Run `cargo fmt --all -- --check`, `cargo clippy --locked -p knowledge-local --all-targets -- -D warnings` and `cargo test --locked -p knowledge-local`. All exit 0.

