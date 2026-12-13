---
model: sonnet
effort: medium
reason: "Exact edits to one engine-a module plus a new test file."
---

# Task 02: Engine A confirmation groups (D58)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Create `engine-a/tests/confirm_groups.rs`
- [ ] Update `engine-a/src/knowledge/evidence.rs` and `engine-a/src/knowledge.rs`
- [ ] Run red, implement, run green, run the standards check

Group membership follows the evidence record keys built by `build_digests`:

| Record pattern | Group |
| --- | --- |
| `base_rows/<card>/<category>` and `base_rows/<card>/<category>/texts/<status or default>` | `<category>` |
| `overrides/<card>/<category>/<intent>` and its `/texts/...` records | `<category>` |
| `contexts/<category>/<intent>` | `<category>` |
| `verdicts/<category>/<intent>/<level>` | `<category>` |
| `rules` (fields `four_weights`, `turn_weights`, `bounds`) | `rules` |
| `cards/<card>`, `statuses/<status>`, `templates/<key>` | none: selectable only as a record |

`fields_of` returns every present field of the selection in `FieldKey` order. A record with no field in this release, or a group with no field (for example `money` in a release without money rows), is `UnknownSelection`. The request names groups as `"love"`, `"work"`, `"money"`, `"life"` and `"rules"` (`ConfirmGroup::from_str`).

## 2. Harness

None. The test file builds the synthetic release inline.

## 3. Tests

### File: `engine-a/tests/confirm_groups.rs` 

