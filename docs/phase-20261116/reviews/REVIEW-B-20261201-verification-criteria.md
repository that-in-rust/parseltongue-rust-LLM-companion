# Review B — verification criteria of `PRD-itoa-graph-query-commands.md`

Reviewed at commit `ce4b3ca28`, branch `research/tiny-rust-code-mapper`. Dataset: `full-graph-dataset.duckdb`, SHA-256 `d594ade2…ec07` (confirmed before and after the review; opened with `read_only=True` only). Nothing was committed, pushed or edited.

## 1. Verdict

Every count, key, order and byte offset in V-01 to V-22 matches the dataset except two (V-13 fails as written, V-09 says 12 where there are 13), but the acceptance design is not yet executable: the byte-exact oracle is undefined, the expected results are not independent of the implementation, V-22 contradicts AGENTS.md, and about half of sections 2 and 3 has no check.

## How the evidence was produced

All SQL below ran on the attached file. `PRE` stands for this prefix:

```sql
with n as (select node_identity_key_text id, node_qualified_path_text k,
                  string_split(node_qualified_path_text,'::')[-1] leaf,
                  node_input_category cat, node_item_kind_value kind, node_owner_kind_value owner,
                  node_reachable_outside_crate_flag reach, node_signature_text sig
           from full_graph_node_rows),
     c as (select s.k src, t.k tgt, e.site_source_file_path f,
                  e.site_byte_start_value b0, e.site_byte_end_value b1,
                  json_extract_string(e.edge_dispatch_metadata_text,'$.dispatch_kind') dk,
                  json_extract_string(e.edge_dispatch_metadata_text,'$.call_source_text') txt
           from full_graph_edge_rows e
           join n s on s.id = e.source_node_identity_key
           join n t on t.id = e.target_node_identity_key
           where e.edge_relation_kind = 'Calls')
```

`leaf` is my reading of "leaf name" (text after the last `::`); the PRD does not define it (finding F-06).

Search results (V-01, V-07 to V-10, V-13) and walks beyond hop 1 were computed by a Python model of sections 2.2 and 2.4 over SQL-selected rows, using DuckDB's `jaro_winkler_similarity`. Where the PRD is ambiguous I say which reading I used. Source facts were checked against the vendored pinned `src/lib.rs` (SHA-256 `e962338e…a34f`, equal to upstream at `af77385d`).

Not verified: anything that needs a production run (a second run in another directory, stability of the macro-source hashes, real wall time of the commands, how the loader stores an unresolved call).

## 2. Findings

### F-01 — blocker — V-13 fails on a correct implementation

**PRD:** "V-13 | Every one of the 173 keys works as `--entity` for both walks (exit 0), and an exact search for its leaf name lists it." and "`--limit` defaults to 10, at most 50."

**Evidence:**

```sql
PRE select leaf, count(*) c, count(*)-10 beyond_default_limit
    from n group by leaf having count(*) > 10 order by c desc;
-- ('Buffer', 14, 4)  ('write', 14, 4)  ('MAX_STR_LEN', 13, 3)
```

Three leaf names have more than 10 exact matches, so 11 keys cannot appear in a default-limit search for their own leaf name. The model lists all 173 at limit 20 and at limit 50, and misses 11 at limit 10 (the `i128`, `u128`, `isize`, `usize` members of `write` and of `Buffer`, and the `u128`, `isize`, `usize` members of `MAX_STR_LEN`). "Exact search" is also not a mode the PRD defines.

**Change:** state the request: "search `--query <leaf> --limit 50` returns the key with `match_class` 1", and define the leaf for the 23 keys of F-06. Add that `total_match_count` equals the SQL count for that leaf.

### F-02 — blocker — "exact stdout" has no defined bytes to compare

**PRD:** "compares stdout, stderr and exit status exactly"; "Frozen means the expected document written from SQL before the command exists"; "A candidate holds: `key`, `match_class`, `similarity`, item kind, owner kind, input category, visibility, reachable flag, signature, …".

**Evidence:** only `key`, `match_class`, `similarity`, `via`, `results`, `result_count`, `truncated`, `boundaries`, `schema_version`, `total_match_count`, `name_groups`, `searched_fields`, `entry_points` are named. Field names for the rest, field order, indentation, trailing newline, null rendering, number format and the stderr text are not given, so nobody can write the expected bytes before the command exists. One concrete trap:

