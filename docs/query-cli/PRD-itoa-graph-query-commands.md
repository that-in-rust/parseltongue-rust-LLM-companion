# PRD — three graph query commands for coding agents

## The answer

**This phase builds three read-only CLI commands over the DuckDB file of the accepted itoa
graph: a fuzzy search, the callees of an entity and its callers up to N hops. An agent
starts from an approximate name, gets candidates with exact keys, follows stored calls
down and up, and is told at every node where the graph is incomplete and why. The
phase is done when the production commands pass the 29 checks of section 5.**

Out of scope: every other command of the [CLI backlog](CLI-query-backlog.md), HTTP and MCP,
every other repository, and any change to the mapper, the loader or the graph.

Status on 2026-12-04: **All 3 commands and all 29 checks (V-01..V-29) are built and passing** (43/43 `parseltongue-graph-query-commands` tests, 64/64 producer itoa acceptance tests; see [SOP](SOP-itoa-graph-query-commands.md) and [LOG](LOG-itoa-graph-query-commands.md)). Workspace `cargo test` remains NOT PASS while `test_lang_items_in_sysroot` is skipped per `AGENTS.md`.

```text
input    the DuckDB file written by the loader from the accepted run's export
         generation fdbe5e29678cf49d67a28613bce3d8a37445f9e2276df595d40c097c33600eda
         173 nodes, 686 edge rows: Calls 197, UsesType 203, Reads 98, Contains 92,
         Generates 45, Implements 32, Expands 15, Imports 4
commands code-entities-search-fuzzy     approximate text  -> candidates with exact keys
         forward-callees-query-graph    exact key         -> what it calls, with call sites
         reverse-callers-query-graph    exact key, hops   -> who calls it, by hop
```

All itoa values in this file were measured on 2026-12-01 with read-only SQL and a Python
model of sections 2.2 and 2.4 on `/home/ubuntu/phase8-work/accept2/e2e-out/full-graph-dataset.duckdb`
(SHA-256 `d594ade2…ec07`). They become expected results only when frozen (section 4).

## 1 — The agent journeys

An agent does not know the graph's keys. Each answer has to give it the exact key for the
next call, say what lies behind each row, and say where the stored graph is incomplete, or
the agent trusts a wrong answer or goes back to grep.

| Journey | Agent asks | The graph answers today |
| --- | --- | --- |
| J1 find, then go down | search `fromat` (a typo) | 2 candidates: `itoa::src/lib.rs::Buffer::format`, `u128::from`. |
| | callees of `Buffer::format` | 5 calls: 4 into `core` (`*mut T::cast`, `[T]::as_mut_ptr`, `str::len`, `core::hint::unreachable_unchecked`) and `private::Sealed::write`, a trait method. |
| | callees of `private::Sealed::write` | 0 calls. The graph does not link a trait method to its 12 impl members; the answer says so and suggests the search `Sealed write`. |
| J2 find, then go up | search `mulhi`, then callers with 3 hops | `div_rem_1e16`, `<u128 as Unsigned>::fmt`, `<u128 as private::Sealed>::write`. Hops 2 and 3 are trait impl members, so their caller lists are marked incomplete: source line 170 calls `Unsigned::fmt` from every signed `write`, stored against the trait method. |
| J3 too many | search `write` | 14 candidates: 12 impl members, 1 trait method, 1 in `core`. Grouped; `i8 write` puts the `i8` member first. |
| J4 nothing | search `digit count` | 0 candidates; the answer lists the 19 items reachable from outside the crate. |
| J5 not a call | callers of `DECIMAL_PAIRS` | 0 calls, but 38 `Reads` rows from 6 functions. The answer says so, with the count per edge kind. |

## 2 — The three commands

### 2.1 Common to all three

- `--dataset-file-path PATH` is required. The file is opened with DuckDB
  `access_mode=read_only`; a run never writes to it or beside it.
- stdout holds one JSON document at exit 0 and 3, nothing otherwise. At exit 0 stderr is
  empty; otherwise it holds exactly one line that starts with the error kind.
- Every document carries `schema_version` (1), `dataset` (generation digest, node and edge
  row counts and the two export file digests, read from `full_graph_dataset_info`), the
  request as parsed without the dataset path, `results`, `result_count` and `boundaries`.
- Every key is the stored qualified path, the operand of the next call. 73 of 173 keys
  hold spaces or shell metacharacters, so the help text says: quote a key in single quotes.
