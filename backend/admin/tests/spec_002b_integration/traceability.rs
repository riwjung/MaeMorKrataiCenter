//! Every acceptance scenario of SPEC-002b has at least one test named `scenario_<id>_...`.

use std::fs;
use std::path::Path;

/// Scenarios 7 to 26, 29 and B1 (SPEC-002b section 7, D11 traceability).
pub const SCENARIOS: [&str; 22] = [
    "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22",
    "23", "24", "25", "26", "29", "b1",
];

fn read_all_rs(dir: &Path, out: &mut String) {
    for entry in fs::read_dir(dir).expect("read test directory") {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            read_all_rs(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push_str(&fs::read_to_string(&path).expect("read test file"));
            out.push('\n');
        }
    }
}

#[test]
fn every_spec_002b_scenario_has_a_named_test() {
    let tests_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut sources = String::new();
    read_all_rs(&tests_dir, &mut sources);
    let missing: Vec<&str> = SCENARIOS
        .iter()
        .copied()
        .filter(|id| !sources.contains(&format!("fn scenario_{id}_")))
        .collect();
    assert!(
        missing.is_empty(),
        "no test named `scenario_<id>_<slug>` for scenarios: {missing:?}"
    );
}

#[test]
fn scenario_list_has_22_unique_ids() {
    let mut ids = SCENARIOS.to_vec();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 22);
}
