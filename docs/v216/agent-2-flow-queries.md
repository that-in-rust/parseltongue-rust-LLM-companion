# Program graphs and path queries for a Rust systems programmer

[v2.1.6 candidates](candidates.md) · Agent 2 · Sources checked **2026-12-25** · Documentation and source review only

**Start at the write operand.** In the [register example](candidates.md#agent-2--did-we-write-what-we-returned), three implementations return `Some(168)` for input `42`. One writes `168`, one skips the write, one writes `169`. A reviewer needs the definition reaching the write, the branch that admits it, and the definition reaching the return in the **same build and calling context**. A host observation can distinguish these three cases. Device acceptance still needs separate evidence.

The [v2.1.5 CLI](../../README.md#6-cli-reference) already provides `inspect`, `callers`, `callees`, `hazards`, `cfg`, `schema` and `sql`. Its `cfg` reports **feature gates**, not a control-flow graph. `v2_mir_control_flow.col_start` helps separate sites on one line. [Build limits](../../README.md#8-build-verification-and-limits) include possible guard liveness at joins, ambiguous delegation and retained `prior-build` facts. The [two stores](../../README.md#4-answer-parseltongue) can disagree about available source and compiled calls. The proposals below require further evidence beyond those rows.

**Read by task:** [Operation comparison](#operation-comparison) · [Rust](#rust-first) · [Query languages](#query-languages-and-rule-engines) · [IR and diagrams](#ir-and-diagrams) · [Context and summaries](#context-and-summaries) · [Proposed experiments](#proposed-experiments) · [Corrections and gaps](#second-pass-corrections-and-gaps)

## Operation comparison

An edge in a call graph means a candidate invocation. A control-flow graph (CFG) connects possible next execution points. A control-dependence graph (CDG) links a decision to operations whose execution it controls. A data-flow or data-dependence graph (DFG or DDG) links producers and consumers under a model. A program-dependence graph (PDG) combines dependencies. A **slice** collects influences. A **witness** shows one chain. Neither implies an observed execution.

| Reviewer operation | Documented entry point | What the agent gets | Check before drawing a conclusion |
|---|---|---|---|
| Find an analyzable expression | Flowistry `focus`, separate CLI `spans` | Selected ranges in a function | Temporary and closure boundaries |
| Walk backward from an operand | `cargo flowistry slice`, WALA `computeBackwardSlice`, DG `-c` | Source ranges, statements or reduced bitcode | Heap model and omitted dependencies |
| Walk forward from a definition | `cargo flowistry influence`, DG `-forward`, CPG `followDFGEdgesUntilHit` | Possible consumers | Field precision and unknown callees |
| Compare state on either side of a drop | rustc `seek_before_primary_effect`, `seek_after_primary_effect` | Abstract state at a MIR location | May facts merged at block entry |
| Explain a decision | Joern `controlledBy`, LLVM `dot-dom`, `dot-post-dom` | Controlling conditions or tree ancestry | Dominance alone does not label the selected successor |
| Find a call chain | rust-query `paths`, rude `trace`, CGA `extract` | Shortest witness or graph for traversal | Dynamic dispatch and collapsed instances |
| Check what a traversal excluded | SootUp `getVisitedExcludedMethods`, Infer `--source-files-freshly-captured` | Boundary nodes or capture metadata | Whether the body was examined at all |
| Explain endpoint reachability | CodeQL `flowPath`, Joern `reachableByFlows`, Semgrep `--dataflow-traces` | Steps with source locations under a model | Search budget versus presentation cap |
| Separate value and ordering | Fraunhofer `dataFlow`, `executionPath` | Configurable query evidence | Whether the two paths are compatible |
| Locate likely tests | rust-query `affected_tests`, rude `coverage` | Potential callers versus separately gathered coverage | A visit does not establish the assertion |
| Hand a reviewer a map | Doxygen `CALLER_GRAPH`, Soot `-dump-cfg`, Infer `--procedures-cfg` | Generated diagrams at different scales | Source docs, phase, capture and truncation |

### Method and inventory rules

Two passes. First, read the project README and candidate decisions, then upstream READMEs, examples and manuals. Targeted [MIR call graph](https://api.github.com/search/repositories?q=mir+call+graph+language:rust&per_page=6), [Rust information flow](https://api.github.com/search/repositories?q=rust+information+flow+analysis+language:rust&per_page=6) and [LLVM dependence graph](https://api.github.com/search/repositories?q=llvm+program+dependence+graph&per_page=6) searches surfaced CGA, rude, rust-query, flowistry-cli and DG. Second, compare names and defaults with the actual command pages, argument parsers, pass registrations, enum definitions and product matrices. Search results were leads only.

Sources are public and first-party. **Rolling** means the linked docs or branch at the review date, including when a manifest names a version. Release tags are identified separately. No binaries, queries, builds, scans, MCP sessions or UI actions from these projects were run. Examples are upstream examples or illustrative combinations of documented syntax, with local placeholder inputs. Treat indexing and extraction as potentially executing build code. Only use authorized workspaces. Names of remote, administrative and editing commands are catalog entries only. No private inputs, accounts or hosted product access were used.

Lists after a prefix give alternative **next tokens**. Braces denote compact expansions, not literal command syntax. CLI, API, UI, MCP, configuration and query language are different surfaces. Unless specified, inventories cover the named references, not every hidden switch, plugin or release. Freshness notes describe what to regenerate or inspect, not measured cache invalidation guarantees.

## Rust first

### 1. rustc MIR and dataflow framework

Rolling [MIR debugging](https://rustc-dev-guide.rust-lang.org/mir/debugging.html), [dataflow guide](https://rustc-dev-guide.rust-lang.org/mir/dataflow.html), [compiler options](https://raw.githubusercontent.com/rust-lang/rust/main/compiler/rustc_session/src/options.rs), [framework](https://raw.githubusercontent.com/rust-lang/rust/main/compiler/rustc_mir_dataflow/src/framework/mod.rs) and [cursor](https://raw.githubusercontent.com/rust-lang/rust/main/compiler/rustc_mir_dataflow/src/framework/cursor.rs). Rust compiler internals and unstable options.

- **CLI, MIR dump family:** `rustc -Z dump-mir=F` writes function/pass-specific before and after text. Filter with substrings, `&` for conjunction and `|` for alternatives. Additional `-Z` names: `dump-mir-graphviz`, `dump-mir-dataflow`, `dump-mir-dir`, `dump-mir-exclude-alloc-bytes`, `dump-mir-exclude-pass-number`, `graphviz-dark-mode`, `graphviz-font`, `mir-include-spans`. `-Z unpretty=mir-cfg` emits a whole-crate Graphviz representation. Other rustc options excluded.
- **API:** `Analysis` defines `Domain`, `Direction`, `SwitchIntData`, `NAME`, `bottom_value`, `initialize_start_block`, `apply_effect`, `apply_early_statement_effect`, `apply_primary_statement_effect`, `apply_early_terminator_effect`, `apply_primary_terminator_effect`, `get_terminator_edges`, `apply_call_return_effect`, `get_switch_int_data`, `apply_switch_int_edge_effect`, `iterate_to_fixpoint`. A `JoinSemiLattice` combines incoming states. Inspect `Results` via `visit_with` and `ResultsVisitor` or `into_results_cursor`. Public `ResultsCursor` methods in the linked source: `new_owning`, `new_borrowing`, `body`, `analysis`, `seek_to_block_start`, `seek_to_block_end`, `seek_before_primary_effect`, `seek_after_primary_effect`, `get`, `apply_custom_effect`.
- **Interpretation:** the CFG has basic blocks with statements and a terminator, plus successor edges. The dataflow overlay records abstract state, not concrete operands from a run. Regenerate for the selected compiler, phase and build. Preserve promoted bodies and pass identity. A merged state can lose which predecessor supplied a fact.

**Walkthrough A — inspect a drop.** The guide starts with `rustc -Z dump-mir=main foo.rs`. For a trusted example with a guard, add `-Z dump-mir-graphviz -Z dump-mir-dataflow` on a supporting nightly. Select one body and pass under `mir_dump`, then compare its CFG with the matching analysis DOT, for example `maybe_inits`. In the guide's cursor recipe, iterate the analysis to a fixpoint, find `TerminatorKind::Drop`, seek before `body.terminator_loc(bb)` and read `get()`. Inspect the predecessor branches before saying whether initialization was guaranteed. The [one-slot demo](../../README.md#demo-b-the-unlock-nobody-wrote) reports two normal drops and cleanup at one closing brace. A source line cannot identify which exit the cursor visited.

### 2. Flowistry and the separate flowistry-cli

Rolling [Flowistry README](https://raw.githubusercontent.com/willcrichton/flowistry/master/README.md), [VS Code manifest 0.5.44](https://raw.githubusercontent.com/willcrichton/flowistry/master/ide/package.json), [toolchain](https://raw.githubusercontent.com/willcrichton/flowistry/master/rust-toolchain.toml). Independent [CLI README](https://raw.githubusercontent.com/petereon/flowistry-cli/main/README.md), [manifest 0.1.0](https://raw.githubusercontent.com/petereon/flowistry-cli/main/Cargo.toml), [parser](https://raw.githubusercontent.com/petereon/flowistry-cli/main/src/cli.rs), [driver dispatch](https://raw.githubusercontent.com/petereon/flowistry-cli/main/src/lib.rs).

- **UI, all contributed commands:** `flowistry.focus` (Toggle focus mode), `flowistry.focus_mark` (Set focus mark), `flowistry.focus_unmark` (Remove focus mark), `flowistry.focus_select` (Select focused region), `flowistry.decompose` (Decompose, manifest only for this review). Click an expression to fade unrelated code, pin focus while reading elsewhere. Startup type-checks and caches under `target/flowistry`.
- **Independent Cargo CLI, all parser variants:** `cargo flowistry` → `spans FILE`, `slice RANGE` (backward), `influence RANGE` (forward), `focus RANGE` (both directions grouped by place), `version`. Global `--json` for structured analysis results. Example: `cargo flowistry slice src/lib.rs:42:7-44:15 --json`. Coordinates are one-based. Results identify target and dependency ranges. The README distinguishes exit `1` analysis failure, `2` build failure, `3` usage error. Analysis selects the crate containing the file. Recheck after edits. MCP is a stated goal of this wrapper.
- **Limits:** MIR places and operations map back to spans in the smallest enclosing function. Signature-based call approximations can include an unused `get_mut`. Mutating through one clone of an `Arc<Mutex<T>>` can fail to highlight another alias. Nested closures and async bodies can split the slice. Use for reading order. The README's Rust 1.73 warning, current extension repository's `nightly-2026-05-01` pin and wrapper's `nightly-2025-08-20` dependency describe different evidence. Compatibility with the Parseltongue toolchain is unverified.

### 3. OpenDevicePartnership CGA

Rolling [README](https://raw.githubusercontent.com/OpenDevicePartnership/cga/main/README.md), [manifest 0.1.0](https://raw.githubusercontent.com/OpenDevicePartnership/cga/main/Cargo.toml), [subcommands](https://raw.githubusercontent.com/OpenDevicePartnership/cga/main/cga_cargo/src/args/mod.rs), [Cargo arguments](https://raw.githubusercontent.com/OpenDevicePartnership/cga/main/cga_cargo/src/args/cargo.rs).

- **CLI:** `cargo cga` → `check`, `extract`, `help` and `-h`/`--help`. `test` is hidden for internal tests. `check` has `--allow-async-panic`, `--allow-assert`, `--config-path` for TOML rules. `extract` has `-T`/`--output-format` (`json` default, `dot`) and `-o`/`--output-path`. Example: `cargo cga extract -Tdot -o callgraph.dot`.
- **Shared selectors:** `--package`, `--workspace`, `--features`, `--all-features`, `--no-default-features`, `--jobs`, `--release`, `--profile`, `--target`, `--target-dir`, `--manifest-path`, `--locked`, `--offline`, `--frozen`, `--quiet`, `--verbose`, `--color`, `--build-std`.
- **Reading:** monomorphized optimized MIR instances connect through calls including drop glue and possible virtual targets. Diagnostics show example backtraces and counts. Trace a possible panic back to a specific drop. Regenerate under matching flags. Roots require `main` or exported symbols. MIR inlining can hide helpers, while later LLVM or linker elimination can remove calls still present here. The README specifically cautions about `opt-level=z` and unstable export format.

### 4. rust-query

Rolling prototype [README](https://raw.githubusercontent.com/wrwgs/rust-query/main/README.md) and [MCP server](https://raw.githubusercontent.com/wrwgs/rust-query/main/crates/rq-mcp/src/server.rs). Claude Code skill `/rust-query:analyze`, separate from the MCP names.

- **MCP, all registered methods** with parameter names, optional parameters included: `index(workspace, fresh)`, `status()`, `resolve(query, limit)`, `callers(function, depth, limit)`, `callees(function, depth, limit)`, `reachable(function, direction, max_depth, limit)`, `paths(from, to, max_paths, max_len)`, `affected_tests(function, limit)`, `unsafe_callees(function, limit)`, `impact(function)`, `call_graph(function, direction, depth, max_nodes, detail, prefix, format)`.
- **Agent sequence:** `status` → explicit `index` if needed → `resolve` on `normalize_token` → `affected_tests` → `paths` from one test to that definition. `call_graph` accepts `forward`, `backward`, `both`, defaults to the nearest 75 nodes and DOT, offers `json`. `compact` hides drops and many external calls. Choose `full` to examine those edges. One reachable test may never check the changed value.
- **Freshness and scope:** the README describes `cargo check --workspace --lib --bins --tests`, a private target directory, per-unit JSON and an in-memory union. The server explicitly asks for indexing after changes. Polymorphic and instance walks collapse to named functions. Known trait implementors fan out for `dyn`, external bodies stop traversal and printed definition paths can merge impls. Closures and async work can be attributed to the source owner. Do not infer a unique concrete receiver from the shortest path.

### 5. rude

Rolling [Korean README](https://raw.githubusercontent.com/LeeSangMin1029/rude/master/README.md), [workspace 0.2.0](https://raw.githubusercontent.com/LeeSangMin1029/rude/master/Cargo.toml), [CLI declaration](https://raw.githubusercontent.com/LeeSangMin1029/rude/master/crates/rude/src/cli.rs), [dispatch](https://raw.githubusercontent.com/LeeSangMin1029/rude/master/crates/rude/src/main.rs). Rust MIR, Go AST and TypeScript compiler integrations are described.

- **CLI, parser variants and visible aliases:** `rude` → `add`, `watch`, `aliases`, `symbols`, `context` (`ctx`), `trace` (`tr`), `dupes` (`dup`), `stats`, `coverage` (`cov`), `dead`, `cluster`. Editing commands by name only: `replace` (`rep`), `insert-after`, `insert-before`, `delete-symbol` (`del`), `insert-at` (`ia`), `delete-lines` (`dl`), `replace-lines` (`rl`), `batch`, `create-file` (`cf`), `split`, `split-module` (`sm`), `clean-imports` (`ci`), `ensure-import` (`ei`).
- **Navigation:** `--db` selects the database, `add .` incrementally updates it, `--exclude` filters inputs, `watch` tracks changes. `symbols` has `--kind`, `--include-tests`, `--limit`, `--compact`. `rude context run -s` combines definition, callers, callees and source. `--depth` defaults to one, `--source`, `--include-tests`, `--scope` (path substring), `--tree` (callee DFS), `--blast` (caller depths), `--summary` select evidence. `rude trace fn_a fn_b` finds a shortest call path. `dead --include-pub --file PATH` reports no-caller candidates. `dupes --analyze` compares neighborhoods. `cluster --file PATH --min-lines N` groups functions.
- **Limits:** grouped trait methods in text can mix receivers. Some path labels are result-local. `coverage` uses `cargo llvm-cov` with `--file`, `--refresh`, `--wait` and can start background work. Do not silently substitute it for reading an index. No independent evidence for the README's absolute accuracy claim.

## Query languages and rule engines

### 6. GitHub CodeQL

Rolling [libraries README](https://raw.githubusercontent.com/github/codeql/main/README.md), [CLI access terms](https://docs.github.com/en/code-security/concepts/code-scanning/codeql/codeql-cli), [Rust extraction](https://docs.github.com/en/code-security/reference/code-scanning/codeql/build-options-for-compiled-languages), [current CLI manual](https://docs.github.com/en/code-security/reference/code-scanning/codeql/codeql-cli-manual). Public library source and manuals do not grant unrestricted CLI rights. GitHub lists free public-repository use under its terms and licensed organization-owned private use with GitHub Code Security on eligible plans.

**CLI inventory:** all 77 entries in the manual, including plumbing, experimental and deprecated entries. Append one listed suffix to each prefix. Other release-specific aliases and the full per-command option matrix are excluded.

| Prefix | Suffixes |
|---|---|
| `codeql` | `version` |
| `codeql bqrs` | `decode`, `diff`, `hash`, `info`, `interpret` |
| `codeql database` | `add-diagnostic`, `analyze`, `bundle`, `cleanup`, `create`, `export-diagnostics`, `finalize`, `import`, `index-files`, `init`, `interpret-results`, `print-baseline`, `run-queries`, `trace-command`, `unbundle`, `upgrade` |
| `codeql dataset` | `check`, `cleanup`, `import`, `measure`, `upgrade` |
| `codeql diagnostic` | `add`, `export` |
| `codeql execute` | `cli-server`, `language-server`, `queries`, `query-server`, `query-server2`, `upgrades` |
| `codeql generate` | `extensible-predicate-metadata`, `log-summary`, `overlay-changes`, `query-help` |
| `codeql github` | `merge-results`, `upload-results` |
| `codeql pack` | `add`, `bundle`, `ci`, `create`, `download`, `init`, `install`, `ls`, `packlist`, `publish`, `resolve-dependencies`, `upgrade` |
| `codeql query` | `compile`, `decompile`, `format`, `run` |
| `codeql resolve` | `database`, `extensions`, `extensions-by-pack`, `extractor`, `files`, `languages`, `library-path`, `library-paths`, `metadata`, `ml-models`, `packs`, `qlpacks`, `qlref`, `queries`, `ram`, `tests`, `upgrades` |
| `codeql test` | `accept`, `extract`, `run` |

**Local database and results.** [Create](https://docs.github.com/en/code-security/reference/code-scanning/codeql/codeql-cli-manual/database-create) selects `--language`, `--source-root`, `--build-mode`. For Rust, `none` uses rust-analyzer with `Cargo.toml` or `rust-project.json` and requires rustup and Cargo. Build scripts can run and macros can compile. It does not capture a full rustc build. Refresh extraction when sources or settings change.

- [Query run](https://docs.github.com/en/code-security/reference/code-scanning/codeql/codeql-cli-manual/query-run) selects `--database` or `--dataset`, `--output`, `--threads`, `--ram`. [BQRS decode](https://docs.github.com/en/code-security/reference/code-scanning/codeql/codeql-cli-manual/bqrs-decode) has `--result-set`, `--sort-key`, `--format` (`text`, `csv`, `json`, `bqrs`), `--entities` (`url`, `string`, `id`, `all`), `--rows`, `--start-at`, `--no-titles`, `--output`. Continue with the returned byte offset, not a row index.
- [Database analyze](https://docs.github.com/en/code-security/reference/code-scanning/codeql/codeql-cli-manual/database-analyze) combines `run-queries` and `interpret-results`. `--format` offers `csv`, `sarif-latest`, `sarifv2.1.0` and **only for `@kind graph`** `graphtext`, `dgml`, `dot` with an output directory. `--max-paths` defaults to four paths per alert. `--rerun` reevaluates stored results, not extraction. `--sarif-add-snippets` and `--sarif-add-file-contents` affect what source travels with the report.

**Walkthrough B — who supplied the path to `File::create`?** The [Rust guide](https://codeql.github.com/docs/codeql-language-guides/analyzing-data-flow-in-rust/) first selects argument zero. Then it replaces a list of arguments with pairs of parameters and arguments connected inside a function. In a Rust query pack with dependencies resolved, the guide's parameter variant is:

```ql
import rust
import codeql.rust.dataflow.DataFlow

from CallExpr call, DataFlow::ParameterNode source, DataFlow::ExprNode sink
where
  call.getStaticTarget().(Function).getCanonicalPath() = "<std::fs::File>::create" and
  sink.asExpr().getExpr() = call.getArg(0) and
  DataFlow::localFlow(source, sink)
select source, sink
```

Illustrative local sequence, with the query saved as `path-arg.ql`:

```sh
codeql database create --language=rust --build-mode=none --source-root=./sample rust-db
codeql query run --database=rust-db --output=pairs.bqrs path-arg.ql
codeql bqrs decode --format=json --entities=url,string pairs.bqrs
```

Each row is an endpoint pair. `asExpr()` maps to a CFG node, then `getExpr()` to syntax. Several flow nodes can share one AST expression. `asParameter()` projects a parameter where available. For expression-level steps use `DataFlow::ExprNode`, `localFlowStep`, transitive `+`, reflexive transitive `*`, or `LocalSourceNode.flowsTo`. The Rust guide also describes `localTaintStep` and `TaintTracking::localTaint` for influence through non-value-preserving operations. Influence alone cannot certify equal bytes.

**Path query contract.** For a cross-function explanation, implement `DataFlow::ConfigSig` with `isSource`, `isSink`, optionally `isBarrier`, `isAdditionalFlowStep`. Instantiate `DataFlow::Global<MyConfiguration>` or `TaintTracking::Global<MyConfiguration>` as `Flow`. `Flow::flow` tests endpoints. For [path explanations](https://codeql.github.com/docs/writing-codeql-queries/creating-path-queries/), use `@kind path-problem`, `import Flow::PathGraph` (supplies `edges`, optional `nodes` restriction), `Flow::PathNode`, `Flow::flowPath(source, sink)` and `select sink.getNode(), source, sink, "<message>"`. Global traversal can cost more and lose precision.

**UI:** [CodeQL: Run Query on Selected Database](https://docs.github.com/en/code-security/how-tos/find-and-fix-code-vulnerabilities/scan-from-vs-code/explore-data-flow) → Results → alerts → expand a result → click a step. For syntax, [Add Database Source to Workspace → CodeQL: View AST](https://docs.github.com/en/code-security/how-tos/find-and-fix-code-vulnerabilities/scan-from-vs-code/explore-code-structure) needs an appropriate AST query. Expand or click nodes to check source mapping.

### 7. Joern and CPGQL

Rolling [README](https://raw.githubusercontent.com/joernio/joern/master/README.md), [frontends](https://docs.joern.io/frontends/), [workspace](https://docs.joern.io/organizing-projects/), [export](https://docs.joern.io/export/). Methods, expressions, parameters, operators and calls share a property graph with syntax, control, call and data overlays. `x = a + foo(b)` includes assignment and addition call sites as well as `foo`. Inspect `cpg.metaData.l` for language and overlays. Reparse changed inputs. Rust is absent from the cited frontend table. Check the installed frontend list before assuming support.

**CLI, local traversal and export scope:**

- [`joern-parse`](https://raw.githubusercontent.com/joernio/joern/master/joern-cli/src/main/scala/io/joern/joerncli/JoernParse.scala) `[input]` has `-o`/`--output`, `--language`, `--list-languages`, `--namespaces`, `--nooverlays`, `--overlaysonly`, `--max-num-def`, `--help`. Docs also pass `--frontend-args`. Documented frontend → language pairs: `c2cpg` → `C`, `csharp2cpg` → `CSHARPSRC`, `ghidra2cpg` → `GHIDRA`, `gosrc2cpg` → `GOLANG`, `javasrc2cpg` → `JAVASRC`, `jimple2cpg` → `JAVA`, `jssrc2cpg` → `JAVASCRIPT`, `kotlin2cpg` → `KOTLIN`, `php2cpg` → `PHP`, `pysrc2cpg` → `PYTHONSRC`, `rubysrc2cpg` → `RUBYSRC`, `swiftsrc2cpg` → `SWIFTSRC`.
- [`joern`](https://docs.joern.io/interpreter/) opens the shell or takes `--script`, `--param`, `--import`, `--runBefore`. [Shell](https://docs.joern.io/shell/) operators `#>`, `#>>`, `#|`, `#|^` overwrite, append or pipe. `workspace`, `workspace.getPath`, `project`, `workspace.setActiveProject`, `importCode`, `importCpg`, `run.ossdataflow` select or prepare graphs. Tab completes. `Ctrl-r` searches history, `Ctrl-c` cancels, `Ctrl-d` exits an empty prompt.
- [`joern-flow`](https://raw.githubusercontent.com/joernio/joern/master/joern-cli/src/main/scala/io/joern/joerncli/JoernFlow.scala) `SRC_REGEX DST_REGEX [cpg]` takes `--src-param`, `--dst-param`, `--depth`, `-o`/`--out`, `--verbose`. Prints modeled flows. The [depth note](https://docs.joern.io/cpgql/data-flow-steps/) gives defaults of one call here, two for `joern-scan --depth` and four for `EngineContext()`. `EngineConfig(maxCallDepth = 10)` changes the last one. A cut-off may produce no warning.
- [`joern-slice`](https://docs.joern.io/cpg-slicing/) → `data-flow` (backward from call arguments, JSON nodes and labeled edges), `usages` (locals, parameters, invoked calls and argument positions). Shared `-o`/`--out`, `--dummy-types`, `--file-filter`, `--method-name-filter`, `--method-parameter-filter`, `--method-annotation-filter`, plus `-p`/`--parallelism` in the [parser](https://raw.githubusercontent.com/joernio/joern/master/joern-cli/src/main/scala/io/joern/joerncli/JoernSlice.scala). `data-flow`: `--slice-depth` (20 DDG steps), `--sink-filter`, `--end-at-external-method`. `usages`: `--min-num-calls`, `--exclude-operators`, `--exclude-source`.
- [`joern-export`](https://raw.githubusercontent.com/joernio/joern/master/joern-cli/src/main/scala/io/joern/joerncli/JoernExport.scala) `[cpg]` takes `-o`/`--out`, `--repr` (`ast`, `cfg`, `ddg`, `cdg`, `pdg`, `cpg14`, `cpg`, `all`), `--format` (`dot`, `neo4jcsv`, `graphml`, `graphson`). Non-DOT formats are restricted to `all` and `cpg` in source. Docs example: `joern-parse /src/directory` then `joern-export --repr pdg --out outdir`. Console examples include `dotAst`, `dotCfg`, `dotCpg14`, `plotDotAst`, `plotDotCfg`, `plotDotCpg14`, `run.dumpast`, `run.dumpcfg`, `run.dumpcpg14`.

**CPGQL, [reference card](https://docs.joern.io/cpgql/reference-card/) plus [calls](https://docs.joern.io/cpgql/calls/) and [control](https://docs.joern.io/cpgql/control-flow-steps/):**

- Node starters: `all`, `argument`, `assignment`, `call`, `comment`, `controlStructure`, `file`, `identifier`, `literal`, `local`, `member`, `metaData`, `method`, `methodRef`, `methodReturn`, `namespace`, `namespaceBlock`, `parameter`, `returns`, `tag`, `typeDecl`, `typeRef`. Examples of narrower starters: `break`, `continue`, `ifBlock`.
- Core, filter and repeat: `clone`, `dedup`, `map`, `sideEffect`, `and`, `filter`, `filterNot`, `where`, `whereNot`, `or`, `repeat`, `until`, `times`, `emit`.
- Navigation and predicates: `callee`, `caller`, `callIn`, `callOut`, `inCall`, `astParent`, `isControlStructure`, `parserTypeName`, `name`, `code`, `codeExact`, `location`, `locations`, `controls`, `controlledBy`, `notControlledBy`, `dominates`, `dominatedBy`, `postDominates`, `postDominatedBy`, `reachableBy`, `reachableByFlows`, `sink`, `source`, `tagList`.
- Output and help: `dump`, `dumpRaw`, `toList`, `l`, `toJson`, `toJsonPretty`, `p`, `browse`, `size`, `help`. Augmentation: `newTagNode`, `newTagNodePair`, `store`. The card is a vocabulary guide, not a guarantee every overlay supplies every step. Frontend-specific arguments, server administration, plugins, custom semantics and scan catalogs are outside this inventory.

**Walkthrough C — explain the documented X42 branch.** In the [data-flow example](https://docs.joern.io/cpgql/data-flow-steps/) on an imported C graph with dataflow available:

```scala
def source = cpg.method.name("main").parameter
def sink = cpg.call.name("strcmp").argument
sink.reachableBy(source).l
sink.reachableByFlows(source).p
cpg.call.codeExact("exit(42)").controlledBy.code.l
```

The first query returns matching sources. The second starts at the sink but displays the path from `main`'s parameter at line 5 to `strcmp(argv[1], "42")` at line 6. The [control example](https://docs.joern.io/cpgql/control-flow-steps/) returns `argc > 1 && strcmp(argv[1], "42") == 0` for `exit(42)`. The data explains what reached the comparison. The predicate explains when that exit is selected. Neither records an actual argument.

### 8. Fraunhofer AISEC CPG

Rolling [README](https://raw.githubusercontent.com/Fraunhofer-AISEC/cpg/main/README.md), [DFG](https://www.codyze.io/CPG/specs/dfg/), [evaluation order](https://www.codyze.io/CPG/specs/eog/), [passes](https://www.codyze.io/CPG/impl/dfg-passes/). Rust is listed as maintained, distinct from the LLVM frontend. A known call sends arguments to parameters and function result to call. The EOG connects AST nodes in evaluation order inside a function. Cross-function traversal adds call logic. `DFGPass` is flow- and field-insensitive. `ControlFlowSensitiveDFGPass` and `PointsToPass` are alternatives. A summary can link a parameter's last write back to the caller's argument. Only `PointsToPass` supplies the documented conservative fallback for missing summaries.

- **Kotlin [traversal API](https://www.codyze.io/GettingStarted/graph-traversal/reference/), complete named families:** `followDFGEdgesUntilHit`, `followNextFullDFGEdgesUntilHit`, `followPrevFullDFGEdgesUntilHit`, `followEOGEdgesUntilHit`, `follow{Next,Prev}{PDG,CDG}UntilHit`, `collectAll{Next,Prev}{DFG,FullDFG,EOG,PDG,CDG}Paths`. Example: `myNode.collectAllPrevDFGPaths()`. Inspect `FulfilledAndFailedPaths`, `collectFailedPaths`, `findAllPossiblePaths`, `earlyTermination`, `predicate`. DFG defaults include `FieldSensitive` and `ContextSensitive`, full-edge helpers use `OnlyFullDFG`, EOG filters unreachable edges. PDG/CDG default to local traversal, with `interproceduralAnalysis` and backward `interproceduralMaxDepth`. The collection helpers deliberately use a never-satisfied predicate, so their failed paths are traversal results.
- **[Query API](https://www.codyze.io/GettingStarted/query/):** `all`, `exists`, `allExtended`, `existsExtended`, `min`, `max`, `evaluate`, `sizeof`, `dataFlow`, `executionPath`, `dataFlowWithValidator`, `alwaysFlowsTo`. Detailed `QueryTree` operators `eq`, `ne`, `IN`, `IS`, `and`, `or`, `xor`, `implies`, `gt`, `ge`, `lt`, `le`. Less detailed Kotlin forms `==`, `!=`, `in`, `is`, `&&`, `||`, `xor`, `>`, `>=`, `<`, `<=`. Select `May` or `Must`, scope and sensitivities explicitly. A must result still depends on graph coverage. Generated extension APIs excluded.
- **[cpg-neo4j CLI](https://raw.githubusercontent.com/Fraunhofer-AISEC/cpg/main/cpg-neo4j/README.md), README options:** `--list-passes`, `--custom-pass-list`, `--no-default-passes`, `--max-complexity-cf-dfg`, `--infer-nodes`, `--load-includes`, `--includes-file`, `--json-compilation-database`, `--use-unity-build`, `--exclusion-patterns`, `--top-level`, `-S`/`--softwareComponents`, `--schema-json`, `--schema-markdown`, `--export-json`, `--no-neo4j`, `--no-purge-db`, `--save-depth`, `--host`, `--port`, `--user`, `--password`, `--print-benchmark`, `--benchmark-json`. Local example: `cpg-neo4j --export-json cpg-export.json --no-neo4j src/test/resources/client.cpp`.
- **Freshness:** `TranslationManager.addSource` is documented for additions only in Java, C/C++, Python and Ruby. Regenerate for Rust or modifications. Keep inferred declarations distinct from observed definitions.

### 9. Semgrep CE, Semgrep Code and MCP

Rolling [README](https://raw.githubusercontent.com/semgrep/semgrep/develop/README.md), [CLI reference](https://docs.semgrep.dev/cli-reference), [CE comparison](https://docs.semgrep.dev/semgrep-ce-languages), [product matrix](https://docs.semgrep.dev/supported-languages). Rust CE is community supported with single-function analysis. Commercial Semgrep Code lists Rust as generally available with **cross-function** dataflow. Cross-file support for Rust is not indicated by these tables. Public docs do not provide a Pro entitlement.

- **CLI, entire published top-level help:** `semgrep` → `ci`, `install-semgrep-pro`, `login`, `logout`, `lsp`, `publish`, `scan`, `show`, `test`, `validate`, `mcp`. The [dispatcher](https://raw.githubusercontent.com/semgrep/semgrep/develop/src/osemgrep/cli/CLI.ml) also lists `install-ci` internally, absent from the cited public command block. [`show` parser](https://raw.githubusercontent.com/semgrep/semgrep/develop/src/osemgrep/cli_show/Show_CLI.ml) → `version`, `supported-languages`, `identity`, `deployment`, `dump-pattern`, `dump-cst`, `dump-ast`, `dump-config`, `dump-targets`, `debug`, `dump-lockfile`, `project-root`, `resources`, `file-prefilter`, `project-prefilter`.
- **Local example:** `semgrep scan --oss-only --config ./format-flow.yml --dataflow-traces --sarif src` with a trusted local rule tracking a formatting input to a display operation. Each scan depends on selected files and rules. `ci` can be diff-scoped. `--dataflow-traces` affects text and SARIF. `--trace` concerns telemetry. `--pro-languages`, `--pro-intrafile`, `--pro-path-sensitive`, `--pro` select different Pro capabilities. `--interfile-timeout` limits cross-file work. `interfile: true` is a rule option for supported analyses. Other scan and CI flags excluded.
- **[Rule language](https://docs.semgrep.dev/writing-rules/data-flow/taint-mode/overview) and [advanced operators](https://docs.semgrep.dev/writing-rules/data-flow/taint-mode/advanced):** `mode: taint`, `pattern-sources`, `pattern-sinks`, `pattern-sanitizers`, `pattern-propagators`, `from`, `to`, `focus-metavariable`, `exact`, `by-side-effect`, `control`, `at-exit`. Last two are marked experimental Pro. Custom propagators are also Pro and work within a function. Source and sanitizer `exact` default false, sink true. Matched expressions and l-values become endpoints, assignments and modeled propagators connect them. Multiple routes can yield only one trace. Use its intermediate locations to inspect an assignment. There is no equality proof. General pattern catalogs excluded.
- **[MCP server registrations](https://raw.githubusercontent.com/semgrep/semgrep/develop/cli/src/semgrep/mcp/server.py):** `semgrep_rule_schema`, `get_supported_languages`, `semgrep_findings`, `semgrep_scan_with_custom_rule`, `semgrep_scan`, `semgrep_scan_remote`, `get_abstract_syntax_tree`, `semgrep_scan_supply_chain`, `semgrep_whoami`. Registration precedes filtering. Local mode drops `semgrep_scan_remote`, hosted mode drops `semgrep_scan` and `semgrep_scan_supply_chain`, stdio drops `semgrep_whoami`. Environment restrictions can remove more. **[Hosted Platform docs](https://docs.semgrep.dev/mcp/tools)** separately name `discover`, `semgrep_account`, `semgrep_app_link`, full endpoint `FeedbackService_SendFeedback`, and the `semgrep-automations` skill. Other capabilities are grouped by area and depend on URL, plan and role. Neither list establishes a general graph traversal endpoint.

## IR and diagrams

### 10. LLVM opt

Rolling [opt command guide](https://llvm.org/docs/CommandGuide/opt.html) and [pass catalog](https://llvm.org/docs/Passes.html), checked against the **llvmorg-21.1.0** [new pass manager registry](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-21.1.0/llvm/lib/Passes/PassRegistry.def). Input is LLVM IR or bitcode. A Rust-produced module would describe that lowering and optimization stage, with no implied recovery of Rust source-level lifetimes or build choices.

- **CLI:** `opt -print-passes` for the local registry, `-passes=` for pipelines. Example: `opt -passes=dot-cfg -S -o inspected.ll sample.ll`. Other guide switches: `-f`, `-help`, `-o`, `-S`, `-mtriple`, `-mtune`, `-strip-debug`, `-verify-each`, `-stats`, `--save-stats` (`cwd`, `obj`), `-time-passes`, `-debug`, `-load`.
- **Registered DOT and viewer names, complete for the pinned registry:** module `dot-callgraph`, `view-callgraph`. Function `dot-{cfg,cfg-only,dom,dom-only,post-dom,post-dom-only}` and `view-{cfg,cfg-only,dom,dom-only,post-dom,post-dom-only}`. Loop `dot-ddg`. Related textual passes: `print-callgraph`, `print-callgraph-sccs`, `print<domtree>`, `print<postdomtree>`, `print<domfrontier>`, `print<loops>`, `print<loopnest>`, `print<regions>`, `print<memoryssa>`, `print<memoryssa-walker>`, `print<ddg>`. Other analysis printers and transforms excluded.
- **Hidden printer switches, release-specific:** [CFG](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-21.1.0/llvm/lib/Analysis/CFGPrinter.cpp) `-cfg-func-name`, `-cfg-dot-filename-prefix`, `-cfg-hide-unreachable-paths`, `-cfg-hide-deoptimize-paths`, `-cfg-hide-cold-paths`, `-cfg-heat-colors`, `-cfg-raw-weights`, `-cfg-weights`. [Calls](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-21.1.0/llvm/lib/Analysis/CallPrinter.cpp) `-callgraph-heat-colors`, `-callgraph-show-weights`, `-callgraph-multigraph`, `-callgraph-dot-filename-prefix`. [Loop DDG](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-21.1.0/llvm/lib/Analysis/DDGPrinter.cpp) `-dot-ddg-only`, `-dot-ddg-filename-prefix`.
- **Read:** compare function-to-function edges, recursive strongly connected components, basic-block successors and immediate dominator parents separately. `-only` CFG/tree variants reduce body detail. Loop dependence is another relation. Recreate diagrams from matching IR and note any hidden paths before interpreting a missing branch.

### 11. DG and llvm-slicer

Rolling [README](https://raw.githubusercontent.com/mchalupa/dg/master/README.md), [slicing guide](https://raw.githubusercontent.com/mchalupa/dg/master/doc/llvm-slicer.md), [tools](https://raw.githubusercontent.com/mchalupa/dg/master/doc/tools.md), [target declarations](https://raw.githubusercontent.com/mchalupa/dg/master/tools/CMakeLists.txt). LLVM bitcode tools, no native Rust claim.

- **CLI:** `llvm-slicer -c ret -dump-dg -annotate slice,dd,cd input.bc` illustrates a backward slice from the main return with highlighted DOT and annotated IR. `-c` takes calls, `ret`, or debug-based `line:variable`, `-2c` adds secondary criteria along relevant paths, `-sc` supports paired selectors such as `'file.c###fun()|&x'`. `-forward` reverses direction. Other guide options: `-entry`, `-pta` (`fi`, `fs`, optional `svf`), `-cda` (`standard`, `ntscd`), `-interproc-cd`, `-allocation-funs`, `-undefined-funs`, `-statistics`, `-o`, `-help`. `-annotate` accepts `slice`, `pta`, `dd`, `cd`, `memacc`. This is the guide's options table plus extended criteria, not generated help.
- **Companions:** `llvm-dg-dump` (`-mark`, `-slice`, deprecated per slicing guide), `llvm-pta-dump`, `llvm-dda-dump`, `llvm-cda-dump`, `llvm-cg-dump`, `llvmdg-show`, `llvmdda-dump`, `pta-show`, `llvm-to-source`, `dgtool` (`-Xclang`, `-Xdg`), [`sliced-diff.sh`](https://raw.githubusercontent.com/mchalupa/dg/master/tools/sliced-diff.sh). Some support `-c-lines`. Additional declared targets: `llvm-sdg-dump`, `llvm-vr-dump`, `llvm-thread-regions-dump`, `llvm-ntscd-dump`, `llvm-cda-bench`, `llvm-cda-stress`, `llvm-pta-ben`, `llvm-pta-compare`. Availability depends on build configuration.
- **Read:** LLVM instructions linked by data and control dependencies determine the retained bitcode. Regenerate from the same linked modules with matching debug metadata. Missing information may match a criterion approximately. A line projection from `llvm-to-source` need not be valid source. Compare before and after changing the points-to model before trusting an omitted write.

### 12. Doxygen

**Release_1_14_0** [README](https://raw.githubusercontent.com/doxygen/doxygen/Release_1_14_0/README.md), [usage](https://raw.githubusercontent.com/doxygen/doxygen/Release_1_14_0/doc/doxygen_usage.dox), [configuration source](https://raw.githubusercontent.com/doxygen/doxygen/Release_1_14_0/src/config.xml), [documentation commands](https://raw.githubusercontent.com/doxygen/doxygen/Release_1_14_0/doc/commands.dox).

- **CLI, usage chapter and [main help text](https://raw.githubusercontent.com/doxygen/doxygen/Release_1_14_0/src/doxygen.cpp):** `doxygen --help`, `doxygen -g Doxyfile`, `doxygen Doxyfile`, `doxygen -u Doxyfile`, `doxygen -w` for `html`, `latex`, `rtf` templates. Other switches `-s`, `-l`, `-e rtf`, `-x`, `-x_noenv`, `-f emoji`, `-q`, `-v`, `-V`, `-h`, `-?`, `-d`. Graph selection is configuration or comment syntax. Example: set `HAVE_DOT = YES` and `CALLER_GRAPH = YES`, then regenerate the docs with `doxygen Doxyfile`.
- **Graph configuration:** `CLASS_GRAPH`, `COLLABORATION_GRAPH`, `GROUP_GRAPHS`, `TEMPLATE_RELATIONS`, `INCLUDE_GRAPH`, `INCLUDED_BY_GRAPH`, `CALL_GRAPH`, `CALLER_GRAPH`, `GRAPHICAL_HIERARCHY`, `DIRECTORY_GRAPH`, `DIR_GRAPH_MAX_DEPTH`. Include graphs require `ENABLE_PREPROCESSING` and `SEARCH_INCLUDES`. Navigation also uses `SOURCE_BROWSER`, `SOURCE_TOOLTIPS`, `REFERENCES_RELATION`, `REFERENCED_BY_RELATION`, `HIDE_UNDOC_RELATIONS`.
- **Rendering and bounds:** `HAVE_DOT`, `DOT_NUM_THREADS`, `DOT_COMMON_ATTR`, `DOT_EDGE_ATTR`, `DOT_NODE_ATTR`, `DOT_FONTPATH`, `UML_LOOK`, `UML_LIMIT_NUM_FIELDS`, `UML_MAX_EDGE_LABELS`, `DOT_UML_DETAILS`, `DOT_WRAP_THRESHOLD`, `DOT_IMAGE_FORMAT`, `INTERACTIVE_SVG`, `DOT_PATH`, `DOTFILE_DIRS`, `DIA_PATH`, `DIAFILE_DIRS`, `PLANTUML_JAR_PATH`, `PLANTUML_CFG_FILE`, `PLANTUML_INCLUDE_PATH`, `PLANTUMLFILE_DIRS`, `DOT_GRAPH_MAX_NODES`, `MAX_DOT_GRAPH_DEPTH`, `DOT_MULTI_TARGETS`, `GENERATE_LEGEND`, `DOT_CLEANUP`. Non-graph configuration and unrelated documentation commands excluded.
- **Comment commands:** `\callgraph`, `\callergraph`, `\includegraph`, `\includedbygraph`, `\directorygraph`, `\collaborationgraph`, `\inheritancegraph`, `\groupgraph` and each corresponding `\hide…graph` form. Also `\showrefs`, `\hiderefs`, `\showrefby`, `\hiderefby`, `\dot`, `\enddot`, `\dotfile`, `\msc`, `\endmsc`, `\mscfile`, `\startuml`, `\enduml`, `\plantumlfile`.
- **Read:** generated documentation connects functions by calls, files by includes and classes by inheritance or collaboration. Select individual functions to keep generation cost bounded. The default DOT node cap is 50 and even a whole diagram can disappear when the first level exceeds the budget. Use to choose a file, never as proof of branch reachability. Rust compiler support was not established.

## Context and summaries

### 13. WALA

Rolling [README](https://raw.githubusercontent.com/wala/WALA/master/README.md), [call graph wiki](https://raw.githubusercontent.com/wiki/wala/WALA/Call-Graph.md), [slicer wiki](https://raw.githubusercontent.com/wiki/wala/WALA/Slicer.md), [Slicer.java](https://raw.githubusercontent.com/wala/WALA/master/core/src/main/java/com/ibm/wala/ipa/slicer/Slicer.java), [Statement.java](https://raw.githubusercontent.com/wala/WALA/master/core/src/main/java/com/ibm/wala/ipa/slicer/Statement.java). Java framework with Java and JavaScript source support described.

- **API:** a `CGNode` pairs method and context. `CallGraph.getNodes` can return several nodes for one method. A system dependence graph distinguishes SSA instructions and parameter, return and heap transfers. `Statement.Kind` names: `NORMAL`, `PHI`, `PI`, `CATCH`, `PARAM_{CALLER,CALLEE}`, `NORMAL_RET_{CALLER,CALLEE}`, `EXC_RET_{CALLER,CALLEE}`, `HEAP_PARAM_{CALLER,CALLEE}`, `HEAP_RET_{CALLER,CALLEE}`, `METHOD_ENTRY`, `METHOD_EXIT`.
- **All enum choices in the checked source:** `DataDependenceOptions` → `FULL`, `NO_BASE_PTRS`, `NO_BASE_NO_HEAP`, `NO_BASE_NO_EXCEPTIONS`, `NO_BASE_NO_HEAP_NO_EXCEPTIONS`, `NO_HEAP`, `NO_HEAP_NO_EXCEPTIONS`, `NO_EXCEPTIONS`, `NONE`, `REFLECTION`, `REFLECTION_THRU_HEAP`. `ControlDependenceOptions` → `FULL`, `NONE`, `NO_EXCEPTIONAL_EDGES`, `NO_INTERPROC_EDGES`, `NO_INTERPROC_NO_EXCEPTION`. Broader framework APIs excluded.
- **Walkthrough D — the wiki's `println` seed:** build the call graph from entry points with `makeCallGraph` and obtain `getPointerAnalysis`. Find the first `println` in `main`, use `NormalStatement` with its node and instruction index. Compare `Slicer.computeBackwardSlice(statement, cg, pa)` with the version taking `NO_BASE_PTRS` and control `NONE`. Investigate missing conditionals before accepting a thin slice. `computeForwardSlice` follows effects, `CISlicer` offers context-insensitive thin slicing. `PDFSlice` is an example Eclipse driver. Rebuild after classpath or entry changes. Output statements form a closure, not necessarily an executable program. SSA can eliminate copies.

### 14. Soot, classic

Rolling [README](https://raw.githubusercontent.com/soot-oss/soot/develop/README.md), legacy [command tutorial](https://www.sable.mcgill.ca/soot/tutorial/usage/) and [phase tutorial](https://www.sable.mcgill.ca/soot/tutorial/phase/), checked against [develop options XML](https://raw.githubusercontent.com/soot-oss/soot/develop/src/main/xml/options/soot_options.xml). Java bytecode representations include Baf, Jimple, Shimple and Grimp.

- **CLI:** `java soot.Main` with `-w`/`-whole-program`, `-ws`/`-whole-shimple`, `-pl`/`-phase-list`, `-ph`/`-phase-help`, `-p`/`-phase-option`, `-dump-body`, `-dump-cfg`, `-show-exception-dests`, `-throw-analysis`, `-omit-excepting-unit-edges`, `-trim-cfgs`. Example: `java soot.Main -w -p cg.spark on -dump-cfg jb Example`. Dumping requests CFGs actually built in the named phase. `ALL` requests all phases.
- **Call graph phases:** `cg` options `enabled`, `add-exception-edges`, `safe-forname`, `safe-newinstance`, `library`, `verbose`, `jdkver`, `all-reachable`, `implicit-entry`, `trim-clinit`, `reflection-log`, `guards`, `types-for-invoke`, `resolve-all-abstract-invokes`. `cg.cha` has `enabled`, `verbose`, `apponly`. Other declared constructors `cg.spark`, `cg.paddle`. Selected Spark controls: `on-fly-cg`, `vta`, `rta`, `field-based`, `types-for-sites`, `simplify-sccs`, `propagator`, `set-impl`, `dump-html`, `dump-pag`, `dump-solution`, `dump-types`, `dump-answer`, `cs-demand`, `lazy-pts`, `geom-pta`. Omitted Spark tuning, Paddle internals, unrelated transformation phases and I/O flags are in the XML.
- **Read:** classic `Scene.v().getCallGraph()` and `edgesOutOf` expose potential calls. CFG DOT captures unit or block successors and, depending on policy, exception edges. Recreate from matching classes and phase. Compare before trimming exception edges when reviewing early exit behavior.

### 15. SootUp

Rolling [README](https://raw.githubusercontent.com/soot-oss/SootUp/develop/README.md), [call graph guide](https://soot-oss.github.io/SootUp/latest/callgraphs/) and [CallGraph interface](https://raw.githubusercontent.com/soot-oss/SootUp/develop/sootup.callgraph/src/main/java/sootup/callgraph/CallGraph.java). Separate successor API, Java scope.

- **API:** create `ClassHierarchyAnalysisAlgorithm` or `RapidTypeAnalysisAlgorithm` with a view, then `initialize` with entry signatures. `CallGraphScope.filter` controls expansion. `DefaultCallGraphScope` skips library bodies. `ExcludedCallsCollectingCallGraphScope.getVisitedExcludedMethods()` records the skipped methods.
- **Graph interface, principal traversal and export methods:** `getMethodSignatures`, `getCalls`, `callTargetsFrom`, `callSourcesTo`, `callsFrom`, `sortedCallsFrom`, `callsTo`, `containsMethod`, `containsCall`, `callCount`, `getEntryMethods`, `toDotEdge`, `exportAsDot` with optional comparator. `Call` exposes `sourceMethodSignature`, `targetMethodSignature`, `invokableStmt`, `implicitInvocation`, `isImplicit`, `getLineNumber`.
- **Agent use:** compare `cg.callsFrom(entryMethodSignature)` with the excluded set before classifying a leaf. Edges into skipped methods survive. DOT can show caller, target and source line. Reinitialize with a changed view or scope. A library leaf with no outgoing edges is an analysis boundary.

### 16. Meta Infer

**1.3.0** [manual index](https://fbinfer.com/docs/man-infer/), [main manual](https://fbinfer.com/man/1.3.0/infer.1.html), [debug manual](https://fbinfer.com/man/1.3.0/infer-debug.1.html), [workflow](https://fbinfer.com/docs/infer-workflow/), rolling [README](https://raw.githubusercontent.com/facebook/infer/main/README.md). README lists Java, C++, Objective-C and C. No direct Rust claim.

- **CLI, manual index:** `infer` → `analyze`, `capture`, `compile`, `debug`, `explore`, `help`, `report`, `reportdiff`, `run`. Example: `infer capture -- javac Test.java` then `infer debug --procedures --procedures-callees --procedures-cfg`. For an incremental build ensure initial capture covers every intended compilation. `--results-dir`, `--changed-files-index`, `--incremental-analysis`, `--mark-unchanged-procs` affect scope or reuse.
- **`infer debug` inventory** with affirmative/negative pairs listed once: `--global-tenv`, `--procedures`, `--source-files`, `--dump-json-specialized-call-graph`, `--dump-json-summaries`, `--complete-capture-from`, `--extract-capture-from`, `--export-textual`, `--preanalysis-html`, `--select`, `--help`, `--help-format`, `--help-full`. Prefix `--procedures-` → `attributes`, `call-graph`, `callees`, `cfg`, `definedness`, `filter`, `name`, `source-file`, `summary`, `summary-json`, `summary-skip-empty`. Prefix `--source-files-` → `call-graph`, `call-graph-partition`, `cfg`, `filter`, `freshly-captured`, `procedure-names`, `type-environment`.
- **Separate lineage graph options in the main manual:** `--lineage`, `--lineage-only`, `--lineage-field-depth`, `--lineage-field-width`, `--lineage-field-max-cfg-size`, `--lineage-variant-width`, `--lineage-max-cfg-size`, `--lineage-include-builtins`, `--lineage-json-report`, `--lineage-keep-temporaries`, `--lineage-seed`, `--no-lineage-dedup`, `--no-lineage-prevent-cycles`, `--lineage-source`, `--lineage-sink`, `--lineage-sanitizers`. Some options explicitly refer to Erlang or experimental APIs. Do not assume availability across frontends. Other checker and build integrations excluded.
- **Read:** distinguish `infer-out/captured/syntactic-call-graph.dot` (procedure edges), `file-call-graph.dot` (translation units), per-procedure CFGs and `specialized_call_graph.json`. Check `--source-files-freshly-captured` and definition status before relying on a missing callee. A specialization or summary is a separate analysis product.

## Proposed experiments

All three are **proposed** additions to the [candidate `inspect` workflow](candidates.md#the-smallest-useful-command-surface). Begin with hand-assembled answers. `--build` is a [proposal](candidates.md#1-carry-the-build-through-every-answer), not a v2.1.5 switch. Preserve existing output unless requested. No query should launch Cargo silently.

### Proposed 1. Pair a write operand with its return

Start with one direct helper. Select the Cargo build, snapshot, compilation unit, concrete body, MIR stage, basic block and statement or terminator. Store destination place, projections, operand definitions and operations. Record `SwitchInt` outcomes on successor edges. Walk backward from the write argument and the returned payload to the nearest common definition. Render the differing suffix even when both depend on the same input. Borrow Flowistry's narrow selection and CodeQL's expandable steps.

**Rust counterexample:** after deriving `word = input << 2`, a `simulate` gate removes `write(word)` while another variant uses `write(word ^ 1)`. All return `Some(word)`. **Reject if** a controlled fixture for `42` cannot distinguish `write(168)`, no write in this build, and `write(169)` with a host observer initialized to a distinct sentinel. Add input `101` to take the rejection branch. Reverse index order. Reject if the view infers device acknowledgment, reports a universal equality from common ancestry, or mixes branches or snapshots.

### Proposed 2. Match each return to its own caller

Use WALA's distinct call-side and callee-side nodes with an explicit call-site key. Bind actual argument to formal parameter and return place to this call's destination. Traverse back only through the corresponding site. Keep normal return, residual and unwind edges separate. Preserve a field projection through a direct mutable borrow. End the explanation at unresolved aliases or dynamic receivers.

**Rust counterexample:** `copy_id(a.generation)` and `copy_id(b.generation)` on one line share a helper. Only the second result sets `b.ready` after an equality check. A definition-only graph admits a false path from `a` through the return to `b`. **Reject if** unequal generations yield that witness. Swap the second argument to `a.generation` and require the new path, including its distinct column and controlling comparison. Replace the helper with an unresolved function pointer and reject any definitive negative without target coverage.

### Proposed 3. Make the first missing edge visible

Combine SootUp's excluded frontier with Infer's capture status. Return one witness plus the selected scope, producer and age per step, visited sites, first unexpanded boundary and reason. Separate search exhaustion from output truncation. A display limit can hide a found witness. A search limit can leave reachability unknown. Compare expected and examined **site IDs** with a set difference. Preserve compiler-positive rows even when analyzer definitions are missing.

**Rust counterexample:** a fifth wrapper forwards a `MutexGuard` to a helper. Another revision drops it before that call. An old snapshot and a four-call search can conceal the change. **Reject if** the four-call result claims the guard was released, or increasing the budget on fresh evidence cannot distinguish the revisions. Force a failed refresh and require a prior-evidence label. Duplicate one examined site and remove a different one, preserving count. Reject if coverage still says complete.

**Reject for v2.1.6:** materializing every path in one build-agnostic transitive closure. It can join mutually exclusive feature selections, erase matched returns and multiply recursive paths. Keep direct typed facts, derive bounded witnesses on request and show the first gap. A call into the [discarding audit helper](candidates.md#what-can-the-graph-establish) still cannot substantiate a recorded event.

## Second-pass corrections and gaps

| Initial reading | Correction from the command or API reference |
|---|---|
| A path query can be exported with `--format=dot` | CodeQL `database analyze` reserves DOT, DGML and graphtext for `@kind graph`. Path alerts have a separate path cap. The manual includes both `execute query-server` and `execute query-server2`. |
| Joern depth is 20 | The slice DDG budget differs from the shell and launcher call budgets. Source also adds `--parallelism` and `--repr cpg` beyond the short docs. |
| A commercial cross-file flag implies Rust cross-file analysis | The Semgrep Rust matrix advertises cross-function. CE lists single-function. MCP registration is further filtered by runtime mode. |
| rust-query's first query will always compile automatically | The server's `snapshot()` returns a no-index error. Plan for explicit `index` despite the README shortcut. |
| `dot-ddg-only` is another pipeline pass | The LLVM registry has `dot-ddg`. `-dot-ddg-only` configures its printer. Doxygen's `CLASS_DIAGRAMS` is obsolete in the checked tag. |
| DG's example script is `slicer-diff.sh` | The repository file is `sliced-diff.sh`. The wiki shorthand `RETURN_CALLER` in WALA also needs refinement into normal or exceptional return kinds. |
| Classic Soot phases all carry over | The legacy tutorial lists `wjap.cgg` and `jap.cgtagger`. Those names were not found as aliases in the checked develop XML. SootUp uses a separate graph API. |

**Access and unresolved leads, 2026-12-25:**

- The [Doxygen web manual](https://www.doxygen.nl/manual/config.html) returned a holding page. The guessed `doc/doxygen_usage.doc`, `src/doxygen_main.cpp`, `src/doxygenmain.cpp` and `src/doxygenapp.cpp` URLs failed. The tagged `.dox` sources, `src/doxygen.cpp` and `config.xml` above were readable. No debug help was executed.
- [Semgrep's guessed Rust page](https://docs.semgrep.dev/languages/rust), [Codyze's guessed DSL page](https://www.codyze.io/CPG/dsl/), [nightly rustc trait URL](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_mir_dataflow/trait.Analysis.html) and an inferred Infer raw man-page path returned 404. Used product matrices, query and traversal references, rustc source and versioned Infer HTML instead. The old CodeQL VS Code results URL and a second legacy route failed. The two current GitHub UI guides above worked.
- GitHub repository search worked, later contents API requests for CGA, rude, Doxygen and rust-query were rate-limited. Raw source resolved the relevant paths, including rude on `master` after `main` failed, CGA's `args/mod.rs` and the separate Flowistry CLI parser. DuckDuckGo challenged the search, crates.io search returned 403, Google required script execution and Bing gave generic results. No claims rely on these results.
- Unconfirmed adjacent leads: [Charon](https://github.com/AeneasVerif/charon), [cargo-callgraph](https://github.com/robinmoussu/cargo-callgraph) from CGA's alternatives and [ARISTODE's LLVM PDG](https://github.com/ARISTODE/program-dependence-graph) from repository search. Their command sets were not reviewed. Private installations, plan-specific hosted tool catalogs, unpublished frontends, exact compiler-version interoperability and actual precision on Parseltongue fixtures remain untested.

## Which calls survived the build or ran?

Parent review of rolling upstream documentation, 2026-12-25. These command groups are documented, with the inventory bounded to the references shown. No target hardware or trace backend was exercised.

| Tool and primary reference | Documented commands | What the graph means |
| --- | --- | --- |
| [cargo-call-stack](https://github.com/japaric/cargo-call-stack#readme) | `cargo +nightly call-stack --example app main > cg.dot` selects the start symbol. Options include `--target`, `--features` and `-h`. | Static analysis of the binary it builds with LTO. Especially relevant to embedded programs. Missing indirect edges, recursion and inline assembly can invalidate a stack budget. The README records a 2023 nightly. Treat compatibility as unverified. |
| [uftrace README](https://github.com/namhyung/uftrace#readme) and [manual](https://github.com/namhyung/uftrace/blob/HEAD/doc/uftrace.md) | Under `uftrace` the manual lists `record`, `replay`, `live`, `report`, `info`, `dump`, `recv`, `graph`, `script`, `tui`. The README includes `graph main`, `replay --srcline` and `dump --format=chrome`. | Traced functions for a run. The README includes Rust. Compare trace coverage and symbol availability before interpreting an absent edge. |
| [LLVM XRay](https://llvm.org/docs/XRay.html) | The guide lists `llvm-xray extract`, `account`, `convert`, `graph`, `stack`. | The instrumentation map describes sites. The DOT graph describes call relationships found in a trace. A missing instrumentation site makes negative evidence weak. Rust build integration unverified. |
| [Valgrind Callgrind](https://valgrind.org/docs/manual/cl-manual.html) | `valgrind --tool=callgrind PROGRAM`, `callgrind_control -b`, `callgrind_control -d`, `callgrind_annotate --tree=both callgrind.out.PID`. Selected options for recording, dumping and seeing callers and callees. | Attributes event costs to observed functions and call relationships. Recursive cycles complicate inclusive costs. |
| [flamegraph-rs](https://github.com/flamegraph-rs/flamegraph#readme) | `flamegraph -- /path/to/binary` or `cargo flamegraph` with `--bin`, `--bench`, `--example`, `--test`, `--unit-test`, `--package`, `--profile`, `--features`, `--no-default-features`. `--flamechart` retains time order. Selected flags. | Stack samples on a typical Linux profiling run. A wide frame represents sample weight. A short, consequential write can be missed entirely. |

**Proposed test for Parseltongue.** Feed the same graph a sampled profile with no visible write and a watchpoint log with one write for the same artifact. Preserve the watchpoint event, attach a sampling limitation to the profile and reject a merge when the artifact changes. On firmware, keep a device acknowledgement separate from both.
