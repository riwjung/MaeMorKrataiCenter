//! Converts ordered JSON events to bounded wire records. Text members of a base
//! or override row keep the parent ordinal even when they precede its identity.
//! A sealed-upload store must keep these records private until validation ends.

use super::{
    snapshot::{typed_diagnostic, MEMBER_NAMES},
    upload_json::JsonEvent,
    wire::{Base, Card, CardText, Context, Override, Status, TemplateRecord, Verdict, WireRules},
    Diagnostic, DiagnosticCode, ReleaseId,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

mod semantic;
pub use semantic::{CatalogEntry, UploadCatalog, ValidatedRecord};

const FORMAT_VERSION: u8 = 1;
const MAX_CAPTURE_BYTES: usize = 32768;
const MAX_CHECKPOINT_BYTES: usize = 256 * 1024;
const MAX_OBJECTS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    SchemaVersion,
    ReleaseId,
    Rules,
    Cards,
    Statuses,
    Contexts,
    BaseRows,
    Overrides,
    Templates,
    Verdicts,
}

impl Section {
    fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "schema_version" => Self::SchemaVersion,
            "release_id" => Self::ReleaseId,
            "rules" => Self::Rules,
            "cards" => Self::Cards,
            "statuses" => Self::Statuses,
            "contexts" => Self::Contexts,
            "base_rows" => Self::BaseRows,
            "overrides" => Self::Overrides,
            "templates" => Self::Templates,
            "verdicts" => Self::Verdicts,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::SchemaVersion => "schema_version",
            Self::ReleaseId => "release_id",
            Self::Rules => "rules",
            Self::Cards => "cards",
            Self::Statuses => "statuses",
            Self::Contexts => "contexts",
            Self::BaseRows => "base_rows",
            Self::Overrides => "overrides",
            Self::Templates => "templates",
            Self::Verdicts => "verdicts",
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct UploadRecord {
    section: Section,
    index: u32,
    text_index: Option<u32>,
    value: Value,
}

impl std::fmt::Debug for UploadRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadRecord")
            .field("section", &self.section)
            .field("index", &self.index)
            .field("text_index", &self.text_index)
            .finish_non_exhaustive()
    }
}

impl UploadRecord {
    /// Reconstitute a typed record from the private checkpoint store. The file
    /// scanner is the only writer of these coordinates and values.
    pub fn from_storage(
        section: Section,
        index: u32,
        text_index: Option<u32>,
        value: Value,
    ) -> Self {
        item(section, index, text_index, value)
    }

    pub fn section(&self) -> Section {
        self.section
    }

    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn text_index(&self) -> Option<u32> {
        self.text_index
    }