```sql
select jaro_winkler_similarity('fromat','format')::varchar,
       jaro_winkler_similarity('fromat','from')::varchar;
-- ('0.9500000000000001', '0.9333333333333333')
```

A correct implementation that prints `0.95` fails V-01 byte-exactly.

**Change:** freeze the JSON schema first (it is what V-16 needs anyway), compare parsed JSON for equality rather than bytes, keep byte equality only for V-18. Fix `similarity` to 4 decimals. For stderr assert "exactly one line, starts with a fixed error code token", not exact text.

### F-03 — blocker — the expected results are not independent of the implementation

**PRD:** "The expected result of each journey and error case is written from the DuckDB file with SQL" and "Selection and joins run as SQL in DuckDB on the loader's tables." Phase ReadMe: "Freeze expected query results independently of the query implementation."

**Evidence:** oracle and command read the same three tables with the same engine. They share every schema misreading: the relation value is `'Calls'`, not `calls` (F-20); `reach` is NULL on 83 rows (F-10); 136 call sites are in generated files (F-08); join keys; `ORDER BY` collation; and `jaro_winkler_similarity` if the command pushes class 4 into SQL. A second, independent artifact already exists in the repo: `docs/phase-20261113/itoa-target-dataset/itoa-expected-declarations-graph-edges.json`, written from source reading by a Python builder, with `"calls": 103` grouped rows, `"edge_sites": 686`, `"nodes": 173`, `"production_input": false`.

**Change (cheap, four layers):**
1. Derive the expected callees and callers of every journey, and the all-entity closures (F-12), from the phase-20261113 frozen expected graph with a small Python script, not from the production DuckDB. Different author path, language, engine and input.
2. Check call sites against source bytes: for every site in `src/*.rs`, `source[b0:b1] == call_source_text`. I ran this for V-02: all five match (`self.bytes.as_mut_ptr().cast::<I::Buffer>()` at 3256..3299, and so on).
3. Hand-write the small documents (V-02, V-03, V-04, V-06) from source, citing lines.
4. Metamorphic checks that need no oracle: callees/callers duality at hop 1 over all pairs; `results(h) ⊆ results(h+1)`; `results(10) == results(4)`; search for any key's own leaf returns it.
Also make "before the command exists" checkable: the SOP asserts the freeze commit is an ancestor of the first commit that adds the command crate, and that the frozen files' digests are unchanged since.

### F-04 — blocker — V-22 cannot be PASS under AGENTS.md

**PRD:** "V-22 | … and the workspace gates of AGENTS.md pass with the known skip."

**AGENTS.md (Rule 3):** "The skipped test is an open defect (native sysroot timeout), not a waiver. The workspace gate is not PASS while it is skipped."

**Evidence:** the two sentences contradict; by AGENTS.md the phase can never pass V-22 while the skip exists.

**Change:** either V-22 covers only the new crate's gates plus `itoa-source-acceptance-tests` and reports the workspace gate as "run, skip listed, not PASS", or the user amends AGENTS.md. Also require a nonzero selected-test count (AGENTS.md: "A RED or GREEN claim needs a nonzero selected-test count").

### F-05 — major — V-04 freezes an answer that hides a real caller

**PRD:** "`boundaries` lists every reached node with no further caller" and V-04 "one boundary on the last, `impl_member_dispatch_not_recorded`."

**Evidence:**

```sql
PRE select tgt, count(distinct src) callers, count(*) sites from c
    where tgt = 'itoa::src/lib.rs::<u128 as Unsigned>::fmt' group by 1;
-- ('itoa::src/lib.rs::<u128 as Unsigned>::fmt', 1, 1)
PRE select distinct src from c where tgt = 'itoa::src/lib.rs::Unsigned::fmt' order by 1;
-- <i128 …>::write, <i16 …>::write, <i32 …>::write, <i64 …>::write, <i8 …>::write
```

Pinned `src/lib.rs` byte 5458: `Unsigned::fmt(self.unsigned_abs(), …)` inside the signed `write`. So `<i128 as private::Sealed>::write` calls `<u128 as Unsigned>::fmt` through the trait method, and that edge is not stored. The hop-2 node has one recorded caller, so it gets no boundary, and the agent reads its caller list as complete. The same holds for the five `<uN as Unsigned>::fmt` members.

