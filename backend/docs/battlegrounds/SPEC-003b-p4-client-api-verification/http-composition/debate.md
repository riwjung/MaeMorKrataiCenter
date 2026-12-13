# Customer reading HTTP composition

## Options

| Priority | Add reading services to `ClientPorts` for every route | Inject reading services as a separate router extension |
| --- | --- | --- |
| Security | Each existing port constructor would supply the new state. A shared default must avoid accidentally enabling intake. | Each new route receives the same explicit composition. The legacy entry point supplies disabled services. Production can compose D1, Turnstile and AI without altering the verification on the saved-reading routes. |
| Low technical debt | Keeps one state object. Changes every store constructor and fixture even for public master-data routes. | Retains the existing router constructor and port shape. Reading state belongs to the reading routes. The common middleware still applies limits, CORS and cache policy before dispatch. |
| Delivery | Requires updating the two existing port adapters and callers. | Adds one wrapper constructor and one extension. Existing `oneshot` fixtures still exercise the router. |

Use the separate extension. Keep JSON projections in the new route module. Verify typed outcomes and configure explicit loopback provider substitutes for Worker checks. The Worker query, proof and rollout guards stay in their respective services.