    pub fn value(&self) -> &Value {
        &self.value
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidRecordCheckpoint;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UploadRecords {
    state: State,
    seen: BTreeSet<Section>,
    release_id: Option<ReleaseId>,
}

#[derive(Deserialize, Serialize)]
enum State {
    Start,
    Root,
    Member(Section),
    Items(Section, u32),
    Rules(Capture),
    Record(Record),
    End,
    Failed,
}

#[derive(Deserialize, Serialize)]
struct Record {
    section: Section,
    index: u32,
    parent: Capture,
    texts: Option<TextArray>,
}

#[derive(Deserialize, Serialize)]
struct TextArray {
    index: u32,
    item: Option<Capture>,
}

#[derive(Default, Deserialize, Serialize)]
struct Object {
    members: Map<String, Value>,
    pending: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Capture {
    stack: Vec<Object>,
    bytes: usize,
}

impl Default for UploadRecords {
    fn default() -> Self {
        Self::new()
    }
}

impl UploadRecords {
    pub fn new() -> Self {
        Self {
            state: State::Start,
            seen: BTreeSet::new(),
            release_id: None,
        }
    }

    pub fn checkpoint(&self) -> Result<Vec<u8>, InvalidRecordCheckpoint> {
        if matches!(self.state, State::Failed) {
            return Err(InvalidRecordCheckpoint);
        }
        let mut bytes = vec![FORMAT_VERSION];
        serde_json::to_writer(&mut bytes, self).map_err(|_| InvalidRecordCheckpoint)?;
        if bytes.len() > MAX_CHECKPOINT_BYTES {
            return Err(InvalidRecordCheckpoint);
        }
        Ok(bytes)
    }

    pub fn resume(bytes: &[u8]) -> Result<Self, InvalidRecordCheckpoint> {
        match bytes.split_first() {
            Some((&FORMAT_VERSION, body)) if bytes.len() <= MAX_CHECKPOINT_BYTES => {
                serde_json::from_slice(body).map_err(|_| InvalidRecordCheckpoint)
            }
            _ => Err(InvalidRecordCheckpoint),
        }
    }

    pub fn accept(&mut self, event: JsonEvent) -> Result<Option<UploadRecord>, Diagnostic> {
        let state = std::mem::replace(&mut self.state, State::Failed);
        let (next, output) = match (state, event) {
            (State::Start, JsonEvent::ObjectStart) => (State::Root, None),
            (State::Root, JsonEvent::Key(key)) => {
                let section = Section::parse(&key).ok_or_else(root_invalid)?;
                if !self.seen.insert(section) {
                    return Err(duplicate("input", "json"));
                }
                (State::Member(section), None)
            }
            (State::Root, JsonEvent::ObjectEnd) => (State::End, None),
            (State::Member(Section::SchemaVersion), JsonEvent::Scalar(value)) => {
                let version: u8 = typed(&value, "input/schema_version", "schema_version")?;
                if version != 1 {
                    return Err(invalid("input", "schema_version"));
                }
                (
                    State::Root,
                    Some(item(Section::SchemaVersion, 0, None, value)),
                )
            }
            (State::Member(Section::ReleaseId), JsonEvent::Scalar(value)) => {
                self.release_id = Some(typed(&value, "input/release_id", "release_id")?);
                (State::Root, Some(item(Section::ReleaseId, 0, None, value)))
            }
            (State::Member(Section::Rules), JsonEvent::ObjectStart) => {
                (State::Rules(Capture::new()), None)
            }
            (State::Member(Section::Rules | Section::SchemaVersion | Section::ReleaseId), _) => {
                return Err(root_invalid());
            }
            (State::Member(section), JsonEvent::ArrayStart) => (State::Items(section, 0), None),
            (State::Items(_, _), JsonEvent::ArrayEnd) => (State::Root, None),
            (State::Items(section, index), JsonEvent::ObjectStart) => (
                State::Record(Record {
                    section,
                    index,
                    parent: Capture::new(),
                    texts: None,
                }),
                None,
            ),
            (State::Items(section, index), _) => {
                return Err(invalid(&record_path(section, index), "shape"))
            }
            (State::Rules(mut capture), event) => {
                match capture.accept(event, "input/rules", "rules")? {
                    None => (State::Rules(capture), None),
                    Some(value) => {
                        let mut rules: WireRules = typed(&value, "input/rules", "rules")?;
                        rules.normalize()?;
                        let normalized = serde_json::to_value(rules).map_err(|_| root_invalid())?;
                        (State::Root, Some(item(Section::Rules, 0, None, normalized)))
                    }
                }
            }
            (State::Record(mut record), event) => {
                let (completed, output) = record.accept(event)?;
                let next = if completed {
                    State::Items(record.section, record.index + 1)
                } else {
                    State::Record(record)
                };
                (next, output)
            }
            _ => return Err(root_invalid()),
        };
        self.state = next;
        Ok(output)
    }

    pub fn finish(self) -> Result<ReleaseId, Diagnostic> {
        if !matches!(self.state, State::End) || !self.seen.contains(&Section::SchemaVersion) {
            return Err(root_invalid());
        }
        self.release_id.ok_or_else(root_invalid)
    }
}

impl Record {
    fn accept(&mut self, event: JsonEvent) -> Result<(bool, Option<UploadRecord>), Diagnostic> {
        let path = record_path(self.section, self.index);
        if let Some(texts) = &mut self.texts {
            if let Some(capture) = &mut texts.item {
                let text_path = format!("{path}/texts/{}", texts.index);
                if let Some(value) = capture.accept(event, &text_path, "json")? {
                    typed::<CardText>(&value, &text_path, "json")?;
                    let record = item(self.section, self.index, Some(texts.index), value);
                    texts.index += 1;
                    texts.item = None;
                    return Ok((false, Some(record)));
                }
            } else {
                match event {
                    JsonEvent::ObjectStart => texts.item = Some(Capture::new()),
                    JsonEvent::ArrayEnd => self.texts = None,
                    _ => return Err(invalid(&format!("{path}/texts/{}", texts.index), "shape")),
                }
            }
            return Ok((false, None));
        }
        if self.parent.pending() == Some("texts")
            && matches!(self.section, Section::BaseRows | Section::Overrides)
        {
            if !matches!(event, JsonEvent::ArrayStart) {
                return Err(invalid(&format!("{path}/texts"), "texts"));
            }
            self.parent
                .insert(Value::Array(Vec::new()), &path, "json")?;
            self.texts = Some(TextArray {
                index: 0,
                item: None,
            });
            return Ok((false, None));
        }
        let Some(mut value) = self.parent.accept(event, &path, "json")? else {
            return Ok((false, None));
        };
        match self.section {
            Section::Cards => {
                typed::<Card>(&value, &path, "json")?;
            }
            Section::Statuses => {
                typed::<Status>(&value, &path, "json")?;
            }
            Section::Contexts => {
                typed::<Context>(&value, &path, "json")?;
            }
            Section::BaseRows => {
                typed::<Base>(&value, &path, "json")?;
            }
            Section::Overrides => {
                typed::<Override>(&value, &path, "json")?;
            }
            Section::Templates => {
                typed::<TemplateRecord>(&value, &path, "json")?;
            }
            Section::Verdicts => {
                typed::<Verdict>(&value, &path, "json")?;
            }
            _ => return Err(root_invalid()),
        }
        if matches!(self.section, Section::BaseRows | Section::Overrides) {
            value
                .as_object_mut()
                .ok_or_else(root_invalid)?
                .remove("texts");
        }
        Ok((true, Some(item(self.section, self.index, None, value))))
    }
}

impl Capture {
    fn new() -> Self {
        Self {
            stack: vec![Object::default()],
            bytes: 0,
        }
    }

    fn pending(&self) -> Option<&str> {
        self.stack.last()?.pending.as_deref()
    }

    fn location(&self, record: &str, field: &str) -> (String, String) {
        let mut path = record.to_owned();
        let mut last = field.to_owned();
        for name in self
            .stack
            .iter()
            .take(self.stack.len().saturating_sub(1))
            .filter_map(|object| object.pending.as_ref())
        {
            path.push('/');
            path.push_str(name);
            last.clone_from(name);
        }
        (path, last)
    }

    fn accept(
        &mut self,
        event: JsonEvent,
        record: &str,
        field: &str,
    ) -> Result<Option<Value>, Diagnostic> {
        match event {
            JsonEvent::Key(key) => {
                let (path, field) = self.location(record, field);
                if !MEMBER_NAMES.contains(&key.as_str()) {
                    return Err(invalid(&path, &field));
                }
                let object = self.stack.last_mut().ok_or_else(root_invalid)?;
                if object.members.contains_key(&key) {
                    return Err(duplicate(&path, &field));
                }
                if object.pending.is_some() {
                    return Err(invalid(&path, &field));
                }
                object.pending = Some(key);
            }
            JsonEvent::ObjectStart => {
                if self.pending().is_none() || self.stack.len() >= MAX_OBJECTS {
                    return Err(invalid(record, field));
                }
                self.stack.push(Object::default());
            }
            JsonEvent::ObjectEnd => {
                let object = self.stack.pop().ok_or_else(root_invalid)?;
                if object.pending.is_some() {
                    return Err(invalid(record, field));
                }
                let value = Value::Object(object.members);
                if self.stack.is_empty() {
                    return Ok(Some(value));
                }
                self.insert(value, record, field)?;
            }
            JsonEvent::Scalar(value) => {
                self.bytes += value.as_str().map_or(0, str::len);
                if self.bytes > MAX_CAPTURE_BYTES {
                    let (path, field) = self.location(record, field);
                    return Err(invalid(&path, &field));
                }
                self.insert(value, record, field)?;
            }
            JsonEvent::ArrayStart | JsonEvent::ArrayEnd => {
                let (path, field) = self.location(record, field);
                return Err(invalid(&path, &field));
            }
        }
        Ok(None)
    }

    fn insert(&mut self, value: Value, record: &str, field: &str) -> Result<(), Diagnostic> {
        let object = self.stack.last_mut().ok_or_else(root_invalid)?;
        let name = object
            .pending
            .take()
            .ok_or_else(|| invalid(record, field))?;
        object.members.insert(name, value);
        Ok(())
    }
}

fn typed<T: DeserializeOwned>(value: &Value, record: &str, field: &str) -> Result<T, Diagnostic> {
    serde_path_to_error::deserialize(value)
        .map_err(|error| typed_diagnostic(error, record.to_owned(), field.to_owned()))
}

fn record_path(section: Section, index: u32) -> String {
    format!("input/{}/{index}", section.name())
}

fn item(section: Section, index: u32, text_index: Option<u32>, value: Value) -> UploadRecord {
    UploadRecord {
        section,
        index,
        text_index,
        value,
    }
}

fn invalid(record: &str, field: &str) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::InvalidValue, record, field)
}

fn duplicate(record: &str, field: &str) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::DuplicateKey, record, field)
}

fn root_invalid() -> Diagnostic {
    invalid("input", "json")
}