**Change:** report `impl_member_dispatch_not_recorded` on every reached trait-impl member, whatever its recorded caller count; keep "no further caller" only for the other reasons. V-04 then expects two boundaries (hop 2 and hop 3). This reports a limit; it adds no edge.

### F-06 — major — "leaf name" is undefined for 23 keys and misleading for 3

**PRD:** "1 exact leaf name", "search result for the key's leaf name".

**Evidence:**

```sql
PRE select count(*) from n where regexp_matches(leaf, '[^A-Za-z0-9_]');   -- 23
PRE select k, leaf from n where k like '%use core::%';
-- 'itoa::src/lib.rs::use core::hint' -> 'hint'
-- 'itoa::src/lib.rs::use core::str'  -> 'str'
-- 'itoa::src/lib.rs::use core::mem::{self, MaybeUninit}' -> '{self, MaybeUninit}'
```

The 23 include `impl_Integer_size!(isize as i16 #[cfg(target_pointer_width = "16")])`, `const _ #impl_Integer!(i8, u8)` and `<file-area>`. A leaf with spaces becomes several tokens, so "exact leaf name" can never match it as one token.

**Change:** define the leaf per item kind (for `UseStatement`, `MacroInvocation`, unnamed `Constant` and file areas the leaf is the whole last segment, matched as one string), and add one check per kind.

### F-07 — major — case folding is unspecified, and V-09 depends on it

**PRD:** "The query is split on whitespace and `::` into lowercase tokens."

**Evidence:**

```sql
PRE select count(*) from n where leaf <> lower(leaf);   -- 90
```

The PRD lowercases the token but not the stored fields. Read literally, `Buffer` → `buffer` never equals the leaf `Buffer` (V-09 fails), and DuckDB gives `jaro_winkler_similarity('buffer','Buffer') = 0.8889`, which turns the struct into a class-4 match.

**Change:** state "all four classes compare against the lowercased field (Unicode simple lowercase)".

### F-08 — major — 136 of 197 call sites point into files the agent does not have

**PRD:** "call site (file and byte range)" and "Source text: the DuckDB file holds none; candidates give file and byte range."

**Evidence:**

```sql
PRE select case when f like '.parseltongue/macro-source/%' then 'macro-expanded' else f end, count(*)
    from c group by 1 order by 1;
-- ('macro-expanded', 136)  ('src/lib.rs', 52)  ('src/u128_ext.rs', 9)
```

The V-04 hop-3 site is `.parseltongue/macro-source/b9bc4da5…/expanded.rs` byte 477. For 45 generated nodes the column `node_source_relative_path` says `src/lib.rs` while the byte range in the payload is in `expanded.rs` (`<u128 as private::Sealed>::write`: `[352,555]`). "Order: site file" therefore sorts by a content hash. All 136 rows carry `expansion_source_origin` with ranges in `src/lib.rs`.

The PRD also contradicts itself: 2.3 returns "call source text", which is stored for all 197 calls (`PRE select count(*) from c where txt is null` → 0), while Out of scope says the file holds no source text.

**Change:** each site states `site_file_kind` (`source` or `macro_expansion`) and, for expansions, the origin range from the stored `expansion_source_origin`; a definition range always names the file it indexes. Add a check that every `source` site satisfies `source[b0:b1] == call_source_text`. Whether the hashes survive a run in another directory (V-18) is unverified.

### F-09 — major — boundary reasons overlap and "impl member" is not defined

**PRD:** "with one typed reason"; "The node is an impl member"; "when it is a trait method (owner kind `Trait`)".

**Evidence:**

```sql
PRE select kind, reach, count(*) from n
    where owner = 'Impl' and k not in (select tgt from c) group by all order by all;
-- ('AssociatedConstant', True, 12) ('AssociatedFunction', False, 10)
-- ('AssociatedFunction', True, 3)  ('AssociatedType', False, 12)
PRE select kind, count(*) from n where owner = 'Trait' group by 1 order by 1;
-- ('AssociatedConstant', 1) ('AssociatedFunction', 2) ('AssociatedType', 1)
```

