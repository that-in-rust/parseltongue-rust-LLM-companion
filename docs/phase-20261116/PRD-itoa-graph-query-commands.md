# PRD — three graph query commands for coding agents

## The answer

**This phase builds three read-only CLI commands over the DuckDB file of the accepted itoa
graph: a fuzzy search, the callees of an entity and its callers up to N hops. An agent
starts from an approximate name, gets candidates with exact keys, follows recorded calls
down and up, and is told where the graph stops and why. The phase is done when the
production commands pass the 22 checks of section 5.**

Out of scope: every other command of the [CLI backlog](CLI-query-backlog.md), HTTP and MCP,
every other repository, and any change to the mapper, the loader or the graph.

Status on 2026-12-01: **PRD only. No command, test, expected result or SOP exists yet.**

```text
input    the DuckDB file written by the loader from the accepted run's export
         generation fdbe5e29678cf49d67a28613bce3d8a37445f9e2276df595d40c097c33600eda
         173 nodes, 686 edge rows, 197 of them calls
commands code-entities-search-fuzzy     approximate text  -> candidates with exact keys
         forward-callees-query-graph    exact key         -> what it calls, with call sites
         reverse-callers-query-graph    exact key, hops   -> who calls it, by hop
```

All itoa values in this file were measured on 2026-12-01 with read-only SQL on
`/home/ubuntu/phase8-work/accept2/e2e-out/full-graph-dataset.duckdb`. They become expected
results only when frozen (section 4).

## 1 — The agent journeys

An agent does not know the graph's keys. Each answer has to give it the exact key for the
next call and say what lies behind each row, or the agent goes back to grep.

| Journey | Agent asks | The graph answers today |
| --- | --- | --- |
| J1 find, then go down | search `fromat` (a typo) | 2 candidates: `itoa::src/lib.rs::Buffer::format` (similar name), `u128::from`. |
| | callees of `Buffer::format` | 5 calls: `*mut T::cast`, `[T]::as_mut_ptr`, `str::len`, `core::hint::unreachable_unchecked` (all in `core`) and `private::Sealed::write`. |
| | callees of `private::Sealed::write` | 0 calls. It is a trait method; the graph does not link it to its 12 impl members. |
| J2 find, then go up | search `mulhi`, then callers with 3 hops | hop 1 `div_rem_1e16`, hop 2 `<u128 as Unsigned>::fmt`, hop 3 `<u128 as private::Sealed>::write`. More hops add nothing: the walk stops at an impl member and never reaches `Buffer::format`. |
| J3 too many | search `write` | 14 candidates: 12 impl members, 1 trait method, 1 in `core` (`MaybeUninit<T>::write`). |
| J4 nothing | search `digit count` | 0 candidates. No name, path or signature holds those words. |

What each journey requires of the answer:

- **J1:** a candidate carries its key, kind, visibility, signature and how many edges it
  has, so the agent picks without a second call.
- **J2:** a walk names the node where it stopped and the reason (section 2.4).
- **J3:** many candidates come with a count per name and kind, so the agent narrows.
- **J4:** an empty result says what was searched and lists the crate's entry points
  (the 19 items reachable from outside the crate), so the agent has somewhere to start.

## 2 — The three commands

### 2.1 Common to all three

- `--dataset-file-path PATH` is required. The file is opened read-only; a run never writes
  to it. A file without the three loader tables fails (exit 4).
- stdout holds one JSON document; diagnostics go to stderr. No text format in this phase.
- Every document carries `schema_version`, the dataset's generation digest and row counts,
  the request as parsed, `results`, `result_count`, `truncated` and `boundaries`.
- Every result row uses the qualified path as its `key`, the operand of the next call.
- Every order is total and fixed (stated per command), so equal inputs give equal bytes.

| Exit | Meaning |
| --- | --- |
| 0 | Success, including an empty result. |
| 2 | Malformed request (unknown flag, missing operand, hops out of range). |
| 3 | The `--entity` key matches no node or more than one. |
| 4 | The dataset cannot be opened or lacks the loader's tables. |

### 2.2 `code-entities-search-fuzzy --query TEXT [--limit N]`

- The query is split on whitespace and `::` into lowercase tokens. A token matches a node
  in the first class it meets: 1 exact leaf name, 2 substring of the qualified path,
  3 substring of the signature, 4 similar leaf name (Jaro-Winkler at least 0.85). Classes 2
  and 3 need a token of at least 3 characters.
