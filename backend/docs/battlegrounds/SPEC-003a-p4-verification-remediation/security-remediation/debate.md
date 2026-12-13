# Local reading security remediation

## Pinned Wrangler

| Option | Security | Maintenance | Execution |
| --- | --- | --- | --- |
| Use a patched upstream Wrangler plus a portable lockfile | Resolves `ws` 8.23.1 and makes the installed graph auditable on CI and developer machines. | The release supplies compatible Miniflare and workerd packages. `npm ci` reproduces the locked graph. | Update both harnesses, the CLI version check and CI together. |
| Keep Wrangler 4.168.0 and override `ws` in npm | Could install a patched `ws`. The override bypasses the version tested by that Miniflare release. | Carries a local exception until the pin changes. | Shorter lock change with compatibility testing still required. |

Use the patched upstream Wrangler with a locked graph. The candidate installation resolves Wrangler 4.172.1, Miniflare 5.20261207.1 and ws 8.23.1. [Upstream release](https://github.com/cloudflare/workers-sdk/releases/tag/wrangler%404.172.1) · [ws advisory](https://github.com/websockets/ws/security/advisories/GHSA-37g9-w4hg-h9qr)

## Console output

| Option | Security | Maintenance | Execution |
| --- | --- | --- | --- |
| Encode terminal controls at the CLI output boundary | Bounds terminal interpretation for every preview line. | The release format, raw stored bytes and field evidence keep their identities. | One shared output change and a real CLI test. |
| Reject control characters during release parsing | Denies those characters to every consumer. | Changes existing input acceptance and can make previously stored snapshots unreadable. | Requires a compatibility and migration policy. |

Encode at the CLI output boundary. The importer and Engine A continue to treat release text as literal data.

## Rollback integrity

| Option | Security | Maintenance | Execution |
| --- | --- | --- | --- |
| Decode the target before switching with the existing guarded write | Detects a damaged target on read. The atomic switch checks the validated header and expected active generation. | Reuses the existing payload decoder and state constraints. | Adds one crate-private read method and a fault case to the existing D1 test. |
| Validate selected chunk columns using only SQL during activation | Can check chunk presence and length. The database path would need an additional mechanism for SHA-256 and JSON schema checks. | Duplicates validation rules and complicates storage. | Expands the migration or tooling surface. |

Use the existing decoder and the guarded write. Published payloads are immutable through the store.