15 nodes are both reachable and impl members; only V-06 pins the precedence, and only by its frozen document. `Buffer::format` and `Buffer::new` have owner kind `Impl` but belong to an inherent impl, where no trait dispatch exists. 12 associated types would get "calls through the trait method are not linked". Owner kind `Trait` also covers a constant and a type, which are not methods.

**Change:** state the precedence in 2.4; define trait-impl member (key form `<T as Trait>::name`, or a stored field if one exists) and restrict both dispatch reasons to `AssociatedFunction`. Add a check that names the reason for one node of each row above.

### F-10 — major — ranking rule is undefined for 83 nodes and barely tested

**PRD:** "Order: tokens matched (more first), best class, reachable outside the crate first, shorter key first, key."

**Evidence:**

```sql
PRE select count(*) filter (where reach is null), count(*) filter (where reach),
           count(*) filter (where not reach) from n;       -- (83, 19, 71)
PRE select k, length(k) from n where lower(leaf) = 'buffer' order by length(k), k limit 2;
-- ('itoa::src/lib.rs::Buffer', 24)  ('itoa::src/lib.rs::private::Sealed::Buffer', 41)
```

NULL `reach` (all `core`, builtin and file-area nodes) has no stated rank. V-09 passes with the reachable rule deleted, because the struct is also the shortest key. V-01 passes if the implementation sorts by similarity instead (0.95 before 0.9333). `similarity` is not in the order at all, so a reachable 0.86 match outranks an unreachable 0.99 one. Under the stated order the top row for `write` is `MaybeUninit<T>::write`, a `core` item.

**Change:** say NULL ranks as not reachable (or rank local before external), decide whether similarity orders class 4, and add a check where length and reachability disagree: search `MAX_STR_LEN` must list the 13 reachable constants in the stated order; search `write --limit 3` must give its exact three keys.

### F-11 — major — most of the search contract has no check

**PRD:** "2 substring of the qualified path, 3 substring of the signature", "Classes 2 and 3 need a token of at least 3 characters", "tokens matched (more first)", "split on whitespace and `::`", "`--limit` … at most 50", J2 "search `mulhi`".

**Evidence (model):** V-01 is class 4 only; V-07, V-09 rows and V-10 are class 1 only; V-08 matches nothing. `Buffer` has 39 matches (14 class 1, 6 class 2, 19 class 3) but the 10 rows shown are all class 1. No check has two tokens that both match, a `::` in the query, a 2-character token, a non-default `--limit`, or the J2 search.

**Change:** add: `mulhi` (1 row, class 1); `private::Sealed` (tests the `::` split and class 2); `Sealed write` (two tokens, 2-token rows first); `usize` (class 3 through signatures); `u8` and `as` (2-character rule); `--limit 50` on `Buffer` (39 rows, `truncated` false) and `--limit 3`.

### F-12 — major — the hop walk is only tested on a chain

**PRD:** "Each caller is reported once, at its lowest hop, with the key it calls (`via`)"; "`--hops` … from 1 to 10"; V-14 covers hop 1 only.

**Evidence:**

```sql
PRE select src, list(distinct tgt order by tgt) from c
    where tgt in (select src from c where tgt = '[T]::get_unchecked')
      and src not in (select src from c where tgt = '[T]::get_unchecked')
    group by src having count(distinct tgt) > 1 order by src;
-- 5 rows, e.g. '<u128 as private::Sealed>::write' ->
--   ['<u128 as Unsigned>::fmt', 'slice_buffer_to_str']
```

A hop-2 caller of `[T]::get_unchecked` calls two hop-1 nodes, so `via` is not single. Python walk over the same rows: 5 such rows over all entities, maximum depth 4, maximum 19 result rows, no cycle. So hops 5 to 10, cycle termination and "lowest hop" are untested, and the mulhi chain (V-04, V-05) has no fan-in.

**Change:** make `via` a sorted list. Add a journey `callers '[T]::get_unchecked' --hops 2`, and a property check: for all 173 entities, the hop-10 result set equals the closure computed from the independent oracle (F-03). Cycle handling needs a small synthetic DuckDB fixture in the test target, since itoa has none.

### F-13 — major — requirements with no check, and checks with no requirement

