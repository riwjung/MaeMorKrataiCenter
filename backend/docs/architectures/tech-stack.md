# Tech stack

## Workspace crates

The Cargo workspace (`Cargo.toml`) has these members.

| Crate | Path | Target | Role |
| :--- | :--- | :--- | :--- |
| `backend-master-data` | `master-data/` | host and wasm32 | Master-data row types, read SQL and row parsers shared by both Workers (D16). It has no `worker` dependency and no `#[event(fetch)]` export. `client` re-exports its public names. |
| `backend-engine-a` | `engine-a/` | host and wasm32 | Pure reading knowledge and evaluation library. [Release validation and readiness](../knowledges/features/engine-a-release-contract.md) use Serde, serde_json, serde_path_to_error and sha2. |
| `backend-knowledge-store` | `knowledge-store/` | host and wasm32 | Pure release-store rules shared by the admin Worker and `knowledge-local`: statement batches, row decoding, write guards and audit rows ([knowledge store](../knowledges/features/knowledge-store.md)). Depends on `backend-engine-a`, Serde, serde_json and sha2. |
| `backend-client` | `client/` | wasm32 Worker, host tests | The public `client` Worker. |
| `backend-admin` | `admin/` | wasm32 Worker, host tests | The authenticated `admin` Worker. |
| `create-user` | `tools/create-user` | host | CLI that creates a user. |
| `seed-build` | `tools/seed-build` | host | Builds `seed/build/seed.sql` from `seed/*.json`. |
| `d1-local` | `tools/d1-local` | host | Dev-only harness that runs SQL on an isolated local D1 through wrangler. |

Plan `SPEC-002b-p1-foundation-read` added `backend-master-data`. It added no new library, service or environment variable.

Plan `SPEC-003c-p1-release-store-core` added `backend-knowledge-store`. It added no new external library, service or environment variable.

Plan `SPEC-003c-p3-admin-release-store` made `backend-admin` depend on `backend-engine-a` and `backend-knowledge-store` (path dependencies). It added no new external library, service or environment variable. [Admin knowledge release store](knowledge-admin-store.md) describes its use. The `make test-d1-knowledge-admin` target runs its real local D1 tests (part of `make test-d1`).

## Membership checks

Node 24 runs the client Worker membership suite with npm --prefix client run test:members. Run npm --prefix client run check:members for Biome 2.4.8.
