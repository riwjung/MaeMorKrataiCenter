# Linking readings

D61 and the shared contract fix the storage design. A link with a unique reading ID guards concurrent claims. A duplicate result would retain private data separately and miss later expansions. An unguarded read followed by a write would race other claims and expiry. Both fail the security requirements.

Use a guarded INSERT SELECT with an owner-restricted conflict update. Cascades handle guest deletion and the existing cleanup. The index includes the immutable start second and reading ID for cursor pagination. Keep the release data and rendered stages in their existing tables. Engine A's stored fixtures check serialization drift. This requires one migration and no backfill.
