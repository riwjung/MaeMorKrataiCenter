//! The `MasterDataStore` trait has no default method bodies, and no stub marker is left in `admin/src`.

use std::fs;
use std::path::Path;

const STORE_SOURCE: &str = include_str!("../../src/master_data/store.rs");

/// Method names fixed by Shared Contract 3.2 (4 reads and 25 writes).
const EXPECTED_METHODS: [&str; 29] = [
    "admin_card_art",
    "admin_cards",
    "admin_daily",
    "admin_reading_config",
    "create_card",
    "create_card_art",
    "create_category",
    "create_daily_card",
    "create_love_status",
    "create_position",
    "create_situation",
    "create_suggestion",
    "delete_card",
    "delete_card_art",
    "delete_category",
    "delete_daily_card",
    "delete_love_status",
    "delete_position",
    "delete_situation",
    "delete_suggestion",
    "update_card",
    "update_card_art",
    "update_category",
    "update_daily_card",
    "update_daily_metadata",
    "update_love_status",
    "update_position",
    "update_situation",
    "update_suggestion",
];

fn trait_body() -> &'static str {
    let start = STORE_SOURCE
        .find("trait MasterDataStore")
        .expect("store.rs declares trait MasterDataStore");
    let rest = &STORE_SOURCE[start..];
    let end = rest
        .find("\n}\n")
        .expect("the trait ends with a closing brace in column 0");
    &rest[..end]
}

/// Returns (names declared with `;`, names that have a `{ ... }` body).
fn classify_methods() -> (Vec<String>, Vec<String>) {
    let mut required = Vec::new();
    let mut with_default = Vec::new();
    for part in trait_body().split("async fn ").skip(1) {
        let name = part
            .split('(')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        match part.chars().find(|c| *c == ';' || *c == '{') {
            Some(';') => required.push(name),
            _ => with_default.push(name),
        }
    }
    (required, with_default)
}

#[test]
fn store_trait_declares_every_method_without_a_default_body() {
    let (required, with_default) = classify_methods();
    assert!(
        with_default.is_empty(),
        "methods that still have a default body: {with_default:?}"
    );
    assert_eq!(
        required.len(),
        EXPECTED_METHODS.len(),
        "declared: {required:?}"
    );
}

#[test]
fn store_trait_method_names_match_the_shared_contract() {
    let (mut required, with_default) = classify_methods();
    required.extend(with_default);
    required.sort();
    assert_eq!(required, EXPECTED_METHODS.to_vec());
}

fn collect_stub_markers(dir: &Path, hits: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("read source directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect_stub_markers(&path, hits);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("read source file");
        for (index, line) in text.lines().enumerate() {
            if line.to_ascii_lowercase().contains("not implemented") {
                hits.push(format!("{}:{}", path.display(), index + 1));
            }
        }
    }
}

#[test]
fn no_stub_marker_is_left_in_admin_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits = Vec::new();
    collect_stub_markers(&root, &mut hits);
    assert!(hits.is_empty(), "stub markers left in admin/src: {hits:#?}");
}
