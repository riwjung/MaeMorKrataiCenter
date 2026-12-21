# Customer membership contract (SPEC-005)

Implemented locally under D61. Same-origin /v1/member, JSON, no-store. The gateway has a fixed client service destination. The browser sends a host-only session cookie. Reject cross-origin mutations. Provider registration and deployment are separate steps.

| Method and suffix | Behavior |
|---|---|
| GET /session | 200 with providers (array of configured line or google) and member (null or id, provider, display_name). |
| POST /login/{provider} | Same-origin form. Redirect to the configured provider. |
| GET /callback/{provider} | Validate the code exchange, then redirect to /account/ or /account/?login=failed. |
| POST /logout | Revoke session and clear cookie. Return 204. |
| GET /history | Return items and next_cursor (opaque string or null). Optional cursor query. Each item has id, category, question_type, started_at, expires_at and expanded. Times are Unix seconds. |
| POST /history/{id} | JSON body with member_id to check the displayed account, plus Authorization Bearer with the current reading proof. Return 204 after an explicit save. |
| GET /history/{id} | Return the same Saved JSON envelope as the existing single reading GET without a bearer. |
| DELETE /history/{id} | Delete the underlying owned reading. Return 204. |

Lists include at most 20 entries in descending order of original start time and reading ID. Saved results expire 30 days from the original start. Repeated saves preserve the deadline. Deletion also removes the guest result.

Errors return request_id, code and message. Private calls require the current session. Return 401 on session loss, 403 on origin or session mismatch, 404 on unavailable or foreign readings, 429 on throttling and 503 on failure. Never accept a caller-supplied member ID as authority. Provider state, secret and callback credentials stay out of the customer UI.
