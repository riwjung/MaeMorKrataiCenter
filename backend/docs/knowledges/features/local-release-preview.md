# Local release import and preview

`knowledge-local` works only on a local D1 state directory on this machine. It never connects to staging or production. Knowledge changes in staging and production go through the admin API (`/v1/admin/knowledge/releases`, see `docs/knowledges/features/knowledge-release-admin-routes.md` and `../docs/api/admin/openapi.yaml` v0.4.0), with role checks, revisions and audit events.

Install the pinned Wrangler from `backend/admin/` with `npm ci`. Run the commands below from `backend/`. Create a private state directory outside the checkout.

```sh
state_dir="$(mktemp -d)"
cargo run -q --locked -p knowledge-local -- import --input=/path/to/release.json --state-dir="$state_dir"
cargo run -q --locked -p knowledge-local -- preview --release=fixture --category=work --intent=outcome --past=the-fool --present=the-magician --future=the-high-priestess --state-dir="$state_dir"
```

Pass `--status=<key>` for a love reading and `--expansion=<key>` to include the fourth-card follow-up. The preview uses exactly the selected local release. The CLI prints release-derived control characters as visible Unicode escapes and preserves ordinary Thai and Unicode text. Missing required content yields the Thai unavailable-answer message and record/field diagnostics. A valid incomplete draft can be imported. Reader confirmation and publication use separate readiness rules.

An identical release ID and equivalent JSON report `already loaded`. If data differs, choose a new release ID. Import reads its input at the provided path. Keep the state directory and private inputs outside version control.

Run `make test-d1-knowledge` for the isolated D1 tests and `cargo test --locked -p backend-engine-a` for calculation and rendering parity.

## Moving a release to the cloud
Upload the same release JSON through `PUT /v1/admin/knowledge/releases/{id}`, then submit, confirm and publish through the admin API. Real release data may be uploaded only after the measurement gate in `docs/deployment.md` ("Knowledge release admin: upload measurement gate") is met.
