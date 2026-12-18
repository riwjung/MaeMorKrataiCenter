//! A resumable JSON scanner for sealed upload jobs. It checks syntax and emits
//! ordered events. The release validator applies schema and evidence rules to
//! those events before a job can create a draft.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_SCAN_BYTES: usize = 8192;
pub const MAX_SCAN_EVENTS: usize = 64;

const MAX_INPUT_BYTES: usize = 2 * 1024 * 1024;
// A supported release string can hold 4096 UTF-8 bytes, each escaped with up to six bytes.
const MAX_STRING_TOKEN_BYTES: usize = 6 * 4096 + 2;
const MAX_ATOM_BYTES: usize = 64;
const MAX_DEPTH: usize = 16;
const MAX_HEADER_BYTES: usize = 1024;
const CHECKPOINT_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JsonScanError {
    InvalidSize,
    UnexpectedOffset,
    InvalidWork,
    InvalidCheckpoint,
    InvalidSyntax { offset: usize },
    TokenTooLong { offset: usize },
    Incomplete,
}

#[derive(Debug, PartialEq)]
pub enum JsonEvent {
    ObjectStart,
    ObjectEnd,
    ArrayStart,
    ArrayEnd,
    Key(String),
    Scalar(Value),
}

#[derive(Debug)]
pub struct ScanStep {
    pub consumed: usize,
    pub events: Vec<JsonEvent>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Frame {
    ObjectFirst,
    ObjectKey,
    ObjectColon,
    ObjectValue,
    ObjectSeparator,
    ArrayFirst,
    ArrayValue,
    ArraySeparator,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Token {
    String { key: bool, escaped: bool },
    Atom,
}

impl Token {
    fn limit(self) -> usize {
        match self {
            Self::String { .. } => MAX_STRING_TOKEN_BYTES,
            Self::Atom => MAX_ATOM_BYTES,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Position {
    total: usize,
    offset: usize,
    root_started: bool,
    frames: Vec<Frame>,
    token: Option<Token>,
}

pub struct JsonScan {
    pos: Position,
    pending: Vec<u8>,
}

impl JsonScan {
    pub fn new(total: usize) -> Result<Self, JsonScanError> {
        if !(1..=MAX_INPUT_BYTES).contains(&total) {
            return Err(JsonScanError::InvalidSize);
        }
        Ok(Self {
            pos: Position {
                total,
                offset: 0,
                root_started: false,
                frames: Vec::new(),
                token: None,
            },
            pending: Vec::new(),
        })
    }

    pub fn offset(&self) -> usize {
        self.pos.offset
    }

    pub fn checkpoint(&self) -> Result<Vec<u8>, JsonScanError> {
        let header = serde_json::to_vec(&self.pos).map_err(|_| JsonScanError::InvalidCheckpoint)?;
        if header.len() > MAX_HEADER_BYTES {
            return Err(JsonScanError::InvalidCheckpoint);
        }
        // Keep at most one incomplete token in raw bytes instead of a JSON number array.
        let mut saved = Vec::with_capacity(3 + header.len() + self.pending.len());
        saved.push(CHECKPOINT_VERSION);
        saved.extend((header.len() as u16).to_be_bytes());
        saved.extend(header);
        saved.extend(&self.pending);
        Ok(saved)
    }

    pub fn resume(total: usize, offset: usize, bytes: &[u8]) -> Result<Self, JsonScanError> {
        let invalid = JsonScanError::InvalidCheckpoint;
        let ([version, high, low], rest) = bytes.split_first_chunk::<3>().ok_or(invalid)?;
        let length = usize::from(u16::from_be_bytes([*high, *low]));
        if *version != CHECKPOINT_VERSION || length > MAX_HEADER_BYTES {
            return Err(invalid);
        }
        let (header, pending) = rest.split_at_checked(length).ok_or(invalid)?;
        let pos: Position = serde_json::from_slice(header).map_err(|_| invalid)?;
        if pos.total != total
            || pos.offset != offset
            || !(1..=MAX_INPUT_BYTES).contains(&total)
            || offset > total
            || pos.frames.len() > MAX_DEPTH
            || pending.len() > offset
            || (!pos.root_started && (!pos.frames.is_empty() || pos.token.is_some()))
        {
            return Err(invalid);
        }
        match pos.token {
            None if pending.is_empty() => {}
            Some(token)
                if !pos.frames.is_empty()
                    && !pending.is_empty()
                    && pending.len() <= token.limit() =>
            {
                match token {
                    Token::String { .. } if pending[0] == b'"' => {}
                    Token::Atom if atom_start(pending[0]) => {}
                    _ => return Err(invalid),
                }
            }
            _ => return Err(invalid),
        }
        Ok(Self {
            pos,
            pending: pending.to_vec(),
        })
    }

    /// Feed bytes starting at the saved offset. When the event limit is reached, the caller
    /// advances by the returned byte count and supplies the unused suffix in its next call.
    /// A number may end at an unconsumed delimiter. Its event still advances the parser state.
    /// On error discard this scanner and treat the sealed input as invalid.
    pub fn advance(
        &mut self,
        offset: usize,
        bytes: &[u8],
        event_limit: usize,
    ) -> Result<ScanStep, JsonScanError> {
        if self.pos.offset != offset {
            return Err(JsonScanError::UnexpectedOffset);
        }
        if bytes.is_empty()
            || bytes.len() > MAX_SCAN_BYTES.min(self.pos.total - offset)
            || !(1..=MAX_SCAN_EVENTS).contains(&event_limit)
        {
            return Err(JsonScanError::InvalidWork);
        }
        let mut step = ScanStep {
            consumed: 0,
            events: Vec::new(),
        };
        while step.consumed < bytes.len() && step.events.len() < event_limit {
            let byte = bytes[step.consumed];
            if matches!(self.pos.token, Some(Token::Atom)) && delimiter(byte) {
                step.events.push(self.finish_atom()?);
                continue;
            }
            if let Some(event) = self.consume(byte)? {
                step.events.push(event);
            }
            step.consumed += 1;
            self.pos.offset += 1;
        }
        Ok(step)
    }

    pub fn finish(self) -> Result<(), JsonScanError> {
        if self.pos.offset != self.pos.total
            || !self.pos.root_started
            || !self.pos.frames.is_empty()
            || self.pos.token.is_some()
        {
            return Err(JsonScanError::Incomplete);
        }
        Ok(())
    }

    fn consume(&mut self, byte: u8) -> Result<Option<JsonEvent>, JsonScanError> {
        if let Some(token) = self.pos.token {
            return self.consume_token(token, byte);
        }
        if whitespace(byte) {
            return Ok(None);
        }
        match (self.pos.frames.last().copied(), byte) {
            (None, b'{') if !self.pos.root_started => {
                self.pos.root_started = true;
                self.enter(Frame::ObjectFirst, JsonEvent::ObjectStart)
            }
            (None, _) => Err(self.syntax()),
            (Some(Frame::ObjectFirst | Frame::ObjectSeparator), b'}') => {
                Ok(self.leave(JsonEvent::ObjectEnd))
            }
            (Some(Frame::ArrayFirst | Frame::ArraySeparator), b']') => {
                Ok(self.leave(JsonEvent::ArrayEnd))
            }
            (Some(Frame::ObjectFirst | Frame::ObjectKey), b'"') => {
                self.set_frame(Frame::ObjectColon)?;
                self.start_token(
                    Token::String {
                        key: true,
                        escaped: false,
                    },
                    byte,
                );
                Ok(None)
            }
            (Some(Frame::ObjectColon), b':') => self.set_frame(Frame::ObjectValue),
            (Some(Frame::ObjectSeparator), b',') => self.set_frame(Frame::ObjectKey),
            (Some(Frame::ArraySeparator), b',') => self.set_frame(Frame::ArrayValue),
            (Some(Frame::ObjectValue), _) => {
                self.set_frame(Frame::ObjectSeparator)?;
                self.start_value(byte)
            }
            (Some(Frame::ArrayFirst | Frame::ArrayValue), _) => {
                self.set_frame(Frame::ArraySeparator)?;
                self.start_value(byte)
            }
            _ => Err(self.syntax()),
        }
    }

    fn consume_token(
        &mut self,
        token: Token,
        byte: u8,
    ) -> Result<Option<JsonEvent>, JsonScanError> {
        if self.pending.len() == token.limit() {
            return Err(JsonScanError::TokenTooLong {
                offset: self.pos.offset,
            });
        }
        self.pending.push(byte);
        match token {
            Token::Atom => Ok(None),
            Token::String {
                key,
                escaped: false,
            } if byte == b'"' => {
                let text =
                    serde_json::from_slice::<String>(&self.pending).map_err(|_| self.syntax())?;
                self.clear_token();
                Ok(Some(if key {
                    JsonEvent::Key(text)
                } else {
                    JsonEvent::Scalar(Value::String(text))
                }))
            }
            Token::String { key, escaped } => {
                self.pos.token = Some(Token::String {
                    key,
                    escaped: !escaped && byte == b'\\',
                });
                Ok(None)
            }
        }
    }

    fn finish_atom(&mut self) -> Result<JsonEvent, JsonScanError> {
        let value = serde_json::from_slice(&self.pending).map_err(|_| self.syntax())?;
        self.clear_token();
        Ok(JsonEvent::Scalar(value))
    }

    fn start_value(&mut self, byte: u8) -> Result<Option<JsonEvent>, JsonScanError> {
        match byte {
            b'{' => self.enter(Frame::ObjectFirst, JsonEvent::ObjectStart),
            b'[' => self.enter(Frame::ArrayFirst, JsonEvent::ArrayStart),
            b'"' => {
                self.start_token(
                    Token::String {
                        key: false,
                        escaped: false,
                    },
                    byte,
                );
                Ok(None)
            }
            _ if atom_start(byte) => {
                self.start_token(Token::Atom, byte);
                Ok(None)
            }
            _ => Err(self.syntax()),
        }
    }

    fn enter(
        &mut self,
        frame: Frame,
        event: JsonEvent,
    ) -> Result<Option<JsonEvent>, JsonScanError> {
        if self.pos.frames.len() == MAX_DEPTH {
            return Err(self.syntax());
        }
        self.pos.frames.push(frame);
        Ok(Some(event))
    }

    fn leave(&mut self, event: JsonEvent) -> Option<JsonEvent> {
        self.pos.frames.pop();
        Some(event)
    }

    fn set_frame(&mut self, frame: Frame) -> Result<Option<JsonEvent>, JsonScanError> {
        let error = self.syntax();
        *self.pos.frames.last_mut().ok_or(error)? = frame;
        Ok(None)
    }

    fn start_token(&mut self, token: Token, first: u8) {
        self.pos.token = Some(token);
        self.pending.push(first);
    }

    fn clear_token(&mut self) {
        self.pos.token = None;
        self.pending.clear();
    }

    fn syntax(&self) -> JsonScanError {
        JsonScanError::InvalidSyntax {
            offset: self.pos.offset,
        }
    }
}

fn whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn delimiter(byte: u8) -> bool {
    whitespace(byte) || matches!(byte, b'{' | b'}' | b'[' | b']' | b',' | b':' | b'"')
}

fn atom_start(byte: u8) -> bool {
    matches!(byte, b'-' | b'0'..=b'9' | b't' | b'f' | b'n')
}
