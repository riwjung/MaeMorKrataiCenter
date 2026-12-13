# Battleground debate for the Turnstile transport

- **Plan** SPEC-003b p5 verification remediation
- **Task** 04
- **Date** 2026-12-12
- **Status** RESOLVED

V003B-04 calls for a runtime destination boundary on the request that contains the Turnstile secret.

| Approach | Security | Technical debt | Speed |
| --- | --- | --- | --- |
| Allow any HTTPS destination | Encrypts transport to the selected host. An operator error can still send the secret to another host. Automatic redirects can change the destination. | Retains a broad production configuration surface. | Smallest patch. |
| Require the exact official destination and refuse redirects | Rejects an unapproved string before constructing the request. A redirect response fails verification. | Preserves the existing optional URL setting with a fail-closed guard. The fixture routes the allowlisted request to loopback in a temporary local bundle. | A local 307 test checks that the redirect target receives zero requests. |
| Remove the setting and hardcode the endpoint | Restricts the request destination when combined with redirect refusal. | Existing incorrect configuration would be ignored and would need a separate validation or migration path. | Simple runtime path with additional configuration cleanup. |

The plan uses the exact official Siteverify URL with manual redirect handling. The local smoke compiles and exercises the real transport, validates the configured URL before dispatch and checks one native loopback 307 with zero target requests. Invalid configuration and upstream failure share the existing public unavailable response.