- Order: tokens matched (more first), best class, reachable outside the crate first,
  shorter key first, key. `--limit` defaults to 10, at most 50.
- A candidate holds: `key`, `match_class`, `similarity`, item kind, owner kind, input
  category, visibility, reachable flag, signature, definition file and byte range (and the
  generating macro call site when a macro wrote it), and edge counts in and out per relation.
- With more matches than the limit: `truncated` is true, `total_match_count` is given and
  `name_groups` counts the matches per leaf name, item kind and owner kind.
- With no match: `results` is empty, `searched_fields` names leaf name, qualified path and
  signature, and `entry_points` lists up to 20 items reachable from outside the crate.
- The ranking is a selection aid, never a fact about the code.

### 2.3 `forward-callees-query-graph --entity KEY`

- One row per stored `calls` edge from the entity: target `key`, target input category and
  item kind, call site (file and byte range), call source text, dispatch kind, and the
  target's own count of outgoing calls.
- Order: site file, site byte start, target key.
- `boundaries` lists the entity itself when it is a trait method (owner kind `Trait`) with
  reason `trait_method_impls_not_recorded`: its impl members are not linked to it (BC-13).

### 2.4 `reverse-callers-query-graph --entity KEY [--hops N]`

- Follows stored `calls` edges backwards. `--hops` defaults to 1, from 1 to 10. Each
  caller is reported once, at its lowest hop, with the key it calls (`via`) and every
  call site of that edge.
- Order: hop, key, site file, site byte start.
- `boundaries` lists every reached node with no further caller, with one typed reason:

| Reason | When |
| --- | --- |
| `public_entry_point` | The node is reachable from outside the crate; callers outside the crate are not in the graph. |
| `impl_member_dispatch_not_recorded` | The node is an impl member; calls through the trait method are not linked to it (BC-13). |
| `no_recorded_callers` | Any other node with no stored caller. |
| `hop_limit_reached` | Callers exist beyond the last hop; their count is given. |

### 2.5 Entity operand errors

A key that matches no node, or several, exits 3 with the search result for the key's leaf
name, so the agent can retry with an exact key. On itoa every qualified path is unique
(173 of 173), but nothing guarantees it for another crate.

## 3 — How it is built

- A new crate with its own binary, next to the loader. It reads only the DuckDB file; the
  mapper, Turso store, exported JSON and loader stay untouched.
- Selection and joins run as SQL in DuckDB on the loader's tables. Ranking ties, grouping,
  the hop walk and the response shape are pure Rust over the selected rows.
- Crate name, modules and trait seams are fixed in the ARCH document before code.

## 4 — How it is proven

- The expected result of each journey and error case is written from the DuckDB file with
  SQL, frozen with the generation digest, and kept test-only.
- A real-source test runs production end to end on pinned itoa (map, export, load) and then
  the three commands, and compares stdout, stderr and exit status exactly.
- The DuckDB file digest is equal before and after the commands. Two runs give equal bytes.
- Wall time and whole-process-tree peak memory are measured for every run.
- A query SOP with its own step labels runs the checks of section 5 and decides PASS; the
  producer's S1 to S4 do not.

## 5 — Verification criteria

Each check can fail and names its evidence. All run on a DuckDB file written by a fresh
production run of pinned itoa (map, export, load), not on a stored copy. "Frozen" means the
expected document written from SQL before the command exists (section 4). The phase passes
only when every check passes on one frozen executable.

### Journeys (exact stdout, stderr and exit status against frozen documents)

| Id | Request | Must hold |
| --- | --- | --- |
| V-01 | search `fromat` | Exit 0. 2 results, in order `itoa::src/lib.rs::Buffer::format` then `u128::from`, both class 4. |
| V-02 | callees `itoa::src/lib.rs::Buffer::format` | Exit 0. 5 rows in order `*mut T::cast`, `[T]::as_mut_ptr` (both at byte 3256), `private::Sealed::write` (3322), `str::len` (3368), `core::hint::unreachable_unchecked` (3421). |
| V-03 | callees `itoa::src/lib.rs::private::Sealed::write` | Exit 0. 0 rows. One boundary, the entity, reason `trait_method_impls_not_recorded`. |
| V-04 | callers `itoa::src/u128_ext.rs::mulhi`, hops 3 | Exit 0. `div_rem_1e16` hop 1, `<u128 as Unsigned>::fmt` hop 2, `<u128 as private::Sealed>::write` hop 3; one boundary on the last, `impl_member_dispatch_not_recorded`. |
| V-05 | the same with hops 2, then hops 10 | Hops 2: 2 rows and `hop_limit_reached` with count 1. Hops 10: the hops-3 results, unchanged. |
| V-06 | callers `itoa::src/lib.rs::Buffer::format` | Exit 0. 0 rows. One boundary, the entity, reason `public_entry_point`. |
| V-07 | search `write` | Exit 0. 10 rows, `truncated` true, `total_match_count` 14, `name_groups`: 12 impl members, 1 trait method, 1 external. |
| V-08 | search `digit count` | Exit 0. 0 rows. `searched_fields` has 3 names; `entry_points` has the 19 reachable keys in key order. |
| V-09 | search `Buffer` | The struct `itoa::src/lib.rs::Buffer` is the first row, ahead of the 12 associated types named `Buffer`. |

