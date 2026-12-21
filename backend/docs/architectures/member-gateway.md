# Customer gateway

The client Worker keeps the Rust public entrypoint and exposes a private Members entrypoint for a service binding. A request arriving directly at the public backend cannot reach the member routes. The frontend Worker passes the original origin through its binding. Configure MEMBER_ORIGIN to the exact frontend origin without a trailing slash before enabling membership. Only local development has a default. Keep query strings and headers out of logs and tracing.

Apply migrations 0007 and 0008 through admin before enabling the binding. Set provider IDs and secrets on the backend. Register /v1/member/callback/line and /v1/member/callback/google on the selected frontend origin. Never expose secrets in build variables. For rollback, disable the UI and remove the binding. Keep the tables for expiry.

The frontend `members-local` environment names the dev binding. For HTTP development use the configured `http://localhost:3000` origin and an isolated local database. Providers remain disabled on HTTP. Run the member tests from backend with Node 24 using `npm --prefix client run test:members`. See the [browser checks](../../../frontend-client/README.md#customer-accounts-and-saved-readings).

For live login, use an HTTPS origin exactly matching the browser address. Register callbacks against this origin and configure [provider pairs](member-identity.md) privately on the backend. Keep the frontend build flag off until the backend migrations, service binding, callback redaction and provider configuration have been checked. Do not use synthetic sessions outside isolated tests. Local Wrangler HTTPS can rewrite Origin to HTTP on the internal hop. Verify the local proxy if a same-origin request returns 403. Keep the application check strict.