**Requirements of sections 2 and 3 with no check:**
- "more than one" match for `--entity` (exit 3): untestable on itoa, `select count(distinct node_qualified_path_text), count(*) from full_graph_node_rows` → `(173, 173)`.
- Reason `no_recorded_callers`: no journey names it (87 nodes qualify: `PRE select count(*) from n where k not in (select tgt from c) and not coalesce(reach,false) and coalesce(owner,'')<>'Impl'`).
- `--limit` default, maximum and out-of-range behaviour (error or clamp is not stated).
- "`entry_points` lists up to 20": 19 exist, so the cap never applies.
- "generating macro call site when a macro wrote it", "edge counts in and out per relation", "target's own count of outgoing calls": covered only if a frozen journey document happens to hold them.
- `truncated` and `result_count` on the two walks (no limit exists there; the phase ReadMe asks for "bounded" results; largest callees answer is 21 rows).
- "diagnostics go to stderr" on success (is stderr empty at exit 0?).
- Section 3: "A new crate with its own binary", "mapper, Turso store, exported JSON and loader stay untouched", "Ranking ties, grouping, the hop walk … are pure Rust", "fixed in the ARCH document before code".
- Section 4: "A query SOP with its own step labels".
- ReadMe: "No itoa-specific production cases" (see F-17).

**Checks that test nothing stated in sections 2 or 3:** V-12 "The missing file is not created"; V-18 second production run; V-21 the 2 s limit; V-13's search clause; V-09 (a consequence, not a stated rule).

**Change:** add the missing requirement or the missing check for each line; for the duplicate-key case and unresolved calls use a synthetic fixture in the test target.

### F-14 — major — the error checks are underspecified

**PRD:** "V-10 | `--entity format` (not a key) | Exit 3. stdout holds the search result for `format`"; "V-11 | … Exit 2. stdout empty, one line on stderr."; "Every document validates against the frozen JSON schema".

**Evidence:** V-10 names no command (two take `--entity`). The exit-3 document has no stated shape: a search document, or a walk document with a candidates field. V-11 has no command per case, and omits `--limit 0`, `--limit 51`, non-integer values, an empty or whitespace-only `--query` (zero tokens), a repeated flag and a missing `--dataset-file-path`. "One line on stderr" excludes a default clap usage message. V-12 omits a DuckDB file that has the three tables with wrong columns.

**Change:** list each case as command, arguments, exit status, stdout rule, stderr rule; define the exit-3 schema; run V-10 on both walks.

### F-15 — major — V-17 can pass while the command writes

**PRD:** "The DuckDB file's SHA-256 is equal before and after all checks, and every check passes with the file mode set to read-only."

**Evidence (reasoning, not run):** a hash of one file does not see a `.wal` or temp file created beside it, a copy made elsewhere and opened read-write, or any write when the tests run as root (mode bits are ignored). One hash "after all checks" also cannot say which command wrote.

**Change:** put the file with mode 0444 in a directory with mode 0555, run as non-root, and after each command compare SHA-256, size, mtime and the directory listing. Add: the command passes `access_mode=read_only` (unit test on the adapter).

### F-16 — major — V-18 misses the likely nondeterminism and may fail a correct build

**PRD:** "Each request run twice gives equal bytes. The same requests on a file from a second production run in another directory give equal bytes." and "Every document carries … the request as parsed".

**Evidence:** on 173 and 686 rows DuckDB returns an unordered `SELECT` in the same order every time, so a missing `ORDER BY` passes two runs on one file. If "the request as parsed" echoes `--dataset-file-path`, the second-directory comparison fails on a correct build. The dataset itself holds no absolute path:

```sql
select (select count(*) from full_graph_node_rows where node_payload_json_text like '%/home/%'),
       (select count(*) from full_graph_edge_rows where edge_payload_json_text like '%/home/%'
                                                     or site_source_file_path like '/%');  -- (0, 0)
```

**Change:** exclude the dataset path from the document (or echo only its digest). Add a permuted-copy test: a test-only DuckDB file with the same rows inserted in reverse order must give equal bytes. Keep the second production run as one SOP step, not a per-check condition.

### F-17 — major — V-19 and V-20 are not checks of the commands

**PRD:** "V-19 | The dataset's generation digest equals the frozen `fdbe5e29...0eda`." and "V-20 | The production crate holds no expected value: no frozen document, key or count is read or written outside the test target."

