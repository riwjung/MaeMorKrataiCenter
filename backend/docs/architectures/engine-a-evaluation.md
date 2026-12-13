# Engine A architecture

- **Implementation** [engine-a/src/evaluation.rs](../../engine-a/src/evaluation.rs) evaluates a validated `ReleaseSnapshot` from the crate's knowledge module. It selects an entire override row or one base row and reads display names from the snapshot.
- **Arithmetic** [numerical.rs](../../engine-a/src/evaluation/numerical.rs) compares exact weights and scores to three rational boundaries. A strict crossing of neutral five selects the three-card turn weights first. Exact numerator and denominator go into the trace alongside the two-decimal rounded value.
- **Presentation** Evaluation substitutes checked template tokens. Values are literal text. An optional phrase is emitted when every field in the phrase is available. The function returns typed display and trace components. Customer API orchestration and trace persistence belong to SPEC-003b.
- **Reference checks** [parity.rs](../../engine-a/src/evaluation/parity.rs) exercises the same selection and arithmetic code for all four-card vectors. Presentation tests supply synthetic complete content and assert release pinning and display order.
