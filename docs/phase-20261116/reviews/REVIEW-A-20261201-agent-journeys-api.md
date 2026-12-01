# Adversarial review A — agent journey and API design

Document: `docs/phase-20261116/PRD-itoa-graph-query-commands.md` at `ce4b3ca28`.
Dataset: `full-graph-dataset.duckdb`, SHA-256 `d594ade2…e3ec07` (checked), opened read-only.

## 1 — Verdict

**Not ready to freeze: the PRD's numbers are right, but the reverse walk returns an incomplete caller set that an agent would trust (F-01, F-02), locations can point into files that are not the source (F-03), and the search rules leave ranking, leaf name and similarity undefined enough that two correct implementations would produce different bytes (F-06 to F-08).**

## How the evidence was produced

Views used by every query below (temporary, nothing written to the file):

```sql
create temp view n as select node_identity_key_text id, node_qualified_path_text k,
  node_input_category cat, node_item_kind_value kind, node_owner_kind_value owner,
  node_reachable_outside_crate_flag reach, node_signature_text sig from full_graph_node_rows;
create temp view e as select s.k src, t.k tgt, e.edge_relation_kind rel,
  e.site_source_file_path f, e.site_byte_start_value b, e.edge_dispatch_metadata_text disp
  from full_graph_edge_rows e join n s on s.id=e.source_node_identity_key
  join n t on t.id=e.target_node_identity_key;
create temp view c as select * from e where rel='Calls';
```

Search simulation `SEARCH(tokens)`: my reading of section 2.2, used for every search result below. The choices marked (assumed) are not in the PRD; they are findings F-06 to F-08.

```sql
with nn as (select k, lower(string_split(k,'::')[-1]) leaf, reach, sig from n),   -- leaf: last '::' segment (assumed)
t as (select unnest(?::varchar[]) tok),                                           -- query split on whitespace and '::', lowercased
m as (select nn.*, case when leaf=tok then 1
    when length(tok)>=3 and contains(lower(k),tok) then 2                         -- case-insensitive (assumed)
    when length(tok)>=3 and contains(lower(coalesce(sig,'')),tok) then 3
    when jaro_winkler_similarity(leaf,tok)>=0.85 then 4 end cls,                   -- DuckDB's function (assumed)
    jaro_winkler_similarity(leaf,tok) sim from nn cross join t)
select k, count(*) toks, min(cls) best, max(sim) sim from m where cls is not null group by k
order by toks desc, best, coalesce(any_value(reach),false) desc, length(k), k;    -- best = min class, NULL reach = false (assumed)
```

## Agent first questions (question 1)

Each row is `SEARCH` on the dataset. "OK" means a useful exact key is in the first 10 rows.

| # | Query | Total | Outcome within 2 calls |
| --- | --- | --- | --- |
| 1 | `fromat` | 2 | OK. `Buffer::format` first (0.95), `u128::from` second (0.933). |
| 2 | `Bufer` | 14 | OK. Struct `Buffer` first; 13 associated types follow. |
| 3 | `format integer to string` | 37 | OK. `Buffer::format` first (2 tokens), trait `Integer` second. |
| 4 | `Sealed::write` | 29 | OK for the trait method (first). The `u128` impl is not in the first 10. |
| 5 | `write u128` | 29 | OK. `<u128 as private::Sealed>::write` first. |
| 6 | `write` | 14 | Misled: first row is `MaybeUninit<T>::write` in `core`; `u128`, `i128`, `isize`, `usize` impls are cut (F-06, F-10). |
| 7 | `i8 write` | 15 | Misled: builtin `i8` first, `core` method second; the wanted impl is 4th and cannot be isolated (F-09). |
| 8 | `impl Sealed for u128` | 64 | Misled: first row is the macro call `impl_Integer!(i128, u128)`; `for` matches `Buffer::format` (F-09). |
| 9 | `u64` | 16 | Partly: builtin `u64` first; the two `u64` impl functions are rows 8 and 10. |
| 10 | `src/lib.rs` | 90 | Dead end: 40 matches are beyond `--limit 50` and there is no paging (F-10). |
| 11 | `what breaks if I change DECIMAL_PAIRS` | 3 | Search OK (`DECIMAL_PAIRS` first, builtin `i8` second by a rounding accident, F-07). The next call answers "0 callers" for a static read at 38 sites: wrong answer (F-02). |
| 12 | `who calls divmod100` | 1 | OK, then callers work. |
| 13 | `decimal pairs` | 3 | OK only if substring match is case-insensitive (F-08). |
| 14 | `div_rem` | 1 | OK. |
| 15 | `Buffer::new` | 39 | OK. `Buffer::new` first. |
| 16 | `digit count`, `lookup table` | 0 | Honest empty result; entry points are the only lead (F-20). |
| 17 | who uses `Buffer` / who implements `Integer` | n/a | Dead end: no command reads `UsesType` or `Implements` (F-02). |
| 18 | blast radius of `mulhi` | n/a | Wrong answer: misses `<i128 as private::Sealed>::write` (F-01). |

