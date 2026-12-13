---
model: haiku
effort: low
reason: "Adds the usage guide and storage architecture from the tested interfaces."
---

# Document release storage and local preview

Read [00_OVERVIEW.md](00_OVERVIEW.md). Commands run from `backend/` unless specified.

## Deliverables

Write `docs/knowledges/features/local-release-preview.md`.

````markdown
# Local release import and preview

Install the pinned Wrangler from `backend/admin/` with `npm install --no-save wrangler@4.168.0`. Run the commands below from `backend/`. Create a private state directory outside the checkout.

```sh
state_dir="$(mktemp -d)"
cargo run -q --locked -p knowledge-local -- import --input=/path/to/release.json --state-dir="$state_dir"
cargo run -q --locked -p knowledge-local -- preview --release=fixture --category=work --intent=outcome --past=the-fool --present=the-magician --future=the-high-priestess --state-dir="$state_dir"
```

Pass `--status=<key>` for a love reading and `--expansion=<key>` to include the fourth-card follow-up. The preview uses exactly the selected local release. Missing required content yields the Thai unavailable-answer message and record/field diagnostics. A valid incomplete draft can be imported. Reader confirmation and publication use separate readiness rules.

An identical release ID and equivalent JSON report `already loaded`. If data differs, choose a new release ID. Import reads its input at the provided path. Keep the state directory and private inputs outside version control.

Run `make test-d1-knowledge` for the isolated D1 tests and `cargo test --locked -p backend-engine-a` for calculation and rendering parity.
````


Write `docs/architectures/engine-a-release-storage.md`.

````markdown
# Release storage and activation

Migration 0003 owns `knowledge_releases`, `knowledge_chunks`, `knowledge_evidence`, `knowledge_active` and the write guard table. Release bytes are valid v1 JSON, stored in ordered 32 KiB chunks, and read back through the same validator. Stored length and digest are checked on every release read. Import compares canonical typed bytes for same-ID replay. Names and relationship statuses live inside each release.

The local adapter invokes the pinned Wrangler binary with a temporary private config, private SQL file and local state. An advisory lock serializes invocations against the same state directory. A batch writes one release header followed by every chunk. Text and blobs use typed hex literals and numeric values are emitted from checked integers. Failures return fixed messages and safe field diagnostics.

Release edits and review transitions compare the expected revision. Evidence identifies a confirmed field by its canonical digest and retains only exact matching fields after edits or copies. Publish checks readiness and atomically verifies the reviewed content, evidence generation and expected active generation. Rollback targets a previously published release. Every switch increments the active generation, including returning to the same release ID after an intervening switch.

SPEC-003b will supply session pinning and the public intake path. SPEC-003c will supply actor authorization and network transport for revision and activation operations. Both use the release invariants above.
````


Append this exact block to `docs/knowledges/code-standards.md`.


````markdown
## Engine A local D1 checks

Run `make test-d1-knowledge` for import, review, activation and preview against isolated local D1. CI runs that target through `make test-d1`. Keep the pure Engine A crate in host and wasm32 checks. The `knowledge-local` CLI is a host-only workspace member and is excluded from wasm32 check and clippy commands.
````


## Verification

Run `git diff --check`, `make -n test-d1-knowledge` and `cargo fmt --all -- --check`. The dry run prints a locked test command without executing Wrangler. All exit successfully.