**Evidence:** V-19 as worded tests the producer, and passes with no command built. V-20 names no command or pattern, so it cannot fail. The digest is confirmed and consistent:

```sql
select run_generation_digest_value, node_row_count_value, edge_row_count_value,
       node_file_digest_sha256, edge_file_digest_sha256 from full_graph_dataset_info;
-- ('fdbe5e29…0eda', 173, 686, '22745eee…4315', '55c63d07…3d3b')
select count(distinct json_extract_string(node_payload_json_text,'$.run_generation_digest_full'))
from full_graph_node_rows;   -- 1 (same for the 686 edge rows)
```

Whether the generation digest changes when rows change is unverified.

**Change:** V-19: "every document's digest and row counts equal `full_graph_dataset_info`, which equal the frozen digest, counts and the two export file digests". V-20: a named grep over the production crate's `src/` for the digest prefix, `itoa`, `Sealed`, `Buffer`, `mulhi`, `173`, `686`, `197`; plus a renamed-copy test (test-only copy with every `itoa::` key prefix renamed by SQL; all journeys must give the renamed answers).

### F-18 — major — "fresh production run" conflicts with documents frozen from a stored copy

**PRD:** "All run on a DuckDB file written by a fresh production run of pinned itoa (map, export, load), not on a stored copy." and "measured … on `/home/ubuntu/phase8-work/accept2/e2e-out/full-graph-dataset.duckdb`."

**Evidence:** the expected values come from a stored copy; the checks must run on a new one. The only link is V-19's digest, whose coverage of row content is unverified (F-17). The phase ReadMe adds: "A query test passing does not make an unaccepted producer generation accepted."

**Change:** the SOP states the order: production run, then compare digest, both row counts and both export file digests to the freeze, then run the query checks; a mismatch is BLOCKED (producer), not a query FAIL.

### F-19 — minor — V-21's 2 s limit detects nothing

**PRD:** "Each command finishes on itoa in at most 2 s wall time (predicted 1 s; not measured)".

**Evidence:** opening the file read-only, joining the calls and reading all 859 rows took 0.031 to 0.046 s in five Python runs on this VM; a whole Python process took 0.156 s. The limit is about 50 times the work, so a per-row query loop or a quadratic walk passes. It names no request and no build profile.

**Change:** measure first, then set the limit to about 5 times the measured release-build median of the slowest listed request (`callers … --hops 10`, `search Buffer --limit 50`), and keep 2 s only as a kill limit.

### F-20 — minor — the stored relation value is `Calls`

**PRD:** "One row per stored `calls` edge".

**Evidence:**

```sql
select count(*) from full_graph_edge_rows where edge_relation_kind = 'calls';   -- 0
select count(*) from full_graph_edge_rows where edge_relation_kind = 'Calls';   -- 197
```

**Change:** write the stored value in the PRD, and say what the commands do with a `Calls` row whose `edge_resolution_kind_value` is not `Extracted` (all 686 rows are `Extracted`, so itoa cannot test it).

### F-21 — minor — V-09 counts 12 associated types; there are 13

**PRD:** "ahead of the 12 associated types named `Buffer`."

**Evidence:**

```sql
PRE select kind, owner, count(*) from n where leaf = 'Buffer' group by all order by all;
-- ('AssociatedType','Impl',12) ('AssociatedType','Trait',1) ('Struct','CrateRoot',1)
```

**Change:** "ahead of the 13 associated types (12 impl, 1 trait)".

### F-22 — minor — orders are total on itoa but the tie rules are unstated

**PRD:** "Order: site file, site byte start, target key." and "shorter key first, key".

**Evidence:** V-02's first two rows share byte 3256; `*mut T::cast` precedes `[T]::as_mut_ptr` only under byte-wise comparison (`*` 0x2A, `[` 0x5B), and the outer call then precedes the inner one (ends 3299 and 3279). `(src, f, b0, tgt)` is unique over the 197 rows (`PRE select src,f,b0,tgt,count(*) from c group by all having count(*)>1` → 0 rows), so the order is total here. "Shorter" does not say bytes or characters.

**Change:** state "byte-wise comparison of UTF-8, length in bytes".

### F-23 — minor — the Jaro-Winkler variant is not pinned