## 2 — Findings

### F-01 — blocker — the reverse walk drops callers at every node that has at least one stored caller

**PRD:** "`boundaries` lists every reached node with no further caller, with one typed reason" (2.4); V-04: "one boundary on the last, `impl_member_dispatch_not_recorded`".

**Evidence.** A boundary is raised only at a dead end. An impl member with one stored caller is passed through as if its caller list were complete.

```sql
select src from c where tgt='itoa::src/lib.rs::<u128 as Unsigned>::fmt';
-- itoa::src/lib.rs::<u128 as private::Sealed>::write          (1 row)
select tgt, json_extract_string(disp,'$.dispatch_kind') from c
 where src='itoa::src/lib.rs::<i128 as private::Sealed>::write' and tgt like '%fmt';
-- itoa::src/lib.rs::Unsigned::fmt | trait_path_method
```

Source `src/lib.rs` line 170, inside `impl private::Sealed for $Signed`: `offset += Unsigned::fmt(self.unsigned_abs(), …)`. So `<i128 as Sealed>::write` does call `<u128 as Unsigned>::fmt`, but the edge is stored against the trait method. V-04 therefore freezes a blast radius for `mulhi` that omits `<i128 as private::Sealed>::write`, with no boundary at hop 2 where it is lost.

Seven impl members have a stored caller and so never get a boundary:

```sql
select k, (select count(distinct src) from c where tgt=n.k) callers from n
 where owner='Impl' and k in (select tgt from c) and not coalesce(reach,false);
-- <u8|u16|u32|u64|u128 as Unsigned>::fmt (1 each), <i64|u64 as private::Sealed>::write (1 each)
```

The same rule hides external callers of a public item that is also called inside the crate:

```sql
select k, (select count(distinct src) from c where tgt=n.k) from n where reach and k in (select tgt from c);
-- itoa::src/lib.rs::Buffer::new | 2
```

**Change.** Make incompleteness a property of every node in the walk (the start entity included), not of dead ends: each reached node carries `caller_gaps` (a set, possibly empty) of `public_entry_point` and `impl_member_dispatch_not_recorded`, whatever its stored caller count. V-04 must expect the gap on `<u128 as Unsigned>::fmt` (hop 2) as well as on hop 3. Add a check: every reached node that is reachable or an impl member of a trait carries its gap.

### F-02 — blocker — "0 callers / `no_recorded_callers`" for items that are used through other relations

**PRD:** "`no_recorded_callers` | Any other node with no stored caller." (2.4); "Walks over `uses_type` or `reads` … " (Out of scope); phase ReadMe: "an empty result is not proof that code is unused."

**Evidence.** Inbound non-call, non-contains edges of local nodes with no inbound call:

```sql
select n.kind, n.owner, count(*) nodes,
  sum((select count(*) from e where tgt=n.k and rel not in ('Calls','Contains'))) other_in
from n where cat='LocalItem' and k not in (select tgt from c) group by all;
-- Static/CrateRoot 1 node 38 | Trait/CrateRoot 2 nodes 21 | Trait/Module 1 node 15 | MacroDefinition 3 nodes 15
-- AssociatedConstant/Impl 12 nodes 41 | AssociatedType/Impl 12 nodes 31 | Struct 1 node 3 | Constant 5 nodes 5 …
select rel, count(*), count(distinct src) from e where tgt='itoa::src/lib.rs::DECIMAL_PAIRS' group by all;
-- Reads 38 rows from 6 sources | Contains 1
select rel, count(*) from e where tgt='itoa::src/lib.rs::Integer' group by all;
-- Implements 12 | UsesType 4 | Contains 1
```