- Relation kinds are written as stored: `Calls`, `Reads`, `UsesType`, `Implements`.
- Every order is total. Text compares byte-wise as UTF-8; a length is in bytes.
- A field without a stored value is `null`, never `false` or `""`.
- The output field table (name, type, nullability, meaning, source column) is written in
  the SPEC part before code, and frozen as the JSON schema.

| Exit | Meaning |
| --- | --- |
| 0 | Success, including an empty result. |
| 1 | Internal failure (query error, unexpected row shape). |
| 2 | Malformed request: unknown or repeated flag, missing operand, a query with no token, `--limit` outside 1 to 50, `--hops` outside 1 to 10. |
| 3 | `--entity` matches no node (`entity_not_found`) or several (`entity_ambiguous`). |
| 4 | The dataset is missing, not DuckDB, or lacks the loader's tables or columns. A missing file is not created. |

### 2.2 `code-entities-search-fuzzy --query TEXT [--limit N]`

- **Class 0:** a query equal to a key matches that node with class 0; it ranks first and
  the other matches follow.
- **Tokens:** the query is split on whitespace and `::`; tokens and every compared field
  are lowercased. A token matches a node in the first class it meets:

| Class | Match | Token length |
| --- | --- | --- |
| 1 | equals the leaf name, or the whole query equals it | any |
| 2 | equals an identifier word of the key (the key split on characters outside `A-Za-z0-9_`) | any |
| 3 | substring of the key | at least 3 |
| 4 | substring of the signature | at least 3 |
| 5 | Jaro-Winkler similarity with the leaf name at least 0.85, rounded to 4 decimals first | at least 3 |

- **Leaf name:** the text after the last `::` that is outside `<…>`, `(…)`, `{…}` and
  `[…]`. It is derived from the key, not stored. 23 leaf names hold other characters, such
  as `impl_Integer!(i8, u8)`; class 1 matches them through the whole query.
- **Jaro-Winkler:** prefix scale 0.1, prefix at most 4 characters. A unit test freezes
  `fromat`/`format` 0.95, `fromat`/`from` 0.9333, `format`/`from` 0.825.
- **Order:** tokens matched (more first); best class (the lowest over matched tokens); sum
  of classes; best similarity (higher first, none last); input category (local item,
  crate root and file area, then `ExternalDefinition`, then `Builtin`); reachable outside
  the crate (true, false, null); key length; key.
- **Candidate:** `key`, `match_class`, `token_matches` (token, class, similarity, which is
  null outside class 5), input category, item kind, owner kind, visibility, reachable
  flag, signature, definition location (2.5), and edge counts in and out per relation kind.
- **Document:** `unmatched_tokens`. `--limit` defaults to 10. With more matches:
  `truncated` true, `total_match_count`, and `name_groups` per leaf name, input category,
  item kind and owner kind, each with its count and its first 3 keys in order.
- **No match:** `searched_fields` (leaf name, key words, key, signature), and
  `entry_points`: the items reachable from outside the crate, functions first, then types
  and traits, then the rest, then by key; at most 20, with `entry_point_total`.
- The ranking is a selection aid, never a fact about the code.

### 2.3 `forward-callees-query-graph --entity KEY`

- One row per stored `Calls` edge from the entity: `resolution_kind`, target `key` (null with
  `unresolved_reason` when the edge has no target), target input category and item kind,
  the site location (2.5), the call source text and the dispatch kind.
- `target_out_count` counts the target's own `Calls` edges. It is null with
  `target_out_unknown: external_not_in_graph` for a target that is not a local item.
- A row to a target outside the crate carries `external_crate`, `proof_kind`, the stored
  lookup `assumptions` and `definition_path_claimed` (false on all 154 such rows of itoa):
  an external key is a label, not a file that can be opened.
- A row whose target is a trait method carries `target_gaps: [trait_method_impls_not_recorded]`.
- Order: site file, site byte start, target key.
- `boundaries` lists the entity with its gaps (2.4).

### 2.4 `reverse-callers-query-graph --entity KEY [--hops N]`

- Follows stored `Calls` edges backwards; `--hops` defaults
  to 1. Each node is reported once, at its lowest hop, with `via`: the nodes of the
  previous hop it calls, in key order, each with every call site.
- Order: hop, key.
- `boundaries` lists every node of the walk, the entity included, that has a gap. Gaps are
  a set per node, in name order, and do not depend on the node's stored edge count:

| Gap | When |
| --- | --- |
| `public_entry_point` | The node is reachable from outside the crate; callers outside it are not in the graph. |
| `trait_impl_member_dispatch_not_recorded` | An associated function whose key has the form `<T as Trait>::name` (read from the key text): calls through the trait method are stored against the trait method, not this node (BC-13). Carries the trait method's key when it is a node, and a `suggested_search`. |
| `trait_method_impls_not_recorded` | An associated function with owner kind `Trait`: its impl members are not linked to it (BC-13). Carries the count of stored `Implements` edges into the trait and a `suggested_search`. |
| `not_reached_by_calls` | No stored `Calls` edge comes in, but edges of other kinds do (except `Contains`); carries the count per kind, so 0 callers never reads as unused. |
| `no_recorded_callers` | No stored edge of any kind except `Contains` comes in, and no gap above applies. |

- `hop_limit`: `reached`, and `frontier`, the nodes of the last hop with the number of
  their callers not already reported, and the total.
- A `suggested_search` is labelled as a name search, never a graph fact.

### 2.5 Locations and operand errors

- A location is `file`, `byte_start`, `byte_end` and `text_kind`. `source` means the range
  indexes a file of the crate. `macro_expansion` means it indexes a generated
  `.parseltongue/macro-source/<digest>/expanded.rs`; then `origin` gives the first and last
  token's file, range and kind (`definition` or `invocation`) from the stored
  `expansion_source_origin`. An expansion range is never applied to a source file.
  On itoa 136 of 197 call sites and 45 of 90 local nodes are `macro_expansion`.
- A node written by a macro also carries the key of its generating macro call.
- Exit 3 writes a document with `error` (`kind`, operand) and `candidates`, the search
  result for the operand as the query. A unique suffix such as `Buffer::format` is not
  accepted as a key; its candidates give the exact key.

## 3 — How it is built

- A new crate with its own binary, next to the loader. It reads only the DuckDB file; the
  mapper, Turso store, exported JSON and loader stay untouched.
- Selection and joins run as SQL in DuckDB on the loader's tables. Classes, ranking,
  grouping, the hop walk, gaps and the response shape are pure Rust over selected rows.
- Crate name, modules and trait seams are fixed in the ARCH document before code.

## 4 — How it is proven

- **Order:** the SOP runs production on pinned itoa (map, export, load), then compares the
  generation digest, both row counts and both export file digests with the freeze. A
  mismatch is BLOCKED (producer), not a query FAIL. Only then the checks of section 5 run.
- **Expected results come from three sources, none of them the command:**
  1. The graph-producer frozen expected graph (written from source reading, in Python):
     edge sets per entity and relation kind, with source ranges, mapped to keys by the
     label rule of `test_itoa_declarations_graph_equality`.
  2. Documents for the journey checks, written by hand from source with line citations,
     frozen with the generation digest, test-only.
  3. Properties that need no oracle (section 5).
- The freeze commit must be an ancestor of the first commit of the command crate, and the
  frozen files' digests unchanged since (SOP step).
- Documents compare as parsed JSON; bytes compare only for determinism.
- Wall time and whole-process-tree peak memory are measured for every run.

## 5 — Verification criteria

Each check can fail and names its request, its expected value and its evidence. The phase
passes only when all 29 pass on one frozen executable. Requests are written without
`--dataset-file-path`.

### Journeys

