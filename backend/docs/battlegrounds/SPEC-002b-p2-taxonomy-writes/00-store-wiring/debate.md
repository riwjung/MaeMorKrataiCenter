# Battleground Debate Record

- **Plan**: `SPEC-002b-p2-taxonomy-writes`
- **Task**: `00-store-wiring` (how entity files plug into the single `MasterDataStore` impl)
- **Date**: 2026-11-26
- **Status**: RESOLVED
- **Note**: written by the planner without contenders; the options are mechanical and the Shared Contract limits the choice.

## 1. The Conflict / Decision Point
The Shared Contract says each entity file holds "the `MasterDataStore` method bodies for it, as an `impl` block on `D1MasterData`" and that each entity plan "overrides its own" default method. Rust allows exactly one `impl MasterDataStore for D1MasterData`, so a trait impl cannot be split across files.

## 2. Competing Options

### Option A: Inherent methods per entity file, delegated by p1's trait impl
Entity files define inherent methods (`create_category_d1`, `update_category_d1`, `delete_category_d1`, and `_mem` for the memory adapter). p1's `mod.rs` trait impl calls them.
- **Security (#1)**: No effect.
- **Technical Debt (#2)**: Trait impl in one file stays a thin table of delegations. No change to `AppPorts.master_data`.
- **Speed (#3)**: p1 writes the delegation lines once; p2 to p4 only fill bodies.

### Option B: Split the trait into per-entity traits
`AppPorts.master_data` would need a combined supertrait or several fields.
- **Security (#1)**: No effect.
- **Technical Debt (#2)**: Changes `store.rs` and `AppPorts` (a Shared Contract item owned by p1) and every handler signature.
- **Speed (#3)**: Slower, and breaks the contract's 25-method trait.

## 3. Outcome & Winning Rationale
- **Winner**: Option A.
- **Justification**: It keeps `MasterDataStore` and `AppPorts` as the contract states. The contract wording ("impl block on `D1MasterData`") is read as an inherent impl block. p2 records the exact method names and signatures in `00_OVERVIEW.md` under Cross-Plan Assumptions (A1) so the Plan Auditor can align p1's delegations.
