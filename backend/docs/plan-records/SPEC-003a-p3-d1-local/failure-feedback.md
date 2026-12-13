# SPEC-003a p3 verification feedback

- **Date** 2026-12-10
- **Verdict** FAIL

| Finding | Evidence | Remediation check |
| --- | --- | --- |
| A03 terminal output injection | `src/main.rs:109` writes accepted release text directly to the terminal. | Encode terminal controls on console output. Test baseline and expansion text with regular Thai and Unicode preserved. Keep the stored release and evidence bytes stable. |
| A06 vulnerable local dependency | Pinned Wrangler `4.168.0` resolves `ws` `8.21.0` via Miniflare. GHSA-37g9-w4hg-h9qr rates this High. | Update to a pinned Wrangler tree with a patched `ws`, verify the resolved version, and align the CLI check, CI installation and local setup documentation. Re-run D1 with the patched toolchain. |
| A08 rollback target integrity | `src/activation.rs:62` switches on a published header before `src/storage.rs:213` checks the target payload. | Verify the target payload before switching. Test that an invalid stored target leaves the prior active release readable. |

The [verification report](../SPEC-003a/SPEC-003a-VERIFICATION-REPORT.md) records the acceptance evidence, dependency versions and audit scope. Align the documented wasm Clippy command with the host-tool exclusion in CI as part of the next p3 update.
