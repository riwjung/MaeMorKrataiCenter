use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum DiagnosticCode {
    InvalidValue,
    DuplicateKey,
    InvalidReference,
    Missing,
    Unconfirmed,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub record: String,
    pub field: String,
}

impl Diagnostic {
    pub fn new(code: DiagnosticCode, record: impl Into<String>, field: impl Into<String>) -> Self {
        Self {
            code,
            record: record.into(),
            field: field.into(),
        }
    }
}

macro_rules! stable {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize, Hash)]
        #[serde(try_from = "String")]
        pub struct $name(String);
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl TryFrom<String> for $name {
            type Error = &'static str;
            fn try_from(s: String) -> Result<Self, Self::Error> {
                if (1..=64).contains(&s.len())
                    && s.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'
                    })
                {
                    Ok(Self(s))
                } else {
                    Err("invalid stable key")
                }
            }
        }
        impl FromStr for $name {
            type Err = &'static str;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                s.to_owned().try_into()
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}
stable!(ReleaseId);
stable!(CardKey);
stable!(StatusKey);

macro_rules! keys {
    ($name:ident { $($v:ident => $s:literal),+ }) => {
        #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Hash)]
        #[serde(try_from = "String")]
        pub enum $name { $(#[serde(rename = $s)] $v),+ }
        impl TryFrom<String> for $name { type Error = &'static str; fn try_from(s:String)->Result<Self,Self::Error>{s.parse()} }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$v),+];
            pub const fn as_str(self) -> &'static str { match self { $(Self::$v => $s),+ } }
        }
        impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) } }
        impl FromStr for $name { type Err = &'static str; fn from_str(s: &str) -> Result<Self, Self::Err> {
            match s { $($s => Ok(Self::$v)),+, _ => Err("invalid key") }
        } }
    };
}
keys!(Category { Love=>"love", Work=>"work", Money=>"money", Life=>"life" });
keys!(Intent { Direction=>"direction", Clarify=>"clarify", Commitment=>"commitment", Breakup=>"breakup", Reconcile=>"reconcile", Contact=>"contact", Feelings=>"feelings", Outcome=>"outcome" });
keys!(AnswerMode { Advice=>"advice", Verdict=>"verdict" });
keys!(Position { Past=>"past", Present=>"present", Future=>"future", Expansion=>"expansion" });
keys!(ExpansionRole { Amplify=>"amplify", Cap=>"cap", Confirm=>"confirm", TurnAfter=>"turn_after" });
keys!(TemplateKey { Past=>"past", Present=>"present", Future=>"future", Amplify=>"amplify", Cap=>"cap", Confirm=>"confirm", TurnAfter=>"turn_after" });
keys!(TemplateField { Card=>"card", Keyword=>"keyword", Meaning=>"meaning", Condition=>"condition", PersonTrait=>"person_trait", Advice=>"advice", Verdict=>"verdict" });

macro_rules! bounded {
    ($name:ident, $max:literal) => {
        #[derive(
            Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize, Hash,
        )]
        #[serde(try_from = "u8")]
        pub struct $name(u8);
        impl $name {
            pub fn new(value: u8) -> Option<Self> {
                (1..=$max).contains(&value).then_some(Self(value))
            }
            pub const fn get(self) -> u8 {
                self.0
            }
        }
        impl TryFrom<u8> for $name {
            type Error = &'static str;
            fn try_from(i: u8) -> Result<Self, Self::Error> {
                Self::new(i).ok_or("out of range")
            }
        }
    };
}
bounded!(Level, 4);
bounded!(Score, 10);

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct ContextKey {
    pub category: Category,
    pub intent: Intent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadingContext {
    pub key: ContextKey,
    pub status: Option<StatusKey>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub enum RowKey {
    Base(CardKey, Category),
    Override(CardKey, ContextKey),
}
impl RowKey {
    pub fn record(&self) -> String {
        self.to_string()
    }
}
impl fmt::Display for RowKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Base(card, category) => write!(f, "base_rows/{card}/{category}"),
            Self::Override(card, key) => {
                write!(f, "overrides/{card}/{}/{}", key.category, key.intent)
            }
        }
    }
}