```rust
use backend_engine_a::knowledge::{
    parse_release_json, publication_report, Category, ConfirmGroup, ConfirmSelection, Evidence,
    FieldKey, ReleaseSnapshot, UnknownSelection,
};
use std::collections::BTreeSet;

const TEMPLATE_KEYS: [&str; 7] = [
    "past",
    "present",
    "future",
    "amplify",
    "cap",
    "confirm",
    "turn_after",
];

fn release() -> String {
    let templates: Vec<String> = TEMPLATE_KEYS
        .iter()
        .map(|key| format!(r#"{{"key":"{key}","text":"{{card}} — {{meaning}}"}}"#))
        .collect();
    let verdicts: Vec<String> = (1..=4)
        .map(|level| {
            format!(
                r#"{{"category":"love","intent":"feelings","level":{level},"text":"V{level}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{
        "schema_version": 1,
        "release_id": "groups",
        "cards": [{{"card_key":"c01","display_name":"C01"}},{{"card_key":"c02","display_name":"C02"}}],
        "statuses": [{{"status_key":"single","label":"Single"}}],
        "contexts": [
            {{"category":"love","intent":"feelings","mode":"verdict"}},
            {{"category":"love","intent":"direction","mode":"advice"}},
            {{"category":"work","intent":"direction","mode":"advice"}}
        ],
        "base_rows": [
            {{"card_key":"c01","category":"love","score":7,"texts":[{{"status_key":"single","keyword":"K","meaning":"M","advice":"A"}}]}},
            {{"card_key":"c02","category":"love","score":6,"texts":[{{"status_key":"single","keyword":"K","meaning":"M","advice":"A"}}]}},
            {{"card_key":"c01","category":"work","score":5,"texts":[{{"keyword":"K","meaning":"M","advice":"A"}}]}},
            {{"card_key":"c02","category":"work","score":4,"texts":[{{"keyword":"K","meaning":"M","advice":"A"}}]}}
        ],
        "overrides": [
            {{"card_key":"c01","category":"love","intent":"feelings","score":9,"texts":[{{"status_key":"single","keyword":"K2","meaning":"M2"}}]}}
        ],
        "templates": [{templates}],
        "verdicts": [{verdicts}],
        "rules": {{
            "four_weights":{{"numerators":{{"past":10,"present":20,"future":30,"expansion":40}},"denominator":100}},
            "turn_weights":{{"numerators":{{"past":1,"present":1,"future":1}},"denominator":3}},
            "bounds":{{"low":{{"numerator":8,"denominator":2}},"middle":{{"numerator":11,"denominator":2}},"high":{{"numerator":7,"denominator":1}}}}
        }}
    }}"#,
        templates = templates.join(","),
        verdicts = verdicts.join(","),
    )
}

fn snapshot() -> ReleaseSnapshot {
    parse_release_json(release().as_bytes()).unwrap()
}

fn group(name: &str) -> ConfirmSelection {
    ConfirmSelection::Group(name.parse().unwrap())
}

fn records(fields: &[FieldKey]) -> BTreeSet<&str> {
    fields.iter().map(|field| field.record.as_str()).collect()
}

fn confirm_all(snapshot: &ReleaseSnapshot, fields: &BTreeSet<FieldKey>) -> Vec<Evidence> {
    fields
        .iter()
        .map(|field| Evidence {
            field: field.clone(),
            value_digest: snapshot.field_digest(field).unwrap(),
            actor_id: "staff-1".into(),
            confirmed_at_unix_ms: 1,
            review_ref: "session-1".into(),
        })
        .collect()
}

#[test]
fn group_names_parse_and_print() {
    for name in ["love", "work", "money", "life", "rules"] {
        let parsed: ConfirmGroup = name.parse().unwrap();
        assert_eq!(parsed.as_str(), name);
    }
    assert_eq!("rules".parse::<ConfirmGroup>(), Ok(ConfirmGroup::Rules));
    assert_eq!(
        "love".parse::<ConfirmGroup>(),
        Ok(ConfirmGroup::Category(Category::Love))
    );
    for bad in ["", "Love", "cards", "templates", "statuses", "love/"] {
        assert_eq!(bad.parse::<ConfirmGroup>(), Err(UnknownSelection));
    }
}

#[test]
fn love_group_covers_rows_texts_overrides_contexts_and_verdicts_only() {
    let fields = snapshot().fields_of(&group("love")).unwrap();
    let names = records(&fields);
    assert_eq!(
        names,
        BTreeSet::from([
            "base_rows/c01/love",
            "base_rows/c01/love/texts/single",
            "base_rows/c02/love",
            "base_rows/c02/love/texts/single",
            "contexts/love/direction",
            "contexts/love/feelings",
            "overrides/c01/love/feelings",
            "overrides/c01/love/feelings/texts/single",
            "verdicts/love/feelings/1",
            "verdicts/love/feelings/2",
            "verdicts/love/feelings/3",
            "verdicts/love/feelings/4",
        ])
    );
    assert!(fields.contains(&FieldKey {
        record: "base_rows/c01/love/texts/single".into(),
        field: "advice".into(),
    }));
}

#[test]
fn rules_group_covers_exactly_the_three_rules_fields() {
    let fields = snapshot().fields_of(&group("rules")).unwrap();
    let names: Vec<_> = fields
        .iter()
        .map(|f| (f.record.as_str(), f.field.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("rules", "bounds"),
            ("rules", "four_weights"),
            ("rules", "turn_weights")
        ]
    );
}

#[test]
fn a_group_without_fields_and_an_unknown_record_are_unknown() {
    let snapshot = snapshot();
    assert_eq!(snapshot.fields_of(&group("money")), Err(UnknownSelection));
    for record in ["cards/c99", "base_rows/c01", "", "rules/bounds"] {
        assert_eq!(
            snapshot.fields_of(&ConfirmSelection::Record(record.into())),
            Err(UnknownSelection)
        );
    }
}

#[test]
fn single_records_select_cards_statuses_and_templates() {
    let snapshot = snapshot();
    let card = snapshot
        .fields_of(&ConfirmSelection::Record("cards/c01".into()))
        .unwrap();
    assert_eq!(
        card,
        [FieldKey {
            record: "cards/c01".into(),
            field: "display_name".into()
        }]
    );
    let row = snapshot
        .fields_of(&ConfirmSelection::Record("base_rows/c01/work".into()))
        .unwrap();
    assert_eq!(records(&row), BTreeSet::from(["base_rows/c01/work"]));
}

#[test]
fn groups_plus_card_status_and_template_records_confirm_every_required_field() {
    let snapshot = snapshot();
    let mut selected = BTreeSet::new();
    for name in ["love", "work", "rules"] {
        let fields = snapshot.fields_of(&group(name)).unwrap();
        for field in &fields {
            for prefix in ["cards/", "statuses/", "templates/"] {
                assert!(!field.record.starts_with(prefix), "{}", field.record);
            }
        }
        selected.extend(fields);
    }
    let mut singles = vec![
        "cards/c01".to_owned(),
        "cards/c02".to_owned(),
        "statuses/single".to_owned(),
    ];
    singles.extend(TEMPLATE_KEYS.iter().map(|key| format!("templates/{key}")));
    for record in singles {
        selected.extend(
            snapshot
                .fields_of(&ConfirmSelection::Record(record))
                .unwrap(),
        );
    }
    let report = publication_report(&snapshot, &confirm_all(&snapshot, &selected), false);
    assert_eq!(report.unconfirmed, 0, "{:?}", report.issues);
    assert!(report.complete > 0);
}
```