| Id | Request | Must hold |
| --- | --- | --- |
| V-01 | `search --query fromat` | 2 rows, `itoa::src/lib.rs::Buffer::format` (similarity 0.95) then `u128::from` (0.9333), both class 5. |
| V-02 | `callees --entity 'itoa::src/lib.rs::Buffer::format'` | 5 rows, `source` sites in `src/lib.rs`: `*mut T::cast` and `[T]::as_mut_ptr` (byte 3256), `itoa::src/lib.rs::private::Sealed::write` (3322, `target_gaps` `trait_method_impls_not_recorded`), `str::len` (3368), `core::hint::unreachable_unchecked` (3421). The 4 `core` rows have `target_out_count` null and `definition_path_claimed` false. |
| V-03 | `callees --entity 'itoa::src/lib.rs::private::Sealed::write'` | 0 rows. One boundary, the entity: `trait_method_impls_not_recorded`, 12 `Implements` edges, `suggested_search` `Sealed write`. |
| V-04 | `callers --entity 'itoa::src/u128_ext.rs::mulhi' --hops 3` | Hop 1 `div_rem_1e16`, hop 2 `<u128 as Unsigned>::fmt` (2 sites), hop 3 `<u128 as private::Sealed>::write` (a `macro_expansion` site with its `origin` in `src/lib.rs`). Boundaries on hop 2 and hop 3, both `trait_impl_member_dispatch_not_recorded`. `hop_limit.reached` false. |
| V-05 | the same with `--hops 2`, then `--hops 10` | Hops 2: 2 rows, frontier `<u128 as Unsigned>::fmt` with 1 caller not reported. Hops 10: `results` and `boundaries` equal those of hops 3. |
| V-06 | `callers --entity 'itoa::src/lib.rs::Buffer::format'` | 0 rows. One boundary, the entity, `public_entry_point` only (an inherent impl member has no trait gap). |
| V-07 | `callers --entity '[T]::get_unchecked' --hops 2` | 7 rows at hop 1, 10 at hop 2. `<u128 as private::Sealed>::write` has `via` `<u128 as Unsigned>::fmt` and `slice_buffer_to_str`. Frontier total 2. |
| V-08 | `callers --entity 'itoa::src/lib.rs::DECIMAL_PAIRS'` | 0 rows. One boundary, the entity: `not_reached_by_calls` with `Reads` 38. |

### Search

| Id | Request | Must hold |
| --- | --- | --- |
| V-09 | `search --query write` | 10 rows: `private::Sealed::write`, then the impl members for `i8`, `u8`, `i16`, `i32`, `i64`, `u16`, `u32`, `u64`, `i128`. `total_match_count` 14; 3 `name_groups` with 12, 1 and 1 (the `ExternalDefinition` `MaybeUninit<T>::write`). |
| V-10 | `search --query 'i8 write' --limit 3` | `<i8 as private::Sealed>::write`, `private::Sealed::write`, `<u8 as private::Sealed>::write`; total 24. |
| V-11 | `search --query 'Sealed write' --limit 14` | The 13 `write` nodes of `private::Sealed`, trait method first, then `itoa::src/lib.rs::private::Sealed`; total 29. |
| V-12 | `search --query private::Sealed --limit 5`, `--query Buffer --limit 3`, `--query mulhi` | `private::Sealed` first (class 1), the next four class 2. `Buffer`: the struct, `private::Sealed::Buffer`, `<i8 as private::Sealed>::Buffer`, total 39. `mulhi`: 1 row, class 1. |
| V-13 | `search --query 'digit count'` | 0 rows, `unmatched_tokens` `digit` and `count`, 19 `entry_points` starting `<Buffer as Clone>::clone`, `entry_point_total` 19. |
| V-14 | `search --query 'itoa::src/lib.rs::Buffer::format'` | First row the key itself, class 0. |

### Errors

| Id | Request | Must hold |
| --- | --- | --- |
| V-15 | `callees --entity format` and `callers --entity Buffer::format` | Exit 3, `entity_not_found`, `candidates` first row `itoa::src/lib.rs::Buffer::format`. |
| V-16 | Per command: unknown flag, repeated `--query`, missing operand, `--query ''`, `--query '::'`, `--limit 0`, `--limit 51`, `--limit x`, `--hops 0`, `--hops 11`, no `--dataset-file-path` | Exit 2, stdout empty, one stderr line starting `malformed_request`. |
| V-17 | `--dataset-file-path` to a missing file, a text file, a DuckDB file without the tables, and one with a column removed | Exit 4, stdout empty, one stderr line; the missing file still does not exist. |

### Properties over the whole graph

| Id | Must hold |
| --- | --- |
| V-18 | Each of the 173 keys, passed through a shell in single quotes: exits 0 as `--entity` for both walks; as a query returns itself first with class 0; and its leaf name with `--limit 50` lists it (predicted 173 of 173). |
| V-19 | For every entity: callee rows and their source ranges equal oracle 1; hop-1 callers equal oracle 1; `--hops 10` equals the closure computed from oracle 1. |
| V-20 | Callee rows over all entities sum to 197 for `Calls`; hop-1 caller rows to the 103 distinct pairs and their sites to 197. Callers at hop h are a subset of those at hop h+1. |
| V-21 | Every `source` call site satisfies `source[byte_start..byte_end] == call_source_text`; every `origin` range lies inside its file. |
| V-22 | Every key in every result, `via`, boundary, candidate and entry point is a node key of the file, or is null with an unresolved reason. |
| V-23 | A test-only synthetic DuckDB file with a call cycle, two nodes with one key, and an edge without a target: the walk ends, the duplicate exits 3 `entity_ambiguous`, the edge is a row with `unresolved_reason`. |
| V-24 | Every document validates against the frozen JSON schema of `schema_version` 1. |

