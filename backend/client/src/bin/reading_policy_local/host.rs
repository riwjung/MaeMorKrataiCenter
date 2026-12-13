use async_trait::async_trait;
use backend_client::readings::intake::{inspect_policy_install, install_approved_policy};
use backend_client::readings::store::{
    ReadingSqlPort, SqlParameter, SqlReadingStore, SqlStatement, StoreError,
};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::{Read, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use uuid::Uuid;

const CONFIG: &str = r#"{"name":"reading-policy-local","compatibility_date":"2026-11-01","d1_databases":[{"binding":"DB","database_name":"maemorkratai-db-dev","database_id":"00000000-0000-0000-0000-000000000001"}]}"#;
const MAX_DRAFT: u64 = 32 * 1024;

pub fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<Value, &'static str> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (mode, state, draft, approval) = match args.as_slice() {
        [mode, state, draft] if mode == "inspect" => (mode, state, draft, None),
        [mode, state, draft, generation, approval] if mode == "install" => {
            (mode, state, draft, Some((generation, approval)))
        }
        _ => return Err("usage: reading-policy-local inspect STATE DRAFT | install STATE DRAFT EXPECTED_GENERATION APPROVED_SHA256"),
    };
    let raw = read_draft(Path::new(draft))?;
    let store = SqlReadingStore::new(Arc::new(LocalSql::open(Path::new(state))?));
    if mode == "inspect" {
        let current = ready(store.load_policy())?.map_err(|_| "policy database unavailable")?;
        let plan =
            inspect_policy_install(&raw, current.as_ref()).map_err(|_| "invalid policy draft")?;
        let mut value = serde_json::to_value(&plan).map_err(|_| "policy inspection failed")?;
        value["draft_sha256"] = json!(hex(&plan.draft_sha256));
        return Ok(value);
    }
    let (generation, approval) = approval.ok_or("missing policy approval")?;
    let expected_generation = match generation.to_str() {
        Some("none") => None,
        Some(value) => Some(
            value
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("invalid inspected generation")?,
        ),
        None => return Err("invalid inspected generation"),
    };
    let approved = approval
        .to_str()
        .and_then(parse_digest)
        .ok_or("expected the owner's reviewed SHA-256 in hex")?;
    let identity = ready(install_approved_policy(&store, &raw, approved, expected_generation))?
        .map_err(|_| "policy install rejected. Check approval, policy evidence, active release and current generation")?;
    Ok(json!({
        "version": identity.version,
        "generation": identity.generation,
        "digest": hex(&identity.digest),
    }))
}

fn read_draft(path: &Path) -> Result<Vec<u8>, &'static str> {
    let file = File::open(path).map_err(|_| "policy draft unavailable")?;
    let metadata = file.metadata().map_err(|_| "policy draft unavailable")?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o077 != 0 {
        return Err("policy draft needs owner-only permissions");
    }
    let mut raw = Vec::new();
    file.take(MAX_DRAFT + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "policy draft unavailable")?;
    if raw.len() as u64 > MAX_DRAFT {
        return Err("policy draft exceeds 32 KiB");
    }
    Ok(raw)
}

fn ready<T>(future: impl Future<Output = T>) -> Result<T, &'static str> {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => Ok(value),
        Poll::Pending => Err("local database adapter did not complete synchronously"),
    }
}

struct LocalSql {
    state: PathBuf,
    modules: PathBuf,
}

struct Scratch(PathBuf);