"What breaks if I change `DECIMAL_PAIRS`" gets 0 rows and `no_recorded_callers`. The search candidate does show the edge counts, but no command lists those edges, and the PRD's fallback ("The DuckDB file can be queried directly") needs the 823-character JSON identity keys. This is the one cut an agent cannot work around.

**Change.** Add `--relation-kind` (default `calls`) to the two walks, as the PRD's own "Open" section proposes; it needs no producer change. If that stays out, then at minimum: replace `no_recorded_callers` on a node with other inbound relations by `not_reached_by_calls` carrying the inbound count per relation, and add a check that `no_recorded_callers` is emitted only when every inbound count except `contains` is 0.

### F-03 — major — file and byte range point into macro expansion text, not source

**PRD:** "call site (file and byte range)" (2.3); "definition file and byte range (and the generating macro call site when a macro wrote it)" (2.2).

**Evidence.**

```sql
select regexp_replace(f,'[0-9a-f]{64}','<H>'), count(*) from c group by all;
-- .parseltongue/macro-source/<H>/expanded.rs 136 | src/lib.rs 52 | src/u128_ext.rs 9
select node_source_relative_path p,
  regexp_replace(json_extract_string(node_identity_key_text,'$.occurrence_identity.source_file_path'),'[0-9a-f]{64}','<H>') idp, count(*)
from full_graph_node_rows where node_input_category='LocalItem' group by all;
-- src/lib.rs | src/lib.rs 44 ; src/lib.rs | .parseltongue/macro-source/<H>/expanded.rs 45 ; src/u128_ext.rs | src/u128_ext.rs 1
```

136 of 197 call sites, and the byte ranges of 45 of 90 local nodes, are offsets in `expanded.rs`. For those 45 nodes the column `node_source_relative_path` still says `src/lib.rs` (for example `<u128 as private::Sealed>::write` has range `[352,555]`), so "definition file and byte range" built from the column and the range is a wrong location an agent would open. V-02 only covers sites in `src/lib.rs`, so no check sees this. Whether `expanded.rs` exists on an agent's disk: unverified.

All 136 expansion sites do carry a source origin:

```sql
select json_extract(disp,'$.expansion_source_origin') is not null, count(*) from c where f like '.parseltongue/%' group by all;
-- true | 136
```

**Change.** Define one location object: `file`, `byte_start`, `byte_end`, `text_kind` (`source` or `macro_expansion`), and for `macro_expansion` the `origin` first and last token (file, range, `definition` or `invocation`) taken from `expansion_source_origin`. State that an expansion range must never be applied to a source file. Add a journey check on a macro-written caller (hop 3 of V-04 is one).

### F-04 — major — boundary reasons are not mutually exclusive and one is false for inherent impls

**PRD:** "with one typed reason" (2.4); "`impl_member_dispatch_not_recorded` | The node is an impl member"; V-06: "reason `public_entry_point`".

**Evidence.**

```sql
select count(*) from n where reach and owner='Impl' and k not in (select tgt from c);
-- 15   (12 impl MAX_STR_LEN constants, <Buffer as Clone>::clone, <Buffer as Default>::default, Buffer::format)
```

