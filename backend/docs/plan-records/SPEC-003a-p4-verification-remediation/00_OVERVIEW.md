# SPEC-003a p4 verification remediation

- **Scope** [Approved remediation estimate and Shared Contract](../SPEC-003a/SPEC-003a-REMEDIATION-ESTIMATE.md)
- **Spec** [SPEC-003a](../../specs/SPEC-003a-engine-a-knowledge-data.md)
- **Input** [Verification report](../SPEC-003a/SPEC-003a-VERIFICATION-REPORT.md)

## Task manifest

| Task | Work | Executor | Status |
| --- | --- | --- | --- |
| [01 shared JSON resolution](01_SHARED_JSON_RESOLUTION.md) | Patched Rust lock and release format compatibility | sonnet/medium | Complete |
| [02 local Wrangler toolchain](02_LOCAL_WRANGLER_TOOLCHAIN.md) | Locked npm graph, CI and both local D1 test executables | sonnet/medium | Complete |
| [03 terminal-safe preview](03_TERMINAL_SAFE_PREVIEW.md) | Encode release text controls on CLI stdout | sonnet/medium | Complete |
| [04 checked rollback target](04_CHECKED_ROLLBACK_TARGET.md) | Validate the published target payload before activation | sonnet/medium | Complete |
| [05 review and pinning regressions](05_REVIEW_AND_PINNING_REGRESSIONS.md) | Direct published confirmation and numerical release pinning assertions | sonnet/medium | Complete |
| [06 documentation](06_DOCUMENTATION.md) | Operator docs and full workspace and D1 regression | haiku/low | Complete |

## Interface ledger

| Task | Files | Contract |
| --- | --- | --- |
| 01 | `Cargo.lock`, `engine-a/tests/evidence.rs` | `serde_json` 1.0.157. Existing canonical v1 JSON and field digest outputs, with reference calculation and host/wasm gates. |
| 02 | `admin/package.json`, `admin/package-lock.json`, `../.github/workflows/backend-ci.yml`, `tools/d1-local/src/lib.rs`, `tools/knowledge-local/src/{d1,main}.rs` | `npm ci` in `backend/admin`. Wrangler 4.172.1, Miniflare 5.20261207.1 and ws 8.23.1. Both harnesses invoke the installed local Wrangler with isolated persistence and explicit `--local`. Sets the install diagnostic in `main.rs` before 03 edits display output in the same file. |
| 03 | `tools/knowledge-local/src/main.rs`, `tools/knowledge-local/tests/d1/preview.rs` | `print_lines` keeps its signature. Control scalars become visible Unicode escapes on stdout. The CLI adds record newlines after encoding. All other scalars retain their original bytes. |
| 04 | `tools/knowledge-local/src/{activation,storage}.rs` | `Store::read_release(&self, &ReleaseId) -> Result<(Header, ReleaseSnapshot), StoreError>` is crate-private. `Store::load` and `Store::rollback` use the same decoder. `rollback` keeps its signature and guards the switch with the checked header and expected active selection. |
| 05 | `tools/knowledge-local/tests/d1/workflow.rs` | Uses the existing public load, confirmation, evaluation and rollback APIs. Asserts distinct score and total traces for A and B and published evidence immutability. |
| 06 | `docs/knowledges/code-standards.md`, `docs/knowledges/features/{local-release-preview,master-data}.md`, `docs/architectures/engine-a-release-storage.md`, `docs/deployment.md`, `Makefile` (comments) | Aligns instructions with the patched CLI, local D1 CI and wasm exclusions. Runs the complete post-change regression. |

## Cross-plan assumptions

- The 14 tasks in p1–p3 are complete. p4 edits their implementation in the order above. The approved release format, Engine A calculation, migration 0003 and Workers API scope apply.
- Tasks 03–05 use the locked local Wrangler from 02. Task 05 exercises the checked rollback from 04. Run D1 in one serial lane using the current checkout's build artifacts. Use synthetic fixtures and checked-in public reference material.
- The security findings stay open through execution. The Verifier must check the corrected implementation and the full resolved dependency graphs.

## Applying patches

Each `diff` block is a separate exact patch. Save its contents, including the final newline, as a temporary file. From `backend/`, run `git -C .. apply --check /path/to/task.patch` and then `git -C .. apply /path/to/task.patch`. Task 01 uses paths relative to `backend/`. For its blocks use `git -C .. apply --directory=backend` with the same check and apply steps. Apply harness/test edits before red commands and implementation edits after the expected red result. Test-only and documentation tasks list their own expected behavior.

## npm lock advisory check

Run from `backend/` after the installation check in 02. Query exact versions from the lock, including optional platform packages. The command uses public package identifiers and version numbers.

```sh
python3 - <<'PY'
import json
from pathlib import Path
from urllib.request import Request, urlopen

lock = json.loads(Path("admin/package-lock.json").read_text())
packages = sorted({(p.get("name", path.rsplit("node_modules/", 1)[-1]), p["version"])
                   for path, p in lock["packages"].items()
                   if "node_modules/" in path and p.get("version")})
findings = []
for start in range(0, len(packages), 40):
    batch = packages[start:start + 40]
    queries = [{"package": {"ecosystem": "npm", "name": name}, "version": version}
               for name, version in batch]
    request = Request("https://api.osv.dev/v1/querybatch",
                      data=json.dumps({"queries": queries}).encode(),
                      headers={"Content-Type": "application/json"})
    with urlopen(request, timeout=30) as response:
        records = json.load(response)["results"]
    assert len(records) == len(batch)
    for (name, version), record in zip(batch, records, strict=True):
        assert not record.get("next_page_token"), (name, version, record)
        findings.extend((name, version, item["id"]) for item in record.get("vulns", []))
print(f"Scanned {len(packages)} locked npm package versions.")
assert not findings, findings
PY
```

## Battleground

[Local preview, rollback and toolchain choices](../../battlegrounds/SPEC-003a-p4-verification-remediation/security-remediation/debate.md).

## Proto-Spec Candidates

None. [TODO-017](../../../TODO.md#todo-017-pin-ci-wrangler-with-a-committed-lockfile-proto-npm-lock) also covers changing the deploy workflow. This plan implements its local D1 CI portion. Shared workspace advisory triage was recorded in the verification report.
