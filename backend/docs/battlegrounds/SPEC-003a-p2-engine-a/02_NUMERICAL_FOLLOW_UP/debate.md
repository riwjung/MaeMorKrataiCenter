# Engine A arithmetic and reference projection

## Options

Two independent contenders compared bounded exact arithmetic using the release's shared denominator and a rational helper or dependency. Both kept the reference projection separate from customer display. One proposed checked `i128` intermediates. The other proposed a bounded `u64` helper and also found that a general rational dependency was unnecessary.

| Priority | Phase-fixed denominator and integer comparison | General rational helper or dependency |
| --- | --- | --- |
| Security | Score and fraction bounds are checked by p1. The chosen `i128` arithmetic has ample headroom and keeps comparison separate from display rounding. | Valid exact results are possible, but denominator normalization and dependency review add paths to verify. |
| Technical debt | One weighted sum per reading. A cross-product comparison handles all three exact threshold edges. The test-only oracle projection preserves the Python condition fallback. | More general fraction operations do not serve another approved reading mode. |
| Delivery speed | Uses the existing crate and serde_json. The local prototype passed baseline, expansion and all reference vectors. | A new dependency adds lockfile and host/wasm checks. |

## Decision

Use the common denominator of the applied phase, integer sums and checked cross-products. Derive the half-up display total after selecting the level. Use the same production row selection, role and verdict functions in the parity adapter. Verify the turn condition and display order through separate expansion tests.