### Read-only, determinism, provenance, cost

| Id | Must hold |
| --- | --- |
| V-25 | Run as non-root with the file at mode 0444 in a directory at 0555: all checks pass, and after each command the file's SHA-256, size and mtime and the directory listing are unchanged. |
| V-26 | Each request twice gives equal bytes; so does a test-only copy with every row inserted in reverse order, and a file from a second production run in another directory. |
| V-27 | Every document's `dataset` equals `full_graph_dataset_info`, which equals the freeze. A test-only copy with every `itoa::` prefix renamed gives the renamed answers, and a named grep finds no frozen digest, key or count in the production crate's `src/`. |
| V-28 | Wall time and peak memory are recorded for every request. The budget is 5 times the measured release median of the slowest request; 2 s is the kill limit. |
| V-29 | `cargo fmt`, clippy with `-D warnings`, the new crate's tests and the itoa source tests pass with nonzero selected counts. The workspace gate is run and reported as AGENTS.md requires: not PASS while `test_lang_items_in_sysroot` is skipped. |

## Reference

### Decisions in force

| Id | Decision | Source |
| --- | --- | --- |
| Q-D1 | Three commands; the rest of the backlog waits. | User, 2026-12-01: keep the scope minimal. |
| Q-D2 | The commands run on the DuckDB tables. | User, 2026-11-20. |
| Q-D3 | Fuzzy search is the first command. | User, 2026-11-21: without it the first question gets zero answers. |
| Q-D4 | CLI commands with the old route names, no HTTP. | Phase ReadMe: no HTTP or MCP in this phase. |
| Q-D5 | The entity key is the qualified path. The stored identity key is JSON of up to 823 characters. | Measured, 173 of 173 unique on itoa. |
| Q-D6 | Blast radius is `reverse-callers-query-graph --hops N`, over `Calls` only. | Merged on 2026-12-01 to keep three commands. |
| Q-D7 | The missing edge from an impl member to its trait method is not added; it is a reported gap and producer backlog BC-13. | Phase ReadMe: no producer change. Assumed on 2026-12-01; the user may reverse it. |
| Q-D8 | Both walks follow `Calls` only. Other inbound edges are reported as counts per kind (`not_reached_by_calls`), so `DECIMAL_PAIRS` (38 reads) and `Integer` (12 implements, 4 type uses) never look unused. Walking them is backlog BQ-01. | User, 2026-12-01: the revised PRD with this cut. |
| Q-D9 | Gaps are reported on every node they apply to, not only where a walk stops. | Both reviews, 2026-12-01: `<u128 as Unsigned>::fmt` has 1 stored caller and misses 5. |

### Out of scope

- `dependency-edges-list-all`: 686 rows are no use to an agent at once. The DuckDB file
  can be queried directly.
- `code-entity-detail-view`: its content is in each search candidate, and a key query
  returns its node first.
- Walks over `Reads`, `UsesType` or `Implements` (BQ-01). Source text beyond the stored
  call text; a forward walk over several hops; paging
  cursors beyond 50 matches; search filters; a text format; other repositories.

### Backlog of this phase

| Id | Item | Trigger |
| --- | --- | --- |
| BQ-01 | `--relation-kind` on both walks, so an agent can walk `Reads`, `UsesType` and `Implements` (who reads `DECIMAL_PAIRS`, who uses `Buffer`). Specified in the reviewed draft at `97cc44721`. | The first agent journey that needs a non-call walk. |
| BC-13 | The impl member to trait method edge (producer backlog). | A producer phase. |

### Reviews

Two adversarial reviews of the 2026-12-01 draft (agent journeys and API; verification)
found 44 findings, 6 of them blockers; all were folded into this version. They are kept
as written, against commit `ce4b3ca28`: [review A](reviews/REVIEW-A-20261201-agent-journeys-api.md)
and [review B](reviews/REVIEW-B-20261201-verification-criteria.md).
