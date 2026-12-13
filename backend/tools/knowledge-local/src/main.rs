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
        let line = line.as_ref();
        let mut printable = String::with_capacity(line.len());
        for ch in line.chars() {
            if ch.is_control() {
                printable.extend(ch.escape_unicode());
            } else {
                printable.push(ch);
            }
        }
        writeln!(output, "{printable}").map_err(|_| OUTPUT_ERROR.to_owned())?;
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
        StoreError::MissingTool => "run npm ci in backend/admin to install pinned Wrangler".into(),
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
