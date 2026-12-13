---
model: sonnet
effort: medium
reason: "Preserve the version-one storage and evidence contract across all workspace consumers."
---

# Refresh the shared Rust JSON lock

Read [00_OVERVIEW.md](00_OVERVIEW.md). Run the commands from `backend/` and use [the patch instructions](00_OVERVIEW.md#applying-patches).

## Harness

Use Python 3.11+ for lock inspection and the public OSV API. Use the existing synthetic Engine A integration harness and D1 import case. The constants below were captured with serde_json 1.0.154 from the completed p1–p3 source. Retain them when changing dependencies.

## Tests

```diff
--- a/engine-a/tests/evidence.rs
+++ b/engine-a/tests/evidence.rs
@@ -81,3 +81,39 @@
     let changed = field("rules", "turn_weights");
     assert_ne!(before.field_digest(&changed), after.field_digest(&changed));
 }
+
+#[test]
+fn json_upgrade_preserves_v1_bytes_and_evidence() {
+    let input = br#"{"schema_version":1,"release_id":"v1","cards":[{"card_key":"c","display_name":"ABC"}],"base_rows":[{"category":"work","card_key":"c","score":7}],"rules":{"turn_weights":{"denominator":6,"numerators":{"past":2,"present":2,"future":2}}}}"#;
+    let expected = br#"{"schema_version":1,"release_id":"v1","cards":[{"card_key":"c","display_name":"ABC"}],"rules":{"turn_weights":{"numerators":{"past":1,"present":1,"future":1},"denominator":3}},"base_rows":[{"card_key":"c","category":"work","score":7}]}"#;
+    let before = parse_release_json(input).unwrap();
+    let replay = parse_release_json(expected).unwrap();
+    assert_eq!(before.canonical_json(), expected);
+    assert_eq!(replay.canonical_json(), expected);
+    for (key, digest) in [
+        (
+            field("cards/c", "display_name"),
+            [
+                89, 34, 169, 111, 180, 21, 99, 128, 182, 89, 208, 253, 224, 9, 190, 56, 99, 207,
+                191, 238, 36, 204, 134, 147, 195, 41, 54, 208, 72, 12, 24, 101,
+            ],
+        ),
+        (
+            field("base_rows/c/work", "score"),
+            [
+                135, 21, 14, 247, 206, 225, 127, 44, 212, 5, 107, 23, 57, 18, 76, 148, 254, 45,
+                129, 155, 49, 205, 158, 13, 28, 169, 119, 251, 174, 10, 204, 119,
+            ],
+        ),
+        (
+            field("rules", "turn_weights"),
+            [
+                60, 178, 135, 109, 237, 137, 43, 160, 213, 153, 126, 220, 240, 19, 201, 30, 125,
+                238, 218, 160, 162, 161, 222, 51, 62, 159, 108, 178, 171, 21, 198, 217,
+            ],
+        ),
+    ] {
+        assert_eq!(before.field_digest(&key), Some(digest));
+        assert_eq!(replay.field_digest(&key), Some(digest));
+    }
+}
```

## Red

Run the golden check on the old graph first. It must pass before the compatibility comparison is meaningful. Then run the dependency check, which must fail with the old version.

```sh
cargo test --locked -p backend-engine-a --test evidence json_upgrade_preserves_v1_bytes_and_evidence
python3 - <<'PYLOCK'
import tomllib
from pathlib import Path
versions = [p["version"] for p in tomllib.loads(Path("Cargo.lock").read_text())["package"]
            if p["name"] == "serde_json"]
assert versions == ["1.0.157"], versions
PYLOCK
```

Expected residual on the old graph is `AssertionError: ['1.0.154']`. The previous verification report records the original D1 import case. Task 02 reruns it on the patched toolchain.

## Implementation

Apply this exact lock diff. The resolved dependencies and their checksums elsewhere in the workspace stay identical.

```diff
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -1122,9 +1122,9 @@
 
 [[package]]
 name = "serde_json"
-version = "1.0.154"
-source = "registry+https://github.com/rust-lang/crates.io-index"
-checksum = "e7e9cc8b1b85264074fbcc02a88680c4096b1e47df8f739dceb03bf482f04bd6"
+version = "1.0.157"
+source = "registry+https://github.com/rust-lang/crates.io-index"
+checksum = "debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc"
 dependencies = [
  "itoa",
  "memchr",
```

## Green

Repeat both red-section commands. The golden test passes once with each serializer, and the version assertion exits zero. Inspect the exact resolved features in the CLI and full workspace. Scan all registry entries in Cargo.lock, including target-specific dependencies. Keep the scan date, count, versions and advisory IDs in the task record. The verification report identifies RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659 for the old serializer. Require zero findings for the replacement. Compare any existing findings with the report's dependency inventory. A failed query or a new unmatched advisory requires review.

```sh
cargo tree --locked -p knowledge-local -e features -i serde_json
cargo tree --locked --workspace -e features -i serde_json
python3 - <<'PYSCAN'
import json
import tomllib
from pathlib import Path
from urllib.request import Request, urlopen

lock = tomllib.loads(Path("Cargo.lock").read_text())
packages = sorted({(p["name"], p["version"]) for p in lock["package"]
                   if p.get("source", "").startswith("registry+")})
known = {("chrono", "0.4.45"): {"RUSTSEC-2026-0543"},
         ("crypto-bigint", "0.5.5"): {"RUSTSEC-2026-0387"},
         ("rsa", "0.9.10"): {"RUSTSEC-2023-0071", "GHSA-c38w-74pg-36hr"},
         ("url", "2.5.8"): {"RUSTSEC-2026-0592"}}
assert ("serde_json", "1.0.157") in packages
unexpected = []
for start in range(0, len(packages), 40):
    batch = packages[start:start + 40]
    queries = [{"package": {"ecosystem": "crates.io", "name": name}, "version": version}
               for name, version in batch]
    request = Request("https://api.osv.dev/v1/querybatch",
                      data=json.dumps({"queries": queries}).encode(),
                      headers={"Content-Type": "application/json"})
    with urlopen(request, timeout=30) as response:
        records = json.load(response)["results"]
    assert len(records) == len(batch)
    for (name, version), record in zip(batch, records, strict=True):
        assert not record.get("next_page_token"), (name, version, record)
        ids = {item["id"] for item in record.get("vulns", [])}
        if ids:
            print(name, version, sorted(ids))
        unexpected.extend((name, version, item) for item in ids - known.get((name, version), set()))
print("Registry package versions scanned:", len(packages))
assert not unexpected, unexpected
PYSCAN
cargo test --workspace --locked
cargo test --locked -p backend-engine-a
cargo test --locked -p knowledge-local
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

The Engine A reference case compares all 1,211 results. All commands must finish successfully. Task 02 adds the locked Wrangler installation and the real D1 replay gate.
