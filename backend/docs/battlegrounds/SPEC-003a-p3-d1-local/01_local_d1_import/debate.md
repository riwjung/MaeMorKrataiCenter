# Local D1 and bounded release storage

Two contenders compared a pinned Wrangler local file batch and a host bridge that uses prepared bindings through Wrangler Platform Proxy. Direct SQLite access was also considered. Both leading options use self-contained snapshots split into bounded chunks.

| Priority | Pinned Wrangler file batch | Local binding bridge | Direct SQLite access |
| --- | --- | --- | --- |
| Security | Private temporary SQL file with exclusive 0600 permissions, a private state directory, fixed local flags and typed literals. Child output is reduced to safe errors. A private advisory lock serializes each local Wrangler invocation against one state directory. | Prepared bindings avoid SQL literal encoding. Requires a maintained stdio protocol and explicit local configuration. | Opens a different SQLite database or depends on Wrangler's internal layout. It cannot establish D1 batch behavior. |
| Technical debt | Reuses the repository's pinned tool and existing SQL file transaction precedent. The adapter owns the CLI invocation and validated row parsing. | Adds a JavaScript host bridge and state interoperability assumptions. | Adds a second persistence strategy. |
| Delivery speed | Synthetic probes proved local file rollback and one whole winner in a same-ID race. A 513-statement import round-tripped 16 MiB across fresh processes. | A practical alternative if file import cannot meet rollback or capacity requirements. State-path parity would require its own probe. | Does not satisfy the local D1 criterion. |

Use one pinned Wrangler local file batch per write. Split accepted JSON into 32 KiB chunks. The literal expansion stays within 100,000 SQL bytes per statement and the read stays under the D1 query result ceiling. Persist the accepted encoding without relying on the canonical document to fit the original input limit. On read validate length, chunk sequence and digest before parsing. Compare canonical bytes for duplicate IDs. After a failed write read the committed state and classify equality or a conflict only when a complete release is present.

The full CLI test initially exposed contention before SQL ran when two Wrangler processes opened the same state directory. A file-descriptor lock now serializes those local invocations. D1 guards still enforce revision and activation checks across separate read and write calls.

A guarded statement raises a constraint failure if a reviewed revision, evidence generation or active generation changed. The following write statements then have no committed effects. The regression tests cover the successful path, stale state and forced rollback.

[D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [D1 batch transactions](https://developers.cloudflare.com/d1/worker-api/d1-database/#batch) · [Pinned Wrangler local execution](https://github.com/cloudflare/workers-sdk/blob/wrangler%404.168.0/packages/wrangler/src/d1/execute.ts)
