# Battleground Debate Record

- **Plan**: `SPEC-002b-p1-foundation-read`
- **Task**: `05_STORE_PORTS_TREE` (how p2, p3 and p4 fill `MasterDataStore` in disjoint files)
- **Date**: 2026-11-27
- **Status**: RESOLVED (written by the planner; the facts are compiler rules, not trade-offs needing contenders)

## 1. The conflict / decision point
The Shared Contract (3.1, 3.2) says each entity file holds "the `MasterDataStore` method bodies for it, as an `impl` block on `D1MasterData`", and that p1 gives every write method a default body that the entity plans override and p5 removes. Rust allows exactly one `impl MasterDataStore for D1MasterData`, so the trait methods cannot be split across entity files. Overriding a default also means editing that single block, which three parallel plans would all touch.

## 2. Competing options

### Option A: trait defaults, one trait impl edited by every entity plan
- **Security (#1)**: neutral.
- **Technical debt (#2)**: p2, p3 and p4 all edit `d1_master_data/mod.rs` and `memory_master_data/mod.rs` in parallel. That breaks Shared Contract note 16 (disjoint files).
- **Speed (#3)**: merge conflicts at execution.

### Option B: inherent methods with the trait's names, called through `Self::`
- **Technical debt (#2)**: if an entity plan deletes the inherent method, `Self::create_card` resolves to the trait method and recurses forever at run time. Silent and dangerous.

### Option C: p1 writes the single trait impl per adapter, delegating each method to a free function in the entity file; p1 creates those functions as stubs
- **Security (#1)**: neutral.
- **Technical debt (#2)**: entity plans replace only the stub bodies in their own files (`cards.rs`, `daily.rs`, ...). Removing a function is a compile error, not a recursion. The trait has no default bodies, so the compiler checks all 25 methods today. p5's cleanup becomes "no stub returns `not implemented`" (a grep), not "remove defaults".
- **Speed (#3)**: p1 writes 25 short stubs per adapter once.

## 3. Outcome and winning rationale
- **Winner**: Option C.
- **Justification**: it is the only option that keeps the contract's file ownership. The contract text is impossible as written, so this is recorded under the overview's Shared Contract issues for the Plan Auditor.
- **Signatures** (exact list in the overview Interface Ledger): D1 entity files hold `pub async fn <method>(db: &D1MasterData, ctx: &WriteCtx, ...) -> Result<T, AppError>`; memory entity files hold `pub fn <method>(store: &MemoryMasterData, ctx: &WriteCtx, ...) -> Result<T, AppError>`.