### Errors

| Id | Request | Must hold |
| --- | --- | --- |
| V-10 | `--entity format` (not a key) | Exit 3. stdout holds the search result for `format`, whose first row is `Buffer::format`. |
| V-11 | `--hops 0`, `--hops 11`, a missing `--query` or `--entity`, an unknown flag | Exit 2. stdout empty, one line on stderr. |
| V-12 | `--dataset-file-path` to a missing file, a non-DuckDB file, and a DuckDB file without the loader's tables | Exit 4. stdout empty, one line on stderr. The missing file is not created. |

### Properties over the whole graph

| Id | Must hold |
| --- | --- |
| V-13 | Every one of the 173 keys works as `--entity` for both walks (exit 0), and an exact search for its leaf name lists it. |
| V-14 | Callees rows summed over all 173 entities equal the 197 `calls` rows; hop-1 caller rows sum to the 103 distinct caller and callee pairs, and their sites to 197. |
| V-15 | Every key in every result, `via`, boundary and entry point is a node key of the file. |
| V-16 | Every document validates against the frozen JSON schema of `schema_version` 1. |

### Read-only, determinism, provenance, cost

| Id | Must hold |
| --- | --- |
| V-17 | The DuckDB file's SHA-256 is equal before and after all checks, and every check passes with the file mode set to read-only. |
| V-18 | Each request run twice gives equal bytes. The same requests on a file from a second production run in another directory give equal bytes. |
| V-19 | The dataset's generation digest equals the frozen `fdbe5e29...0eda`. |
| V-20 | The production crate holds no expected value: no frozen document, key or count is read or written outside the test target. |
| V-21 | Each command finishes on itoa in at most 2 s wall time (predicted 1 s; not measured), with wall time and peak memory recorded. |
| V-22 | `cargo fmt`, clippy with `-D warnings` and the tests of the new crate pass, and the workspace gates of AGENTS.md pass with the known skip. |

## Reference

### Decisions in force

| Id | Decision | Source |
| --- | --- | --- |
| Q-D1 | Three commands; the rest of the backlog waits. | User, 2026-12-01: keep the scope minimal. |
| Q-D2 | The commands run on the DuckDB tables. | User, 2026-11-20. |
| Q-D3 | Fuzzy search is the first command. | User, 2026-11-21: without it the first question gets zero answers. |
| Q-D4 | CLI commands with the old route names, no HTTP. | Phase ReadMe: no HTTP or MCP in this phase. |
| Q-D5 | The entity key is the qualified path. The stored identity key is JSON of up to 823 characters. | Measured, 173 of 173 unique on itoa. |
| Q-D6 | Blast radius is `reverse-callers-query-graph --hops N`, over `calls` only. | Merged on 2026-12-01 to keep three commands. |
| Q-D7 | The missing edge from an impl member to its trait method is not added; it is a reported boundary and producer backlog BC-13. | Phase ReadMe: no producer change. Assumed on 2026-12-01; the user may reverse it. |

### Out of scope

- `dependency-edges-list-all`: 686 rows are no use to an agent at once. The DuckDB file
  can be queried directly.
- `code-entity-detail-view`: its content is in each search candidate.
- Source text: the DuckDB file holds none; candidates give file and byte range.
- Walks over `uses_type` or `reads`, paging cursors, a text format, other repositories.

### Open

- **BC-13 first?** With the edge, J2 would reach `Buffer::format` and J1 would reach the 12
  impl members. It needs a mapper change and a new freeze of the expected graph.
- **Type users.** A struct has no callers: `Buffer` has 3 `uses_type` edges in and no
  command shows them. A `--relation-kind` option on the two walks would; not in this scope.
