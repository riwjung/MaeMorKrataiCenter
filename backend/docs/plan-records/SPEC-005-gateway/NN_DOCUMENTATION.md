# Member gateway operations

```sh
cat > docs/architectures/member-gateway.md <<'DOC'
# Customer gateway

The client Worker keeps the Rust public entrypoint and exposes a private Members entrypoint for a service binding. A request arriving directly at the public backend cannot reach the member routes. The frontend Worker passes the original origin through its binding. Configure MEMBER_ORIGIN to the exact frontend origin without a trailing slash before enabling membership. Only local development has a default. Keep query strings and headers out of logs and tracing.

Apply migrations 0007 and 0008 through admin before enabling the binding. Set provider IDs and secrets on the backend. Register /v1/member/callback/line and /v1/member/callback/google on the selected frontend origin. Never expose secrets in build variables. For rollback, disable the UI and remove the binding. Keep the tables for expiry.
DOC
```