15 nodes satisfy both of the first two reasons; the PRD gives no precedence, and V-06 silently picks one. `Buffer::format` and `Buffer::new` have owner kind `Impl` but belong to an inherent impl, where no trait dispatch exists. The node row has no trait-or-inherent fact (`json_keys(node_payload_json_text)` lists 14 keys, none about the impl's trait), so the stated rule would either assert a false reason or need to parse `<T as Trait>` out of the key text.

**Change.** Reasons become a set per node (see F-01). Name the rule that separates trait impls from inherent impls and its data source; if it is the key text, say so and mark it as derived. `hop_limit_reached` moves out of the per-node reasons (F-11).

### F-05 — major — J1 ends in a dead end with no next step

**PRD:** "callees of `private::Sealed::write` | 0 calls. It is a trait method; the graph does not link it to its 12 impl members." (section 1); "Each answer has to give it the exact key for the next call … or the agent goes back to grep."

**Evidence.** The boundary names a reason and nothing else. The data an agent needs next is present, at type level only:

```sql
select count(*) from e where rel='Implements' and tgt='itoa::src/lib.rs::private::Sealed';   -- 12
```

`SEARCH(['sealed','write'])` returns the trait method and all 12 impl members (29 matches, the 13 with two tokens first), so a route exists, but the response does not point to it.

**Change.** The `trait_method_impls_not_recorded` boundary carries the trait key, the count of stored `implements` edges to it, and a `suggested_search` string, labelled as a name search, not a graph fact. Same for `impl_member_dispatch_not_recorded` (suggest the trait method). Add both to V-03 and V-04.

### F-06 — major — ranking puts a `core` item first and is not fully defined

**PRD:** "Order: tokens matched (more first), best class, reachable outside the crate first, shorter key first, key." (2.2); "The ranking is a selection aid".

**Evidence.**

```sql
select count(*) from n where reach is null;   -- 83 of 173 (every external, builtin, crate-root and file-area node)
```

`SEARCH(['write'])`, first rows: `MaybeUninit<T>::write` (ExternalDefinition), `…private::Sealed::write`, `<i8 …>::write`, `<u8 …>::write`, … The first row is the `core` method only because its key is shortest. With NULL sorted after false the first row changes to the trait method; the PRD does not say which. V-07 fixes counts but not this order. Rows 11 to 14, cut by the default limit, are the `i128`, `u128`, `isize` and `usize` impls. `SEARCH(['u64'])` likewise puts builtin `u64` first.

"Best class" is undefined when tokens match in different classes (minimum, sum, per-token list?). Key length as a tie-break ranks by type-name length (`i8` before `u128`), which carries no meaning.

**Change.** State NULL handling. Insert input category before key length: local item, then external, then builtin. Define best class as the minimum over matched tokens and add the sum of classes as the next key. Freeze the complete order of V-07 and of one multi-token query.

### F-07 — major — similarity is underspecified, unused in the order, and decides a match on float rounding

**PRD:** "4 similar leaf name (Jaro-Winkler at least 0.85)"; candidate holds "`match_class`, `similarity`".

**Evidence.**

```sql
select format('{:.20f}', jaro_winkler_similarity('i8','i'));   -- 0.85000000000000008882
```

`SEARCH` of `what breaks if I change DECIMAL_PAIRS` returns builtin `i8` as row 2 because the token `i` scores 0.85 plus rounding error; another Jaro-Winkler implementation or operation order can give 0.8499… and drop the row. Prefix scale, prefix cap, case folding and the library are not stated. Similarity is not in the order: in V-01 `format` (0.95) beats `from` (0.933) only through the reachable flag. `similarity` has no defined value for classes 1 to 3, nor `match_class` for a multi-token match.

**Change.** Pin the algorithm (prefix scale 0.1, cap 4, on lowercased text) and compare on a value rounded to 3 decimals. Class 4 needs a token of at least 3 characters. Add similarity (descending) to the order within class 4. `similarity` is null outside class 4. Replace `match_class` by a per-token list `{token, class, similarity}` plus `unmatched_tokens` at document level.

### F-08 — major — "leaf name" is not a stored fact and is undefined for 17 keys

**PRD:** "1 exact leaf name" (2.2); V-13: "an exact search for its leaf name lists it"; 2.5: "the search result for the key's leaf name".

**Evidence.** No column holds a leaf name (`describe full_graph_node_rows`: 11 columns, none of them a name). Taking the last `::` segment:

```sql
select count(*) from n where regexp_matches(string_split(k,'::')[-1], '\s');   -- 17
-- e.g. 'const _ #impl_Integer!(i8, u8)', '{self, MaybeUninit}' (from 'use core::mem::{self, MaybeUninit}'),
--      'impl_Integer_size!(isize as i16 #[cfg(target_pointer_width = "16")])'
```

The query is split on whitespace, so class 1 can never match these 17 leaves. Case folding is unstated: tokens are lowercased, leaves are not (`Buffer`, `MAX_STR_LEN`, `DECIMAL_PAIRS`); V-09 only holds if the comparison folds case. V-13 does not state a limit: with the default 10, 11 keys are not listed by a search for their own leaf (ranks 11 to 14: the `i128`, `u128`, `isize`, `usize` members of `write`, `Buffer`, `MAX_STR_LEN`; measured by running `SEARCH` on all 173 leaves).

**Change.** Define leaf name by rule (text after the last `::` outside `<…>`, `(…)`, `{…}`), define case folding for classes 1 to 3, and say what class a leaf with whitespace can match. Rewrite V-13 as "with `--limit 50`", or as "the key is in the result set before truncation".

### F-09 — major — substring matching and OR semantics let filler words outrank the target

**PRD:** "split on whitespace and `::` into lowercase tokens"; "2 substring of the qualified path"; "Classes 2 and 3 need a token of at least 3 characters."

**Evidence.** `SEARCH(['impl','sealed','for','u128'])`: 64 matches; row 1 is `itoa::src/lib.rs::impl_Integer!(i128, u128)` (tokens `impl`, `u128`), ahead of `<u128 as private::Sealed>::write`; `for` matches `Buffer::format` by substring. `SEARCH(['i8','write'])`: 15 matches, builtin `i8` first; `i8` has 2 characters, so `<i8 as private::Sealed>::write` matches one token only and is 4th, level with the other 13 `write` nodes. Every local key contains `itoa`, `src` and `lib`, so any of those tokens matches 90 nodes.

**Change.** Class 2 matches whole path segments or identifier words first (a new class above raw substring). A token of 1 or 2 characters may match an exact path segment or the self type inside `<… as …>`. Document the OR semantics in the response through `unmatched_tokens` (F-07).

### F-10 — major — the "too many" answer gives counts but no way to act on them

**PRD:** "many candidates come with a count per name and kind, so the agent narrows" (J3); "`--limit` defaults to 10, at most 50"; "paging cursors" out of scope.

**Evidence.** For `write` the groups are (`write`, AssociatedFunction, Impl) 12, (`write`, AssociatedFunction, Trait) 1, (`write`, none, none) 1. No command takes a kind or owner filter, and the group of 12 does not show what distinguishes its members (the self type). `SEARCH(['src/lib.rs'])` has 90 matches, 40 of them beyond the maximum limit.

**Change.** Either add `--item-kind` and `--owner-kind` filters to search, or have each group carry the distinguishing path segments (`i8, u8, …`) and a ready query. State that matches beyond 50 are unreachable in this phase and report it as `unreachable_match_count`.

### F-11 — major — `via` is singular and `hop_limit_reached` contradicts the boundary definition

**PRD:** "Each caller is reported once, at its lowest hop, with the key it calls (`via`)"; "`boundaries` lists every reached node with no further caller"; "`hop_limit_reached` | Callers exist beyond the last hop; their count is given."

**Evidence.** A breadth-first walk from each of the 173 nodes finds 5 (start, caller) pairs where the caller calls two nodes of the previous hop, for example start `[T]::get_unchecked`, caller `<u128 as private::Sealed>::write` at hop 2, via both `<u128 as Unsigned>::fmt` and `slice_buffer_to_str` (Python over `select distinct src,tgt from c`). A node with `hop_limit_reached` has further callers, so it is not "a reached node with no further caller". "Their count" does not say per node or in total, distinct callers or call rows, or whether callers already reported at a lower hop count.

**Change.** `via` is an array in key order, with call sites grouped per via. `hop_limit_reached` becomes a document-level object: `{frontier: [{key, unreported_caller_count}], total}` counting distinct callers not already in `results`. V-05 states the count's definition, not only "1".

### F-12 — major — callees: a `core` target and a trait method both look like leaves

**PRD:** "the target's own count of outgoing calls" (2.3); boundaries only for "the entity itself when it is a trait method".

**Evidence.**

```sql
select t.cat, t.owner, count(*) call_rows, count(distinct tgt) targets from c join n t on t.k=c.tgt group by all;
-- ExternalDefinition 154 rows 30 targets | LocalItem/Trait 6 rows 2 targets | LocalItem (CrateRoot, Impl, Module) 37 rows 14 targets
```

154 of 197 rows target a `core` name whose outgoing count is 0 because `core` bodies are not in the graph, and 6 rows target a trait method whose count is 0 because of BC-13. The row shows `0` for both, the same as for a real leaf such as `divmod100`. The agent learns about the trait gap only by spending a second call on the target.

**Change.** The count is null with `target_calls_unknown: external_not_in_graph` for non-local targets, and each row whose target is a trait method carries `trait_method_impls_not_recorded` itself. Add the two cases to V-02 (`private::Sealed::write` row, `str::len` row).

### F-13 — major — names of `core` targets are presented as plain keys, without the proof kind or assumptions stored with them

**PRD:** "`*mut T::cast`, `[T]::as_mut_ptr`, `str::len`, `core::hint::unreachable_unchecked` (all in `core`)" (J1); row fields: "dispatch kind".

**Evidence.**

```sql
select json_extract_string(disp,'$.external_target_proof_record.external_definition_path_claimed_flag') claimed,
       json_extract_string(disp,'$.external_target_proof_record.external_site_proof_kind') proof, count(*) from c group by all;
-- false | core_declaration_probe 133 ; false | builtin_type_member 14 ; false | use_import_names_path 7 ; null 43
select json_extract(disp,'$.core_member_lookup_evidence.lookup_assumption_values') a, count(*) from c group by all;
-- 133 rows carry an assumptions list (10 of them empty); e.g. ["source_compiles_method_resolves"] 27 rows,
-- [..., "prelude_trait_impl_unrefuted"] 5 rows; all 133 list method_probe_unread_source ["alloc","std"]
```

Every external row says the definition path is not claimed, and 123 rest on named assumptions. The proposed row drops this, so `*mut T::cast` reads as a resolved definition. The key also does not say `core`; that is only in the identity JSON (`external_crate_name`).

**Change.** A callee row to a non-local target carries `external_crate`, `proof_kind`, `assumptions` and `definition_path_claimed: false`. The PRD states that an external key is a label, not a path that can be opened.

### F-14 — major — the detail view is cut, but search does not reliably return a known key

**PRD:** "`code-entity-detail-view`: its content is in each search candidate." (Out of scope).

**Evidence.** Walk rows carry no signature, visibility or definition location, so an agent holding a key from a walk must search for it. Running `SEARCH` with each of the 173 keys as the query: 16 keys are not the first row (for example `i8::BITS`, `Clone`, `Default`, `core::mem::MaybeUninit::uninit`, `itoa::src/lib.rs::impl_Integer!(i16, u16)`, `<u8 as private::Sealed>::Buffer`), and a key query returns up to 95 matches.

**Change.** Add class 0, "query equals a key", ranked first and returned alone; extend V-13 to require it for all 173 keys. That keeps three commands.

### F-15 — minor — exit statuses and error documents are incomplete

**PRD:** exit table (2.1); "exits 3 with the search result for the key's leaf name" (2.5).

**Evidence (PRD text only).** No status for an internal failure (SQL error, panic), so it would collide with 0 to 4 or be unspecified. `--limit` out of range and a query with zero tokens (`""`, `::`) are not listed under 2. Exit 3 merges "no node" and "several nodes". The stdout document on exit 3 is not defined: whose `request`, which `schema`, and whether `results` holds candidates or callers. `--entity Buffer::format` is a unique suffix (`select count(*) from n where k like '%::Buffer::format'` gives 1) yet is rejected.

**Change.** Add exit 1 for internal failure; list limit range and empty query under 2; give the exit-3 document an `error` object with `kind` (`entity_not_found` or `entity_ambiguous`) and a `candidates` array separate from `results`. Decide whether a unique `::`-suffix is accepted, and test either way.

### F-16 — minor — common fields are named but not defined

**PRD:** "Every document carries `schema_version`, … `results`, `result_count`, `truncated` and `boundaries`"; "edge counts in and out per relation".

**Evidence.**

```sql
select distinct edge_relation_kind from full_graph_edge_rows;
-- Calls, Contains, Expands, Generates, Implements, Imports, Reads, UsesType
```

The PRD writes `calls`, `uses_type`; the file stores `Calls`, `UsesType`; the output spelling is not fixed, nor whether `contains` is counted. `truncated` has no meaning stated for the two walks (no limit exists there). `result_count` versus `total_match_count` is unstated. `boundaries` in search is unstated. Null handling is unstated for visibility (83 nulls), reachable flag (83), signature (83) and item kind (81).

**Change.** A field table per command: name, type, nullability, meaning, source column. Nulls stay null, never false or empty string.

### F-17 — minor — the contract is silent on edges without a target

**PRD:** "One row per stored `calls` edge from the entity: target `key` …" (2.3); V-14.

**Evidence.**

```sql
select edge_resolution_kind_value, count(*), count(target_node_identity_key) from full_graph_edge_rows group by all;
-- Extracted | 686 | 686
```

Nothing is hidden on itoa: all 686 edges have a target. But `target_node_identity_key` and `edge_unresolved_reason_value` are nullable, and the phase ReadMe requires unresolved reasons to be preserved. A join-based implementation would drop such a row silently.

**Change.** Define the row for a null target (`key: null`, `unresolved_reason`), and add `resolution_kind` to every row. One unit-level check with a synthetic file.

### F-18 — minor — 73 keys need shell quoting

**PRD:** "Every result row uses the qualified path as its `key`, the operand of the next call."

**Evidence.**

```sql
select count(*) filter(where regexp_matches(k,'[<>*\[\]!#(){}$`\\|&;]')) meta, count(*) filter(where contains(k,' ')) sp,
       count(*) filter(where contains(k,'"')) dq, count(*) filter(where contains(k,'''')) sq from n;
-- 73 | 65 | 6 | 0
```

Example: `itoa::src/lib.rs::impl_Integer_size!(isize as i16 #[cfg(target_pointer_width = "16")])`. Single quotes work for all 173 today; nothing guarantees that.

**Change.** State the quoting rule in the PRD and help text, and make V-13 pass each key through a shell, not through an argument vector.

### F-19 — minor — V-09 miscounts the associated types

**PRD:** "ahead of the 12 associated types named `Buffer`" (V-09).

**Evidence.**

```sql
select count(*) from n where kind='AssociatedType' and string_split(k,'::')[-1]='Buffer';   -- 13 (12 impl, 1 trait)
```

**Change.** "13 associated types (12 impl members and the trait's)".

### F-20 — minor — entry points: selection rule missing, and 13 of 19 are one constant

**PRD:** "`entry_points` lists up to 20 items reachable from outside the crate" (2.2); V-08: "in key order".

**Evidence.**

```sql
select kind, owner, count(*) from n where reach group by all;
-- AssociatedConstant/Impl 12, AssociatedConstant/Trait 1, AssociatedFunction/Impl 4, Struct 1, Trait 1
```

Section 2.2 gives no order or truncation marker for more than 20. In key order `Buffer::format` is 16th, after 12 `MAX_STR_LEN` constants.

**Change.** State the order in 2.2, add `entry_point_total`, and order functions before constants (or group the 13 constants as one line with a count).

## 3 — Checked and found correct

- "173 nodes, 686 edge rows, 197 of them calls": `full_graph_dataset_info` gives 173 and 686; `Calls` has 197 rows.
- Generation digest `fdbe5e29…0eda` equals `run_generation_digest_value`.
- Q-D5: 173 of 173 qualified paths are distinct (also distinct when lowercased); longest identity key is 823 characters.
- V-01: `fromat` gives exactly `Buffer::format` then `u128::from`, both class 4.
- V-02: 5 rows in the stated order with byte starts 3256, 3256, 3322, 3368, 3421.
- V-03 and J1: `private::Sealed::write` has 0 outgoing calls.
- V-04 as stored: hops 1 to 3 from `mulhi` are `div_rem_1e16`, `<u128 as Unsigned>::fmt`, `<u128 as private::Sealed>::write`; more hops add nothing (but see F-01).
- V-06: `Buffer::format` has 0 stored callers and is reachable.
- V-07 and J3: `write` matches 14 nodes: 12 impl members, 1 trait method, 1 external.
- V-08 and J4: `digit count` matches nothing; exactly 19 nodes are reachable from outside.
- V-09: struct `Buffer` ranks first under the stated order.
- V-14: 197 call rows form 103 distinct caller and callee pairs.
- Callees order is total: no two call rows share source, site file, byte start and target.
- No call edge is a self-loop.
- "`Buffer` has 3 `uses_type` edges in": 3 `UsesType` rows from `clone`, `default` and `new`.
- No unresolved or target-less edge is hidden: all 686 rows are `Extracted` with a target.

## Not verified

- Whether `.parseltongue/macro-source/<hash>/expanded.rs` exists on disk after a run, and whether its hash is stable across directories (V-18 depends on it).
- Any behaviour of a real implementation: no command exists; all search results come from my SQL reading of section 2.2.
- V-12, V-17 to V-22 (operational checks), and the upstream itoa repository; source facts were read from the copy vendored in the repo at `crates/parseltongue-cli-dispatcher-binary/tests/pinned-itoa-source-tree`.
