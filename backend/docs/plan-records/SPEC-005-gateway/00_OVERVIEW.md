# Integration plan

- [x] 01 Guard and route member requests
- [x] NN Document operations

## Interface ledger and cross-plan assumptions

The client build produces build/worker/shim.mjs. The named service entrypoint Members accepts a Request on the customer origin. It requires env.MEMBER_ORIGIN, DB and PUBLIC_RATE_LIMITER. The public default export and scheduled handler stay on the Rust shim. Import identity, current and history per the shared contract once both modules exist.

## Proto-spec candidates

None.