impl Scratch {
    fn create() -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("mmk-policy-{}", Uuid::new_v4()));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl LocalSql {
    fn open(path: &Path) -> Result<Self, &'static str> {
        let backend = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let checkout = backend
            .join("..")
            .canonicalize()
            .map_err(|_| "checkout unavailable")?;
        let state = path.canonicalize().map_err(|_| "local state unavailable")?;
        let metadata = state.metadata().map_err(|_| "local state unavailable")?;
        if state.starts_with(checkout)
            || !metadata.is_dir()
            || metadata.permissions().mode() & 0o077 != 0
        {
            return Err("use an owner-only local state directory outside the checkout");
        }
        for child in [
            "v3",
            "v3/d1",
            "v3/d1/miniflare-D1DatabaseObject",
            "v3/cache",
            "v3/cache/miniflare-CacheObject",
        ] {
            let path = state.join(child);
            match path.symlink_metadata() {
                Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
                    let entries = fs::read_dir(path).map_err(|_| "local state unavailable")?;
                    for entry in entries {
                        let entry = entry.map_err(|_| "local state unavailable")?;
                        if entry
                            .file_type()
                            .map_err(|_| "local state unavailable")?
                            .is_symlink()
                        {
                            return Err("invalid symlink in local database state");
                        }
                    }
                }
                Ok(_) => return Err("invalid local database state"),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err("local state unavailable"),
            }
        }
        let modules = backend
            .join("admin/node_modules")
            .canonicalize()
            .map_err(|_| "install the pinned backend/admin Wrangler")?;
        let manifest = fs::read(modules.join("wrangler/package.json"))
            .map_err(|_| "Wrangler manifest unavailable")?;
        let manifest: Value =
            serde_json::from_slice(&manifest).map_err(|_| "invalid Wrangler manifest")?;
        if manifest["version"] != "4.172.1" {
            return Err("install the pinned backend/admin Wrangler");
        }
        Ok(Self { state, modules })
    }

    fn run(&self, statements: Vec<SqlStatement>) -> Option<Vec<Vec<String>>> {
        let scratch = Scratch::create().ok()?;
        let config = scratch.0.join("wrangler.json");
        let file = scratch.0.join("batch.sql");
        fs::write(&config, CONFIG).ok()?;
        let mut batch = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&file)
            .ok()?;
        for statement in &statements {
            let rendered = render(statement)?;
            writeln!(batch, "{};", rendered.trim().trim_end_matches(';')).ok()?;
        }
        drop(batch);
        let mut command = Command::new(self.modules.join(".bin/wrangler"));
        command.current_dir(&scratch.0).env_clear();
        for key in ["PATH", "HOME"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command
            .args(["d1", "execute", "DB", "--local", "--json", "--config"])
            .arg(config)
            .arg("--persist-to")
            .arg(&self.state)
            .arg("--file")
            .arg(file)
            .env("WRANGLER_SEND_METRICS", "false")
            .env("WRANGLER_WRITE_LOGS", "false")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let sets: Vec<Value> = serde_json::from_slice(&output.stdout).ok()?;
        if sets.len() != statements.len() {
            return None;
        }
        sets.iter()
            .map(|set| {
                set.get("results")?
                    .as_array()?
                    .iter()
                    .map(|row| row.get("row_json")?.as_str().map(str::to_owned))
                    .collect()
            })
            .collect()
    }
}

#[async_trait]
impl ReadingSqlPort for LocalSql {
    async fn batch(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<String>>, StoreError> {
        self.run(statements).ok_or(StoreError::Unavailable)
    }
}

fn render(statement: &SqlStatement) -> Option<String> {
    let mut result = String::new();
    let mut sql = statement.sql;
    while let Some((before, rest)) = sql.split_once('?') {
        result.push_str(before);
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let index = rest[..digits].parse::<usize>().ok()?.checked_sub(1)?;
        match statement.parameters.get(index)? {
            SqlParameter::Text(value) if value.contains('\0') => {
                write!(&mut result, "CAST(X'{}' AS TEXT)", hex(value.as_bytes())).ok()?;
            }
            SqlParameter::Text(value) => {
                write!(&mut result, "'{}'", value.replace('\'', "''")).ok()?;
            }
            SqlParameter::Integer(value) => write!(&mut result, "{value}").ok()?,
            SqlParameter::Null => result.push_str("NULL"),
        }
        sql = &rest[digits..];
    }
    result.push_str(sql);
    Some(result)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(
        String::with_capacity(bytes.len() * 2),
        |mut encoded, byte| {
            write!(encoded, "{byte:02x}").expect("write to String");
            encoded
        },
    )
}

fn parse_digest(value: &str) -> Option<[u8; 32]> {
    if !value.is_ascii() || value.len() != 64 {
        return None;
    }
    let mut digest = [0; 32];
    for (pair, byte) in value.as_bytes().chunks_exact(2).zip(&mut digest) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(digest)
}

#[cfg(test)]
mod tests;
