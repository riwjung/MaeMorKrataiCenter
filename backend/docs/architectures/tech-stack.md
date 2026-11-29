# Tech stack

## Workspace crates

The Cargo workspace (`Cargo.toml`) has these members.

| Crate | Path | Target | Role |
| :--- | :--- | :--- | :--- |
| `backend-master-data` | `master-data/` | host and wasm32 | Master-data row types, read SQL and row parsers shared by both Workers (D16). It has no `worker` dependency and no `#[event(fetch)]` export. `client` re-exports its public names. |
| `backend-client` | `client/` | wasm32 Worker, host tests | The public `client` Worker. |
| `backend-admin` | `admin/` | wasm32 Worker, host tests | The authenticated `admin` Worker. |
| `create-user` | `tools/create-user` | host | CLI that creates a user. |
| `seed-build` | `tools/seed-build` | host | Builds `seed/build/seed.sql` from `seed/*.json`. |
| `d1-local` | `tools/d1-local` | host | Dev-only harness that runs SQL on an isolated local D1 through wrangler. |

Plan `SPEC-002b-p1-foundation-read` added `backend-master-data`. It added no new library, service or environment variable.