**PRD:** "4 similar leaf name (Jaro-Winkler at least 0.85)".

**Evidence:**

```sql
PRE select distinct t, lower(leaf), round(jaro_winkler_similarity(t, lower(leaf)),4) s
    from n, (select unnest(['fromat','write','format']) t)
    where t <> lower(leaf) and jaro_winkler_similarity(t, lower(leaf)) >= 0.78 order by s desc;
-- ('fromat','format',0.95) ('fromat','from',0.9333) ('format','from',0.825) ('write','private',0.7905)
```

`format` against `from` is 0.025 under the threshold, so V-10's "search result for `format`" is 1 row or 2 depending on the variant. Variants differ in prefix scale, prefix cap and boost threshold (which Rust crate behaves how is unverified).

**Change:** state prefix scale 0.1, prefix cap 4, boost only above 0.7, and freeze three reference pairs with their values as a unit test.

### F-24 — minor — V-05 and V-07 wording

**PRD:** "Hops 10: the hops-3 results, unchanged." and "`name_groups`: 12 impl members, 1 trait method, 1 external."

**Evidence:** the hops-10 document differs from the hops-3 one in "the request as parsed", so "unchanged" must mean `results` and `boundaries`. `hop_limit_reached` "count 1" does not say callers or sites (both are 1 here). `name_groups` is "per leaf name, item kind and owner kind", so the external row is `(write, NULL, NULL)`; nothing in the group says "external".

**Change:** word V-05 as "`results` and `boundaries` equal those of hops 3"; define the count as distinct callers; add input category to the `name_groups` key.

## 3. Checked and found correct

- Header: 173 nodes, 686 edge rows, 197 calls, digest `fdbe5e29…0eda` — `select * from full_graph_dataset_info`; `select edge_relation_kind, count(*) … group by 1` → Calls 197, Contains 92, Expands 15, Generates 45, Implements 32, Imports 4, Reads 98, UsesType 203.
- V-01: 2 results, `Buffer::format` (0.95) then `u128::from` (0.9333), both class 4; no substring match for `fromat` in any path or signature.
- V-02: 5 rows in the stated order at bytes 3256, 3256, 3322, 3368, 3421 — `PRE select tgt,f,b0 from c where src='itoa::src/lib.rs::Buffer::format' order by f,b0,tgt`; all five ranges match the pinned source text.
- V-03: 0 callees of `private::Sealed::write`; owner kind `Trait`.
- V-04: `div_rem_1e16` hop 1 (1 site, byte 16812), `<u128 as Unsigned>::fmt` hop 2 (2 sites, bytes 12155 and 12479), `<u128 as private::Sealed>::write` hop 3 (no caller).
- V-05: hops 2 gives 2 callers with 1 caller beyond; hops 10 equals hops 3 (maximum depth in the graph is 4).
- V-06: `Buffer::format` has 0 callers and is reachable.
- V-07: 14 matches for `write`, all class 1; groups 12 (`AssociatedFunction`, `Impl`), 1 (`AssociatedFunction`, `Trait`), 1 (`MaybeUninit<T>::write`, kinds NULL); 10 rows at the default limit.
- V-08: `digit` and `count` match nothing in classes 1 to 4; 19 reachable keys — `PRE select count(*) from n where reach` → 19.
- V-09: the struct is first (with fields lowercased, F-07).
- V-10: search `format` returns 1 row, `Buffer::format`, class 1.
- V-13, first half: 173 distinct qualified paths of 173, so every key resolves.
- V-14: 197 calls rows, 103 distinct pairs — `PRE select count(*), count(distinct (src,tgt)) from c` → (197, 103); 36 distinct callers, 46 distinct callees.
- V-15 precondition: 0 edge rows with a source or target missing from the node table.
- Q-D5: longest identity key is 823 characters — `select max(length(node_identity_key_text)) from full_graph_node_rows`.
- J1: `private::Sealed::write` has 12 impl members that no edge links to it; J3 and J4 counts as above.
- "Open": `Buffer` has 3 `UsesType` edges in — `PRE select count(*) from full_graph_edge_rows e join n t on t.id=e.target_node_identity_key where e.edge_relation_kind='UsesType' and t.k='itoa::src/lib.rs::Buffer'` → 3.
- The count of checks is 22 (V-01 to V-22).