## 4. Red

```bash
cargo test -p backend-engine-a --test confirm_groups
```
Expected: FAIL to compile with `error[E0432]: unresolved imports` for `ConfirmGroup`, `ConfirmSelection` and `UnknownSelection` in `backend_engine_a::knowledge`.

## 5. Implementation

### Edit 1: `engine-a/src/knowledge/evidence.rs`, imports

Replace this exact text at the top of the file:

```rust
use super::{wire::Document, ReleaseSnapshot, RowKey};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
```

with:

```rust
use super::{wire::Document, Category, ReleaseSnapshot, RowKey};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::str::FromStr;
```

### Edit 2: `engine-a/src/knowledge/evidence.rs`, types and `fields_of`

Replace this exact text:

```rust
pub(super) type FieldDigests = BTreeMap<FieldKey, [u8; 32]>;

impl ReleaseSnapshot {
    pub fn field_digest(&self, field: &FieldKey) -> Option<[u8; 32]> {
        self.digests.get(field).copied()
    }
}

```

with:

```rust
pub(super) type FieldDigests = BTreeMap<FieldKey, [u8; 32]>;

/// A named set of evidence records (D58). A category group holds that category's base rows
/// with their texts, overrides, contexts and verdict texts. `Rules` holds the `rules` record.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ConfirmGroup {
    Category(Category),
    Rules,
}

impl ConfirmGroup {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Category(category) => category.as_str(),
            Self::Rules => "rules",
        }
    }
}

impl FromStr for ConfirmGroup {
    type Err = UnknownSelection;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        if name == "rules" {
            return Ok(Self::Rules);
        }
        name.parse()
            .map(Self::Category)
            .map_err(|_| UnknownSelection)
    }
}

/// One item of a confirmation request: a single evidence record or a group.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConfirmSelection {
    Record(String),
    Group(ConfirmGroup),
}

/// The selection names no field of this release.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnknownSelection;

impl ReleaseSnapshot {
    pub fn field_digest(&self, field: &FieldKey) -> Option<[u8; 32]> {
        self.digests.get(field).copied()
    }

    /// Every present field the selection covers, in `FieldKey` order. A record or group with
    /// no present field is unknown. Card names, status labels and templates belong to no group.
    pub fn fields_of(
        &self,
        selection: &ConfirmSelection,
    ) -> Result<Vec<FieldKey>, UnknownSelection> {
        let fields: Vec<FieldKey> = self
            .digests
            .keys()
            .filter(|key| match selection {
                ConfirmSelection::Record(record) => key.record == *record,
                ConfirmSelection::Group(group) => group_of(&key.record) == Some(*group),
            })
            .cloned()
            .collect();
        if fields.is_empty() {
            Err(UnknownSelection)
        } else {
            Ok(fields)
        }
    }
}

fn group_of(record: &str) -> Option<ConfirmGroup> {
    let mut segments = record.split('/');
    let category = match segments.next()? {
        "rules" => return Some(ConfirmGroup::Rules),
        "base_rows" | "overrides" => segments.nth(1)?,
        "contexts" | "verdicts" => segments.next()?,
        _ => return None,
    };
    category.parse().ok().map(ConfirmGroup::Category)
}

```

### Edit 3: `engine-a/src/knowledge.rs`

Replace the line

```rust
pub use evidence::{Evidence, FieldKey};
```

with

```rust
pub use evidence::{ConfirmGroup, ConfirmSelection, Evidence, FieldKey, UnknownSelection};
```

## 6. Green + Standards Check

```bash
cargo test -p backend-engine-a --test confirm_groups
cargo test -p backend-engine-a --locked
cargo fmt --all --check
cargo clippy -p backend-engine-a --all-targets --locked -- -D warnings
cargo clippy -p backend-engine-a --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: `test result: ok. 6 passed` for `confirm_groups`, all other engine-a tests pass, fmt and clippy report nothing. `groups_plus_card_status_and_template_records_confirm_every_required_field` is the coverage proof from estimate note 4.
