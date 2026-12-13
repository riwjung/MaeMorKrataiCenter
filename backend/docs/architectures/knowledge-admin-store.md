# Admin knowledge release store architecture

> The release store of the `admin` Worker, as of plan `SPEC-003c-p3-admin-release-store`. Behavior, port table and limits: [knowledge-admin-store.md](../knowledges/features/knowledge-admin-store.md). Shared rules: [knowledge-store.md](../knowledges/features/knowledge-store.md).

## Components

```
routes (p4)
  -> dyn KnowledgeAdminStore
       -> SqlKnowledgeStore<D1KnowledgeSql> -> D1 binding DB          (Worker)
       -> SqlKnowledgeStore<LocalSql>       -> local D1 (SQLite)      (make test-d1-knowledge-admin)
       -> MemoryKnowledge                                             (host route tests)
```

| Path | Role |
| :--- | :--- |
| `admin/src/knowledge/store.rs` | The port traits. |
| `admin/src/knowledge/sql.rs` | `KnowledgeSql`, one atomic batch call, and failure classification. |
| `admin/src/knowledge/sql_store/` | `SqlKnowledgeStore<P>`: reads, writes, activation, over any `KnowledgeSql`. |
| `admin/src/adapters/d1_knowledge.rs` | `D1KnowledgeSql`: binds parameters (blobs as `Uint8Array`) and runs `D1Database::batch`. |
| `admin/src/adapters/memory_knowledge.rs` | `MemoryKnowledge`: shared planners for rules, maps for state. |
| `admin/src/adapters/readings_stub.rs` | `EmptyReadings` until p5. |
| `admin/tests/d1_knowledge/` | Real-D1 suite; `LocalSql` implements `KnowledgeSql` over `d1-local`. |

The real-D1 tests run the production orchestration because only the batch port differs between production and tests.

## Batch order

Every write is one atomic batch built by `backend-knowledge-store`:

1. guard insert (`knowledge_write_guard`, `passed` set to the predicate)
2. the changes
3. guard clear (`DELETE FROM knowledge_write_guard`)
4. audit insert (`audit_events`), last

A false guard fails the `knowledge_guard_passed` CHECK and the whole batch, audit row included, rolls back. The store then reads and plans again, at most `WRITE_ATTEMPTS = 2` batches, and returns 409 if both were rejected.

## Tables touched

| Table | Use |
| :--- | :--- |
| `knowledge_releases` | Header: state, revision, size, digest, evidence generation. |
| `knowledge_chunks` | Release bytes in chunks of at most 32 KiB. |
| `knowledge_evidence` | Confirmed field digests. |
| `knowledge_active` | The active pointer and generation. |
| `knowledge_write_guard` | Transient guard row inside a batch. |
| `audit_events` | One row per write. |

No migration was added. Plan `SPEC-003c-p3` added no external library, service or environment variable; `backend-admin` gained path dependencies on `backend-engine-a` and `backend-knowledge-store`.
