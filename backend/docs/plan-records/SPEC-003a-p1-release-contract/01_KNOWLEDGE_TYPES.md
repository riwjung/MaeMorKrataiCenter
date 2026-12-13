---
model: sonnet
effort: medium
reason: "This task registers the crate and introduces explicit Rust types for the release contract."
---

# Task 01 · Workspace crate and stable knowledge types

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the steps in order from the backend workspace root.

## Objective

Create the pure library and establish the bounded types shared by import, readiness and evaluation.

## Harness

Use the existing Cargo/Rust harness. Set up the workspace, the locked package and the empty knowledge module for the red test.

Replace `Cargo.toml`.

````toml
[workspace]
resolver = "2"
members = ["master-data", "engine-a", "client", "admin", "tools/create-user", "tools/seed-build", "tools/d1-local"]

[profile.release]
opt-level = "s"
lto = true
strip = true
codegen-units = 1
````

In `Cargo.lock`, insert this package stanza immediately before the `backend-master-data` stanza. Keep all other package stanzas and dependency resolutions.

Insert into `Cargo.lock`.

````toml
[[package]]
name = "backend-engine-a"
version = "0.1.0"
dependencies = [
 "serde",
]
````

Write `engine-a/Cargo.toml`.

````toml
[package]
name = "backend-engine-a"
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
publish = false

[dependencies]
serde = { version = "1", features = ["derive"] }
````

Write `engine-a/src/lib.rs`.

````rust
pub mod knowledge;
````

Write `engine-a/src/knowledge.rs`.

````rust
// The knowledge types are added after the red test.
````



## Tests

Write `engine-a/tests/types.rs`.

````rust
use backend_engine_a::knowledge::*;
#[test]
fn stable_keys_and_scores_enforce_wire_limits() {
    for key in ["", "A", "a/b", "ก", &"a".repeat(65)] {
        assert!(key.parse::<CardKey>().is_err());
    }
    assert_eq!(
        "the-fool_1".parse::<CardKey>().unwrap().as_str(),
        "the-fool_1"
    );
    assert_eq!(Score::new(10).unwrap().get(), 10);
    assert_eq!(Score::new(11), None);
    assert_eq!(Level::new(0), None);
    assert_eq!(Position::Future.as_str(), "future");
    assert_eq!("turn_after".parse(), Ok(ExpansionRole::TurnAfter));
}
````

## Red

```sh
cargo test --locked -p backend-engine-a --test types
```

Compilation exits 101 with E0425/E0433 for the absent knowledge types, including `CardKey` and `Score`. Record this before adding the implementation.

## Implementation

Replace `engine-a/src/knowledge.rs`.

````rust
mod types;
pub use types::*;
````

Write `engine-a/src/knowledge/types.rs`.

````rust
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
````

## Green

```sh
cargo test --locked -p backend-engine-a --test types
cargo test --locked -p backend-engine-a
```

The selected integration test reports 1 passed. The crate reports 1 passing integration tests in total.

```sh
cargo fmt --all --check
cargo clippy --locked -p backend-engine-a --all-targets -- -D warnings
cargo clippy --locked -p backend-engine-a --target wasm32-unknown-unknown -- -D warnings
```

All three checks exit 0.
