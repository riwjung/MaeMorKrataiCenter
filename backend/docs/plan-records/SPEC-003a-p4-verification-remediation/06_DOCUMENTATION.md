---
model: haiku
effort: low
reason: "Update installation instructions, console behavior, rollback integrity and verification commands."
---

# Document the remedied local reading workflow

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Commands run from `backend/`. This task uses [the patch instructions](00_OVERVIEW.md#applying-patches).

## Implementation

````diff
--- a/backend/docs/knowledges/features/local-release-preview.md
+++ b/backend/docs/knowledges/features/local-release-preview.md
@@ -1,6 +1,6 @@
 # Local release import and preview
 
-Install the pinned Wrangler from `backend/admin/` with `npm install --no-save wrangler@4.168.0`. Run the commands below from `backend/`. Create a private state directory outside the checkout.
+Install the pinned Wrangler from `backend/admin/` with `npm ci`. Run the commands below from `backend/`. Create a private state directory outside the checkout.
 
 ```sh
 state_dir="$(mktemp -d)"
@@ -8,7 +8,7 @@
 cargo run -q --locked -p knowledge-local -- preview --release=fixture --category=work --intent=outcome --past=the-fool --present=the-magician --future=the-high-priestess --state-dir="$state_dir"
 ```
 
-Pass `--status=<key>` for a love reading and `--expansion=<key>` to include the fourth-card follow-up. The preview uses exactly the selected local release. Missing required content yields the Thai unavailable-answer message and record/field diagnostics. A valid incomplete draft can be imported. Reader confirmation and publication use separate readiness rules.
+Pass `--status=<key>` for a love reading and `--expansion=<key>` to include the fourth-card follow-up. The preview uses exactly the selected local release. The CLI prints release-derived control characters as visible Unicode escapes and preserves ordinary Thai and Unicode text. Missing required content yields the Thai unavailable-answer message and record/field diagnostics. A valid incomplete draft can be imported. Reader confirmation and publication use separate readiness rules.
 
 An identical release ID and equivalent JSON report `already loaded`. If data differs, choose a new release ID. Import reads its input at the provided path. Keep the state directory and private inputs outside version control.
 
--- a/backend/docs/knowledges/features/master-data.md
+++ b/backend/docs/knowledges/features/master-data.md
@@ -98,9 +98,9 @@
 - the schema and seed tests in `tools/seed-build/tests/d1/` (scenario A2, scenario 27 and the seed load equality);
 - once plan p2 is merged, the `client` crate's `client/tests/d1_master_data_sql.rs`, which runs the Worker's own SQL constants and parse code. `make test-d1` reaches it through the prerequisite line `test-d1: test-d1-read`.
 
-The full run takes about 2 minutes and needs Node.js and `npx wrangler`.
+Run the full suite serially with the installed Wrangler. Runtime depends on the machine and the selected suite.
 
-Both suites use the dev-only crate `tools/d1-local` (`D1Local`). Each test owns `backend/target/tmp/d1/<name>`, passed to `npx wrangler d1 execute --local --persist-to`, run from `admin/`. The harness panics on any argument list that contains `--remote`. This state is separate from the developer's `admin/.wrangler/state`, which `make migrate-local`, `make seed-local` and `make smoke-local` use.
+Both suites use the dev-only crate `tools/d1-local` (`D1Local`). Each test owns `backend/target/tmp/d1/<name>`, passed to `admin/node_modules/.bin/wrangler d1 execute --local --persist-to`, with `admin/` as the working directory. The harness panics on any argument list that contains `--remote`. This state is separate from the developer's `admin/.wrangler/state`, which `make migrate-local`, `make seed-local` and `make smoke-local` use.
 
 The `D1Local` API:
 
@@ -114,9 +114,9 @@
 
 Test names are letters, digits and underscores and are unique per test.
 
-To add a test to `seed-build`, add a file in `tools/seed-build/tests/d1/` and one `mod` line in `tools/seed-build/tests/d1/main.rs`. Mark each test `#[ignore = "needs npx wrangler and local D1; run with make test-d1"]`.
+To add a test to `seed-build`, add a file in `tools/seed-build/tests/d1/` and one `mod` line in `tools/seed-build/tests/d1/main.rs`. Mark each test `#[ignore = "needs pinned Wrangler and local D1; run with make test-d1"]`.
 
-CI runs `make test-d1` in the job `d1-tests` (Node 22, `wrangler@4.168.0`).
+Run `(cd admin && npm ci)` from `backend/` before the D1 tests. The `d1-tests` CI job uses Node 22 and the same locked Wrangler `4.172.1` installation.
 
 `make test-d1` also runs `make test-d1-write` (SPEC-002b): every admin write statement on a real local D1 through `admin/tests/d1_write/`, with the same `tools/d1-local` harness. The CI job `d1-tests` therefore covers it with no workflow change. `make smoke-admin-local` uses the developer state `admin/.wrangler/state`, like `make smoke-local`; it snapshots and restores that state.
 
--- a/backend/docs/deployment.md
+++ b/backend/docs/deployment.md
@@ -26,7 +26,7 @@
 | Create first owner | `make create-user EMAIL=... ROLE=owner ENV=staging` |
 | Load master data (seed) | `make seed-staging` / `make seed-prod` (`make seed-local` for dev; `make seed-build` to only build) |
 | Verify code | `make check`, `make test` |
-| D1-level SQL tests | `make test-d1` (needs Node.js and `npx wrangler`) |
+| D1-level SQL tests | `make test-d1` (needs Node.js and `npm ci` in `backend/admin`) |
 | Client SQL on real local D1 | make test-d1-read (also run by make test-d1) |
 | Local Worker smoke test | make smoke-local (migrates and seeds admin/.wrangler/state, runs client with wrangler dev, curls the GETs) |
 | Admin SQL on real local D1 | `make test-d1-write` (also run by `make test-d1`) |
@@ -61,7 +61,7 @@
 ## GitHub Actions
 
 - `.github/workflows/backend-ci.yml` (PRs and `main`, path-filtered to `backend/`): wasm `cargo check`, `cargo test`, `cargo fmt --check` and clippy with `-D warnings` on host (all targets) and wasm32. All steps block the build since 2026-11-24. CI uses the latest stable Rust, so a new clippy release can add lints; fix them in a small PR when that happens.
-- Job `d1-tests` in `backend-ci.yml`: a separate job that runs `make test-d1` on local D1 only. It uses Node 22, a pinned `wrangler@4.168.0`, and no secrets. The owner should mark it as a required check.
+- Job `d1-tests` in `backend-ci.yml`: a separate job that runs `make test-d1` on local D1 only. It uses Node 22, the `admin/package-lock.json` Wrangler installation via `npm ci`, and no secrets. The owner should mark it as a required check.
 - `.github/workflows/backend-deploy.yml`: **manual** (`workflow_dispatch`) with an environment choice. Applies migrations, then deploys admin, then client.
   - Repo secrets required: `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`.
   - Token scopes: Workers Scripts (edit), D1 (edit), Workers R2 Storage (edit), Account Settings (read).
@@ -72,7 +72,7 @@
 
 ### Local checks
 
-- `make test-d1-read` runs `client/tests/d1_master_data_sql.rs`: the Worker's own SQL constants and parse code on a real local D1. It uses an isolated state in `target/tmp/d1/client_master_data_sql` through the `d1-local` crate, and builds the seed first (`make seed-build`). `make test-d1` runs it as a prerequisite. Needs Node.js (`npx wrangler`).
+- `make test-d1-read` runs `client/tests/d1_master_data_sql.rs`: the Worker's own SQL constants and parse code on a real local D1. It uses an isolated state in `target/tmp/d1/client_master_data_sql` through the `d1-local` crate, and builds the seed first (`make seed-build`). `make test-d1` runs it as a prerequisite. Install the local toolchain with `npm ci` in `backend/admin`.
 - `make smoke-local` runs `scripts/smoke-master-data.sh`. It applies `make migrate-local` and `make seed-local` to the developer state `admin/.wrangler/state`, starts the client Worker with `wrangler dev --persist-to ../admin/.wrangler/state`, and checks status codes, headers, counts and types with curl. Needs Node.js, `worker-build` (see the prerequisite above) and the p1 seed targets. The first build can take minutes. It never touches staging or prod and does not exercise Workers Cache.
 
 ### Staging verification (owner)
--- a/backend/docs/knowledges/code-standards.md
+++ b/backend/docs/knowledges/code-standards.md
@@ -11,7 +11,7 @@
 
 - `cargo fmt --all --check`
 - `cargo clippy --workspace --all-targets --locked -- -D warnings`
-- `cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings`
+- `cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings`
 - `make check`
 - `cargo test --workspace --locked`
 
@@ -29,7 +29,7 @@
 - Layout: unit tests sit next to the code, integration tests in `<crate>/tests/`. The D1 tests of `seed-build` are in `tools/seed-build/tests/d1/`.
 
 ## 3. Conventions
-- Host-only tools live in `tools/<name>` and are excluded from the wasm32 commands (`create-user`, `seed-build`, `d1-local`).
+- Host-only tools live in `tools/<name>` and are excluded from the wasm32 commands (`create-user`, `seed-build`, `d1-local`, `knowledge-local`).
 - CLI arguments use the `--key=value` form, as in `create-user` and `seed-build`.
 - Tool errors are `Result<_, String>` printed with the tool name, followed by exit code 1.
 - Never use `#[allow]` or other lint suppression in production code, and never to get past a new lint. A lint is fixed in the code. The one documented exception is a module-level `#![allow(dead_code)]` with a reason comment in test-support modules that several test binaries of one crate share (`client/tests/support/`, `client/tests/seed_support/`, plan p2).
@@ -101,4 +101,4 @@
 
 ## Engine A local D1 checks
 
-Run `make test-d1-knowledge` for import, review, activation and preview against isolated local D1. CI runs that target through `make test-d1`. Keep the pure Engine A crate in host and wasm32 checks. The `knowledge-local` CLI is a host-only workspace member and is excluded from wasm32 check and clippy commands.
+Run `make test-d1-knowledge` for import, review, activation and preview against isolated local D1. CI runs that target through `make test-d1` after `npm ci` in `backend/admin`. Encode release-derived control characters at the CLI output boundary. Keep the pure Engine A crate in host and wasm32 checks. The `knowledge-local` CLI is a host-only workspace member and is excluded from wasm32 check and clippy commands.
--- a/backend/docs/architectures/engine-a-release-storage.md
+++ b/backend/docs/architectures/engine-a-release-storage.md
@@ -4,6 +4,6 @@
 
 The local adapter invokes the pinned Wrangler binary with a temporary private config, private SQL file and local state. An advisory lock serializes invocations against the same state directory. A batch writes one release header followed by every chunk. Text and blobs use typed hex literals and numeric values are emitted from checked integers. Failures return fixed messages and safe field diagnostics.
 
-Release edits and review transitions compare the expected revision. Evidence identifies a confirmed field by its canonical digest and retains only exact matching fields after edits or copies. Publish checks readiness and atomically verifies the reviewed content, evidence generation and expected active generation. Rollback targets a previously published release. Every switch increments the active generation, including returning to the same release ID after an intervening switch.
+Release edits and review transitions compare the expected revision. Evidence identifies a confirmed field by its canonical digest and retains only exact matching fields after edits or copies. Publish checks readiness and atomically verifies the reviewed content, evidence generation and expected active generation. Rollback decodes the previously published target and verifies its chunks, digest and release ID before switching. The switch uses the verified header and expected active generation. Every switch increments the active generation, including returning to the same release ID after an intervening switch.
 
 SPEC-003b will supply session pinning and the public intake path. SPEC-003c will supply actor authorization and network transport for revision and activation operations. Both use the release invariants above.
--- a/backend/Makefile
+++ b/backend/Makefile
@@ -28,14 +28,14 @@
 	cargo test --workspace
 
 # D1-level tests: real SQL on isolated local D1 state under target/tmp/d1 (never the dev DB, never remote).
-# Needs Node.js and wrangler (npx). Tests are #[ignore]d in `make test`; one thread keeps memory low.
+# Install Wrangler with npm ci in backend/admin. Run these ignored tests serially.
 # Plan p2 adds the prerequisite line `test-d1: test-d1-read` (client SQL on the same harness) without editing this recipe.
 test-d1: ## Run D1-level SQL tests on local D1 via wrangler (A2, scenario 27, client SQL)
 	cargo test -p seed-build --test d1 -- --ignored --test-threads=1
 
 # Runs the client master-data SQL (client/src/adapters/d1_master_data.rs) through the production
 # parse code on an isolated local D1 (target/tmp/d1/client_master_data_sql, via the d1-local
-# crate) with the real migrations and seed. Needs Node.js (npx wrangler).
+# crate) with the real migrations and seed. It uses the installed local Wrangler.
 test-d1-read: seed-build ## Run the client master-data SQL against a real local D1 (SQLite)
 	cargo test -p backend-client --test d1_master_data_sql -- --ignored --test-threads=1
 
````

## Verification

Check the edited links and run the final regression gates from `backend/`. Run the D1 targets serially and use a Cargo target directory built for the current checkout.

```sh
git diff --check
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
make -j1 test-d1
```

Expect 378 host passes, zero failures and 89 ignored local cases in the default host run. The workspace parity test checks all 1,211 vectors. The serial D1 run covers 65 legacy admin, one client, ten seed and 13 knowledge cases. Use the patched lockfile installation from Task 02. Record any repeated case and the cause of the retry before handing off to `/gb-verify`.
