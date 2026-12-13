# SPEC-003a p1 verification feedback

- **Date** 2026-12-10
- **Finding** A06 shared Rust dependency

The release contract introduces a closed Serde JSON parser and uses the existing `serde_json` `1.0.154` resolution. That version is in the affected ranges of three advisories issued on December 7–8. The standalone tool graph does not enable `raw_value`, and the new parser uses a typed document. The workspace graph enables the feature through Axum. See the [verification report](../SPEC-003a/SPEC-003a-VERIFICATION-REPORT.md#a06-dependency-inventory) for evidence and advisory scope.

Refresh the workspace resolution to a compatible patched release at or above `1.0.157`. Re-run the locked workspace suite, the Engine A and CLI tests, both Clippy targets and the dependency audit. Keep the v1 serialization and field evidence stable.
