# Architecture & Query-Model Red-Team Critique (Working + Broken Tiny Codebase Simulation)

- **Date:** 2026-12-11
- **Reviewers:** Independent Z.ai critiques (`glm-4.7`, `glm-5.4`) + self-audit against actual Parseltongue v2.0.3 code

---

## 1. Honest Verdict: Are Our Relationship Model & 6-Verb CLI Right?

**No — not as the primary LLM interface.** Both independent reviews (`glm-4.7` and `glm-5.4`) converged on two fundamental architectural flaws:

### Flaw A: Storage Model (Flat Edge List + Missing Canonical Nodes + Two Unjoinable Stores)
1. **No canonical `v2_nodes` table:** `v2_edges` repeats raw `owner`/`target` strings across a sparse 22-column union of 6 edge types (`guard_types_json` shoved into JSON text), while `v2_ra_symbols` uses a separate LSIF moniker ID space. Patching two ID spaces with a `v2_symbol_bridge` view is a smell.
2. **Two-store split (DuckDB vs. CBM):** Relational compiler/RA facts live in `.parseltongue/graph.duckdb` while structural call/AST traversal lives in CBM's separate DB — no single query can span both.
3. **Per-edge `features_csv` cardinality:** Build config is a property of a build (`build_id`), not each edge row; duplicating edges per feature combo forces fragile string filtering.
4. **Missing persisted `rustc` diagnostics:** On broken repos, `rustc` fails and we discard its structured JSON diagnostics (`E0382`, `E0053`), leaving only `v2_ra_diagnostics` — which is blind to borrowck (`E0382`).

### Flaw B: CLI Query Surface (The LLM Becomes the Join Engine)
- Our 6 verbs (`impls`, `lookup`, `flow`, `cfg`, `sql`, `cbm`) are a **human REPL**, not an **agent interface**.
- Every realistic Rust question spans 3–4 facets at once (trait impls + feature gates + calls + MIR lock/drop hazards + diagnostics). Splitting them across 6 commands forces 4–6 round-trip turns and makes the LLM mentally join outputs across turns.

---

## 2. Tiny 30-Line Codebase Simulation (Working vs. Broken)

### Codebase A (Working — 30 lines, `src/lib.rs`)
```rust
use std::sync::Mutex;
pub trait Codec {
    fn encode(&self, v: u32) -> Result<Vec<u8>, &'static str>;
    fn is_compact(&self) -> bool { false }
}
pub struct FastCodec { state: Mutex<Vec<u8>> }
pub struct CompactCodec;
impl Codec for FastCodec {
    fn encode(&self, v: u32) -> Result<Vec<u8>, &'static str> {
        let mut g = self.state.lock().map_err(|_| "poison")?;
        if v == 0 { return Err("zero"); }
        g.push(v as u8);
        #[cfg(feature = "audit")]
        audit_log(v)?; // lock guard g is HELD across audit_log!
        Ok(g.clone())
    }
}
impl Codec for CompactCodec {
    fn encode(&self, v: u32) -> Result<Vec<u8>, &'static str> { Ok(vec![v as u8]) }
    fn is_compact(&self) -> bool { true }
}
#[cfg(feature = "audit")]
fn audit_log(v: u32) -> Result<(), &'static str> { if v > 100 { return Err("too big"); } Ok(()) }
```

**Question:** *"Under `--features audit`, does `FastCodec::encode` hold a lock across `audit_log`, and why does `FastCodec::is_compact()` return `false`?"*

- **Today's 6-verb CLI (4–5 turns, client-side join):**
  1. `parseltongue index .` -> misses `audit_log` (default features only!)
  2. `parseltongue index --features audit .` -> re-indexes with `audit`
  3. `parseltongue impls Codec .` -> sees `FastCodec` inherits `is_compact`
  4. `parseltongue flow FastCodec::encode .` -> sees `mir_lock_guard_held` at `audit_log(v)?`
  5. `parseltongue cfg src/lib.rs .` -> confirms `audit_log` is gated by `feature = "audit"`

### Codebase B (Broken Mid-Edit — same 30 lines, `Codec::encode` changed `u32 -> u64` causing `E0053`, plus `E0382` use-after-move in `FastCodec::encode`)

- **Today's 6-verb CLI (False Confidence Trap!):**
  1. `parseltongue index .` -> `rustc` fails; falls back to `ra-overlay` / `prior-build` (`stale`).
  2. `parseltongue impls Codec .` -> returns `FastCodec` and `CompactCodec` from RA references (looks structurally healthy!).
  3. `v2_ra_diagnostics` -> shows `E0053` type mismatch, **but 0 diagnostics for `E0382`** (RA doesn't run borrowck) and `rustc`'s `E0382` error was never persisted into DuckDB!
  4. `parseltongue flow FastCodec::encode .` -> L2 MIR is unavailable because `rustc` failed.

---

## 3. The Better Agent Interface: `parseltongue card <SYMBOL>` + Persisted `rustc` Diagnostics

Collapse the primary LLM entry point from 6 verbs into **1 primary context-card verb (`parseltongue card <SYMBOL>`)**, backed by a canonical `v2_nodes` table + persisted `v2_rustc_diagnostics` (`cargo check --message-format=json` when `rustc` fails), while keeping `sql` and `cbm` strictly as power-user escape hatches:

- **On Codebase A (`parseltongue card FastCodec::encode .` or `parseltongue card Codec .`) — 1 turn instead of 5:**
  Returns a single bounded JSON card containing: definition + signature, `cfg`/feature coverage (`audit` active vs inactive), trait impls (`overrides: ["encode"]`, `inherits: ["is_compact"]`), callers/callees, inline MIR hazards (`audit_log(v)?` -> `lock_held: MutexGuard<Vec<u8>>`, `early_return: ?`), and `health: { rustc: "ok", errors: 0 }`.
- **On Codebase B (`parseltongue card Codec .`) — Zero False Confidence:**
  Returns `structural_impls` (what RA/parsing sees) side-by-side with `verified_impls: null` (rustc failed), PLUS pinned `v2_rustc_diagnostics` (`E0053` + `E0382` with exact file:line:col spans) and `l2_status: "unavailable_rustc_failed"`. The gap between structural and compiler-verified **is** the signal.
