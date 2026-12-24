# Customer sign-in, 2026-12-20

[Google OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect) describes the registered redirect URI, code exchange and identity validation. [LINE Login](https://developers.line.biz/en/docs/line-login/integrate-line-login/) and [LINE token verification](https://developers.line.biz/en/docs/line-login/verify-id-token/) describe the corresponding channel flow. Use a fixed provider configuration and validate the subject for that provider. A display name or shared email cannot link accounts.

[OWASP session guidance](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html) motivates a short-lived flow cookie, session rotation on authentication, a host-only Secure HttpOnly session cookie and server-side invalidation. The current static customer UI and API use different hosts. A same-origin Worker gateway limits where cookies travel and avoids depending on third-party cookie access. The gateway must route only the member endpoints to a fixed destination and must never cache private responses.

Deployment needs the owner's registered application and redirect URI for each provider. No provider credentials or account access were used for this review.
