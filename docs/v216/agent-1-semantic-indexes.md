# Compiler and code search indexes for Rust review

[v2.1.6 candidates](candidates.md) · Research date **2026-12-25** · Documentation and source review, no tool benchmarks

**Can I delete `audit_log`?** In [the repository experiment](candidates.md#2-make-every-empty-answer-explain-itself), the selected Rust build has a caller at line 48. The default-feature symbol index has zero definitions. Even finding the definition at line 72 leaves another question: [the body discards its argument](candidates.md#what-can-the-graph-establish). A review needs to distinguish three answers: “I found the name”, “this build calls it” and “this write happened”.

The most useful precedent is **a coverage check for each operation**. Jarvis documents a missing-capability response for references even when syntax can still produce an outline. Rust-analyzer gives a concrete reason to do this: its SCIP emitter at the tag below creates definition occurrences while leaving relationship and diagnostic lists empty. A successful export cannot certify `impls`, `diag` or a direct call. [Proposed trials](#three-proposed-trials-for-parseltongue) apply this to an existing `inspect` response.

**Jump to:** [Comparison](#operation-comparison) · [Rust and exchange formats](#rust-and-exchange-formats) · [Stores and resolvers](#stores-and-resolvers) · [Syntax and source search](#syntax-and-source-search) · [Call paths and visual review](#call-paths-and-visual-review) · [MCP consumers](#mcp-consumers) · [Walkthroughs](#three-documentation-walkthroughs) · [Corrections and gaps](#second-pass-corrections-and-gaps)

## Method and scope

1. Read [v2.1.5](../../README.md#6-cli-reference), its [limits](../../README.md#8-build-verification-and-limits) and the [Rust decision and path criteria](candidates.md#what-lets-this-write-happen). Followed upstream READMEs to command references, schema guides and examples. Targeted public GitHub repository searches for `rust callgraph`, `call graph rustc`, `scip mcp` and `code search rust symbol index` in descriptions surfaced additional projects including cargo-callgraph, Crux and Jarvis. Read their primary material before including them.
2. Revisited dispatchers, option definitions, protocol schemas, producer source and release-specific docs. Where they conflict, this survey states which one supports the claim. A date or version labels a **reference**, not the version bundled with Parseltongue. Unless pinned, every entry uses rolling sources consulted on the date above. Commands and examples are documented forms or compositions of documented options. None of the surveyed products was installed, built or run here. Repository fixture results are attributed to the existing reports.

Scope: compiler, symbol and source indexes, cross-references and call queries. Inventories cover the named public references, including command names and relevant flags. Product-wide administration, development scripts, installation and uploads are outside scope. Large APIs are scoped inline. UI actions, language-server messages, query operators and MCP tools are identified separately. Sourcegraph's `src` CLI, GitHub navigation UI and package architecture analysis are excluded. Public documentation can cover a private implementation or paid installation. No private tenant, unpublished tool or private code was accessed. This is a bounded survey, not a census of the internet.

## Operation comparison

Read each row as the strongest useful answer in the cited scope. A static candidate set does not tell us which path ran.

| Question | First operation | Unit returned | Check before relying on it |
|---|---|---|---|
| What could match this issue? | Zoekt `sym:`, OpenGrok `defs:`, rustdoc `T -> U` | Text hit, tagged definition or signature candidate | Indexed revision, parser or generated docs, crate filters |
| Where is the syntax? | Tree-sitter `query` or `tags`, Ctags `readtags` | Capture range or tag | Qualified calls, macros and inactive `cfg` branches |
| Which definition does this use name? | Stack graphs `query definition`, LSP `textDocument/definition` | Binding path endpoint or locations | Loaded language rules or editor workspace |
| What survives an offline export? | `scip print --json`, LSIF `next` and `item` | Occurrence or precomputed method result | Producer capabilities, encoding, local IDs, source state |
| Is it a reference or a call? | Kythe `xrefs --references call`, cscope `-3` | Typed anchors or parser matches | Static target, parser precision, build and page coverage |
| Who might dispatch here? | Go `callgraph -algo=vta`, Understand **Called By** | Possible caller edges | Algorithm, test roots, overrides, missing code |
| Which route should I read? | `digraph somepath`, Sourcetrail **To Target Symbol** | Path or filtered subgraph | Dropped labels, depth, mutually exclusive branches |
| What changed under my cursor? | clangd `FileIndex`, rust-analyzer `expandMacro` | Overlay references or expansion | Buffer revision versus persisted index |
| Can I join symbols and sites? | Glean `query`, `:expand`, `:more` | Predicate facts | Schema, database instance and paging |
| Is the negative answer complete? | Jarvis `getIndexStatus`, Crux `scip_map` | Provider coverage or display remainder | Unknown freshness is separate from truncation |
| Did this Rust build insert a cleanup? | v2.1.5 `hazards`, SQL over `v2_edges` | Compiler site, owner, relation and proof | Target, panic strategy, fallback and prior rows |

## Rust and exchange formats

### 1. rust-analyzer — live navigation and two different exports

[README](https://github.com/rust-lang/rust-analyzer/blob/master/README.md) · [CLI grammar, tag 2026-09-07](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/flags.rs) · [rolling grammar](https://github.com/rust-lang/rust-analyzer/blob/master/crates/rust-analyzer/src/cli/flags.rs) · [configuration](https://rust-analyzer.github.io/book/configuration.html)

Rust source plus workspace configuration feeds editor answers for names, types and source ranges. A live buffer can move ahead of a disk export. Record which one supplied a location. The CLI grammar explicitly disclaims subcommand stability.

**CLI, all named commands at the tag**, prefix `rust-analyzer`:

- Default `lsp-server` with `--version` or `--print-config-schema`. Stdin tools `parse` (`--json`, `--no-dump`), `symbols`, `highlight` (`--rainbow`). Structural `search` takes patterns and optional `--debug SNIPPET`, `ssr` takes rewrite rules.
- Workspace `analysis-stats PATH` supports `--only`, `--with-deps`, `--no-sysroot`, `--no-test`, `--output csv`, `--parallel`, `--randomize`, `--run-all-ide-things`, `--run-term-search`, `--validate-term-search`, and `--skip-` + `lang-items`, `lowering`, `inference`, `mir-stats`, `data-layout`, `const-eval`. `diagnostics PATH --severity error` (also `warning`, `weak`), `unresolved-references PATH`, `prime-caches PATH --num-threads N` and `analysis-stats` support `--disable-build-scripts`, `--disable-proc-macros`, `--proc-macro-srv PATH`. `run-tests PATH` and `rustc-tests PATH --filter TEXT` use the interpreter. Avoid treating analysis as a passive file read.
- `lsif PATH` and `scip PATH` take `--exclude-vendored-libraries`. `scip` takes `--output PATH` (default `index.scip`), `--config-path FILE` and `--num-threads N`. The rolling grammar also accepts `lsif --num-threads N`. No equivalent LSIF Cargo config switch appears there.

**Producer check.** [LSIF at the tag](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/lsif.rs) sets `all_targets: true`, `set_test: true`, emits metadata version `0.5.0` with UTF-16 and writes definitions, references, hover, folding and monikers. [SCIP loading](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/scip.rs#L39-L65) reads JSON into client configuration, uses `config.cargo(None)` and loads build output directories and proc macros. [Occurrence generation](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/scip.rs#L182-L228) uses UTF-8 offsets, sets `Definition` when file and range match, leaves diagnostics empty and skips empty documents. [Symbol creation](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/scip.rs#L300-L339) initializes empty relationships and describes duplicate-symbol hazards just above it. Inspect actual emitted fields before promising a capability.

**Freshness trap:** at this tag [`tool_info.arguments` is empty](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/scip.rs#L77-L89) and [document text is empty](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/scip.rs#L217-L228). Save the effective configuration and source revision at export time. The index alone cannot reproduce which feature set supplied a location.

**LSP extensions.** All `Method:` names from the [rolling extension reference](https://rust-analyzer.github.io/book/contributing/lsp-extensions.html), grouped by exact prefix:

| Prefix | Requests | Notifications |
|---|---|---|
| `rust-analyzer/` | `analyzerStatus`, `reloadWorkspace`, `rebuildProcMacros`, `viewSyntaxTree`, `viewHir`, `viewMir`, `getFailedObligations`, `interpretFunction`, `viewFileText`, `viewItemTree`, `viewCrateGraph`, `expandMacro`, `relatedTests`, `fetchDependencyList`, `viewRecursiveMemoryLayout` | `runFlycheck`, `clearFlycheck`, `cancelFlycheck` |
| `experimental/` | `parentModule`, `joinLines`, `onEnter`, `ssr`, `matchingBrace`, `runnables`, `discoverTest`, `runTest`, `externalDocs`, `openCargoToml`, `moveItem` | `discoveredTests`, `endRunTest`, `abortRunTest`, `changeTestState`, `appendOutputToRunTest`, `serverStatus` |

At a cursor, `viewMir` returns analyzer debug text, `expandMacro` exposes generated code and `relatedTests` returns test information. `viewCrateGraph` returns SVG, with `full: true` including non-workspace crates. These have different units of evidence from a rustc MIR site.

**Standard LSP 3.17, navigation subset** ([full protocol](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/), [analyzer features](https://rust-analyzer.github.io/book/features.html)): `textDocument/` + `declaration`, `definition`, `typeDefinition`, `implementation`, `references`, `documentHighlight`, `documentSymbol`, `hover`, `moniker`, `prepareCallHierarchy`, `prepareTypeHierarchy`. Continue with the returned item via `callHierarchy/incomingCalls`, `callHierarchy/outgoingCalls`, `typeHierarchy/supertypes`, `typeHierarchy/subtypes`. `workspace/symbol` and `workspaceSymbol/resolve` search and resolve workspace symbols. Check advertised capabilities. The protocol list makes no claim that one server supports every method. Call items and `fromRanges` let an agent return to individual sites. Document synchronization, edits, formatting and other protocol families are outside this inventory.

### 2. SCIP — symbol identity, validation and snapshots

[Protocol README](https://github.com/scip-code/scip/blob/main/README.md) · [v0.10.0 schema](https://github.com/scip-code/scip/blob/v0.10.0/scip.proto) · [v0.10.0 command reference](https://github.com/scip-code/scip/blob/v0.10.0/docs/CLI.md) · [print argument handling](https://github.com/scip-code/scip/blob/v0.10.0/cmd/scip/print.go)

An `Index` protobuf stores metadata, documents and external symbol information. Join a document's `Occurrence` range to a symbol, then to `SymbolInformation`. Global symbols encode scheme, package and descriptors. A `local` ID is scoped to its document. Decode `position_encoding` before comparing spans. `symbol_roles` is a bitset: `Definition`, `Import`, `WriteAccess`, `ReadAccess`, `Generated`, `Test`, `ForwardDefinition`. `Relationship` flags are `is_reference`, `is_implementation`, `is_type_definition`, `is_definition`. None is a universal call-site flag. A reference could take a function's address. Save source revision and build selection alongside each regenerated artifact.

**CLI, all commands**, prefix `scip`:

- `lint FILE` flags possible problems. `print --json FILE` is the scriptable view, `--color` controls terminal output. `stats --from FILE --project-root DIR` summarizes the artifact.
- `snapshot --from FILE --to DIR --project-root DIR --strict --comment-syntax TEXT` produces caret-annotated golden files. `test --from FILE --comment-syntax TEXT --filter FILE --check-documents` compares expectations, with repeatable `-f`/`--filter`. The former can reveal unexpected sites, the latter checks specified cases.
- `expt-convert --output DB --cpu-profile FILE` is experimental SQLite conversion, with occurrences opaque blobs. `help`/`h`, `--help`/`-h`, `--version`/`-v`. This CLI consumes indexes. Choose a producer separately.

### 3. SCIP producers — what selects the input graph?

These are independent command surfaces. Each run reflects the inputs the producer actually saw. The table inventories indexing commands in the linked quick starts and option sources, excluding build-system commands and compiler passthrough options. Rust is covered in §1. Membership in this family does not guarantee equal role, dependency or implementation coverage.

| Producer and primary reference | Documented CLI and graph controls | Boundary to check |
|---|---|---|
| [TypeScript, JavaScript, Svelte](https://github.com/sourcegraph/scip-typescript/blob/main/README.md) · [options](https://github.com/sourcegraph/scip-typescript/blob/main/src/CommandLineOptions.ts) | `scip-typescript index`, `--cwd`, `--output`, `--infer-tsconfig`, `--npm-workspaces`, `--pnpm-workspaces`, `--yarn-workspaces`, deprecated `--yarn-berry-workspaces`, `--progress-bar`, `--no-progress-bar`, `--no-global-caches`, `--max-file-byte-size` | Inferred JS config, generated SvelteKit config, missing types and size limits can change coverage. |
| [Go](https://github.com/sourcegraph/scip-go/blob/main/README.md) · [command structs](https://github.com/scip-code/scip-go/blob/main/cmd/scip-go/main.go) | `scip-go` defaults to `index` with package patterns `./...`, also `packages`, `missing`. `--module-root`, `--module-path`, `--module-version`, `--repository-remote`, `--go-version`, `--skip-implementations`, `--skip-tests`, index `--output`/`-o` (`-` for stdout) | Ask `missing` before claiming no document. README's `--module-name` differs from the current `ModulePath` field. Driver-based indexing has a cross-repo caveat. |
| [Python](https://github.com/sourcegraph/scip-python/blob/scip/README.md) | `scip-python index . --project-name=NAME`, `--project-version`, `--target-only=src/subdir`, `--project-namespace`, `--environment=env.json` | Package environment replaces pip discovery when supplied. A subtree is partial. |
| [Java and Kotlin](https://github.com/sourcegraph/scip-java/blob/main/docs/getting-started.md) · [manual](https://github.com/sourcegraph/scip-java/blob/main/docs/manual-configuration.md) | `scip-java index`, custom build args after `--`, `scip-java aggregate $TARGETROOT` merges per-file output. Bazel section shows `--bazel-scip-java-binary` | Automatic Maven/Gradle build can clean outputs. The matrix lists Kotlin for Gradle, not Maven. Guide separately documents Bazel since v0.8.24 despite an earlier two-tool warning. Cross-repository navigation requires dependency metadata. |
| [C and C++](https://github.com/sourcegraph/scip-clang/blob/main/README.md) | `scip-clang --compdb-path=build/compile_commands.json`, `--show-compiler-diagnostics` | Run at project root. A sample compilation database is good for diagnosing header paths, insufficient for a workspace negative. |
| [Ruby](https://github.com/sourcegraph/scip-ruby/blob/master/README.md) · [SCIP-specific flags](https://github.com/sourcegraph/scip-ruby/blob/master/docs/scip-ruby/CLI.md) | `bundle exec scip-ruby .`, `--cache-dir`, `--gem-metadata`, `--gem-map-path`, `--index-file`, `--unquiet` | Sorbet-based, best effort on `typed: false`. Compatibility mode derived from a lockfile pin participates in cache identity. |
| [C# and Visual Basic, NuGet 0.2.16](https://www.nuget.org/packages/scip-dotnet/0.2.16) | `scip-dotnet index`, `--working-directory PATH`, `--version` | Published tool guide describes `index.scip` at the indexed root. No independent source-level flag audit. |
| [Dart 1.8.1](https://pub.dev/packages/scip_dart/versions/1.8.1) · [README](https://github.com/Workiva/scip-dart/blob/master/README.md) | `dart pub global run scip_dart ./` | Resolve dependencies first. Inspect the resulting `index.scip` from that project root. |
| [PHP](https://github.com/davidrjenni/scip-php/blob/main/README.md) | `vendor/bin/scip-php` | Requires root `composer.json`, lockfile, installed dependencies and current autoloader. |
| [Swift](https://github.com/jarvis-intelligence/scip-swift/blob/main/README.md) · [single](https://github.com/jarvis-intelligence/scip-swift/blob/main/Sources/scip-swift/Commands/IndexCommand.swift) · [multi](https://github.com/jarvis-intelligence/scip-swift/blob/main/Sources/scip-swift/Commands/IndexManyCommand.swift) | `scip-swift index REPO` (`index` implicit), `--output`, `--build-tool` (`swiftpm`, `xcodebuild`), `--scheme`, `--destination`, `--index-only`, `--no-demangle`. `index-many A B` with `--output-dir` or `--merge --merged-output FILE`. Both accept `--configuration`, `--cache-dir`. Root `--version`. | macOS 14+. Builds unless `--index-only` reuses a cached IndexStore. [Manifest](https://github.com/jarvis-intelligence/scip-swift/blob/main/Sources/scip-swift/Caching/IndexManifest.swift) tracks toolchain, symbol format and overload table. An unchanged file can need new symbol IDs after an edit elsewhere. |
| [Debian packaging files](https://github.com/jelmer/debian-lsp/blob/main/README.md) · [manifest, 0.1.12](https://github.com/jelmer/debian-lsp/blob/main/Cargo.toml) · [CLI](https://github.com/jelmer/debian-lsp/blob/main/src/main.rs#L3184-L3244) | `debian-lsp` defaults to stdio. `check PATH...` supports `--sarif` or `--rdjsonl`, optionally `--no-multiarch-hints`. `debian-lsp scip . --offline` accepts `--output`/`-o`, `--project-root`. | `scip` is a non-default build feature. [Offline emission](https://github.com/jelmer/debian-lsp/blob/main/src/main.rs#L3587-L3626) keeps built-in diagnostics but skips network checks and live bug summaries. The CLI root is positional despite `--root=` in recorded metadata. |

**What to test as a consumer:** the [Swift hierarchy fixtures](https://github.com/jarvis-intelligence/scip-swift/blob/main/README.md#hierarchy-answerability-oracles-callhierarchytypehierarchy-rel-02rel-03) check both incoming and outgoing answers reconstructed from occurrences. Their rule uses access bits and the nearest preceding function definition. Copy the bidirectional fixture test, not the inference rule. The Rust producer above does not emit those access bits, and a nested function may be the closest definition without owning the next call.

### 4. LSIF — precomputed request results

[Specification 0.6.0](https://microsoft.github.io/language-server-protocol/specifications/lsif/0.6.0/specification/) · [Microsoft README](https://github.com/microsoft/lsif-node/blob/main/README.md) · [dispatcher](https://github.com/microsoft/lsif-node/blob/main/lsif/src/main.ts)

Follow `contains` from a document to the matching range. Check the requested method edge there, then follow `next` to a shared `resultSet` when needed. `item` edges connect results to sites, distinguishing declarations, definitions and references. `moniker`, `attach` and `packageInformation` support identity across dumps. An agent can answer a position query offline, provided it still has the same document. Regenerate after edits.

**Protocol edges** under `textDocument/`: `definition`, `declaration`, `hover`, `references`, `implementation`, `typeDefinition`, `foldingRange`, `documentLink`, `documentSymbol`, `diagnostic`, `semanticTokens/full` (section heading, its example shortens the label). The Microsoft TypeScript README explicitly flags gaps with overloads, type declarations, links and implementations. The Rust exporter above declares a different format version.

**`lsif` CLI, all four registered commands:**

- [`tsc`](https://github.com/microsoft/lsif-node/blob/main/tsc/src/args.ts) `-p tsconfig.json --stdout` writes newline-delimited JSON by default. Controls include `--project`, `--outputFormat line` or `json`, `--id number` or `uuid`, `--workspaceRoot`, `--projectName`, `--noContents`, `--noProjectReferences`, `--typeAcquisition`, `--moniker strict` or `lenient`, `--package`, `--out`, `--log`, `--config`.
- [`npm`](https://github.com/microsoft/lsif-node/blob/main/npm/src/args.ts) `--stdin --package package.json --stdout` maps npm monikers, with `--in` and `--out` file alternatives. [`sqlite`](https://github.com/microsoft/lsif-node/blob/main/sqlite/src/args.ts) has `--in`, `--stdin`, `--out`, `--mode create` or `import`, `--format graph`, `--projectVersion`, `--compressOnly`, `--delete`.
- [`validate`](https://github.com/microsoft/lsif-node/blob/main/tooling/src/args.ts) `--in FILE` or `--stdin`. Standalone [validator](https://github.com/microsoft/lsif-node/blob/main/tooling/src/main.ts) `lsif-tooling --stdin`. The README's VS Code action is **Open LSIF Database**. Do not interpret its printed `||` between commands as a data pipe.

### 5. rustdoc — find candidates by type

[Rustdoc search grammar](https://doc.rust-lang.org/rustdoc/read-documentation/search.html) · [Cargo doc](https://doc.rust-lang.org/cargo/commands/cargo-doc.html) · [rustdoc flags](https://doc.rust-lang.org/rustdoc/command-line-arguments.html) · [unstable flags](https://doc.rust-lang.org/rustdoc/unstable-features.html)

Generated HTML indexes items, paths, parameters and return types. Use it to find an API when the issue describes types. Rebuild for the intended features. **CLI subset:** `cargo doc --no-deps --document-private-items --features audit` with selectors `--package`, `--workspace`, `--exclude`, `--lib`, `--bin`, `--bins`, `--example`, `--examples`, `--all-features`, `--no-default-features`, `--target`, `--profile`, `--manifest-path`, `--open`. Direct `rustdoc` has `--cfg`, `--extern`, `--edition`, `--crate-name`, `--crate-version`, `--document-private-items`. Hidden items still need the separate unstable `--document-hidden-items`. Theme, tests and general build options omitted.

**Search UI:** crate dropdown, **In Names**, **In Parameters**, **In Return Types**. Names accept spaces or `::`, quotes disable fuzzy name matching. Signature queries use commas, `->`, generics, associated bindings, `[]`, tuples, borrows and callable shapes. `stdout, [u8]` finds `Stdout::write`, `option<T>, (T -> bool) -> option<T>` finds `Option::filter`. Parameter order can differ, omissions are allowed, fields act like getters and unknown type names can become generics. A result need not be a function or a caller.

**All type-filter prefixes in the linked grammar**, append `:` to `mod`, `externcrate`, `import`, `struct`, `enum`, `fn`, `type`, `static`, `trait`, `impl`, `tymethod`, `method`, `structfield`, `variant`, `macro`, `primitive`, `associatedtype`, `constant`, `associatedconstant`, `union`, `foreigntype`, `keyword`, `existential`, `attr`, `derive`, `traitalias`, `generic`. `println!` also selects a macro.

## Stores and resolvers

### 6. Kythe — a call has its own anchor

[README](https://github.com/kythe/kythe/blob/master/README.adoc) · [schema](https://kythe.io/docs/schema/) · [call graph rules](https://kythe.io/docs/schema/callgraph.html) · [CLI guide](https://kythe.io/docs/kythes-command-line-tool.html) · [current registry](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/cli.go) · [binary](https://github.com/kythe/kythe/blob/master/kythe/go/serving/tools/kythe/kythe.go)

Indexers produce facts and typed edges about nodes identified by tickets. In `foo` calling `bar()`, the call anchor points by `childof` to `foo` and `ref/call` to `bar`. Follow `completedby` both ways across forward declarations. Overrides add candidates beyond the most specific static target. Preserve the anchor when presenting one caller with multiple sites. The README lists C++, Go and Java indexers. No Rust producer verified. Query the correct serving tables or API revision. Dirty-buffer patching can move spans without recompiling.

**`kythe` query binary, all registered commands**, with `--api TABLE`, `--json`, `--log_requests` and usage `help`, `commands`, `flags`. Extraction and serving administration are outside this binary.

- [`identifier`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_identifiers.go) filters `--corpora`, `--languages`. [`ls`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_ls.go) takes `--uris`, `--files`, `--dirs`, `--include_files_missing_text`.
- [`nodes`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_nodes.go) `--filters`, `--max_fact_size`. [`edges`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_edges.go) `--kinds`, `--targets_only`, `--count_only`, `--graphviz`, `--page_size`, `--page_token`. Example reverse filter: `--kinds '%/kythe/edge/defines'`.
- [`decor`/`decors`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_decor.go) `--span`, `--build_config`, `--workspace_uri`, `--corpus`, `--root`, `--path_prefix`, `--dirty`, `--format`, `--target_definitions`, `--extends_overrides`, `--semantic_scopes`. Also [`source`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_source.go), [`diagnostics`/`diags`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_diagnostics.go), [`docs`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/command_docs.go) with `--filters`, `--include_children`, `--render_marked_source`.
- [`xrefs`](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/commands_xrefs.go) separates `--definitions` (`binding` default, `full`, `all`, `none`), `--declarations` (`all`, `none`), `--references` (`noncall` default, `call`, `all`, `none`) and `--callers` (`direct` default, `overrides`, `none`). Other controls: `--build_config`, `--resolved_path_filters`, `--workspace_uri`, `--related_nodes`, `--filters`, `--node_definitions`, `--anchor_text`, `--semantic_scopes`, `--exclude_generated`, `--totals_only`, `--page_size`, `--page_token`. Keep a remaining page visible to the reviewer.

### 7. Meta Glean — ask for facts, then expand the expensive joins

[README](https://github.com/facebookincubator/Glean/blob/main/README.md) · [CLI](https://glean.software/docs/cli/) · [shell](https://glean.software/docs/shell/) · [Rust guide](https://glean.software/docs/indexer/lsif-rust/) · [SCIP schema](https://github.com/facebookincubator/Glean/blob/main/glean/schema/source/scip.angle) · [Angle](https://glean.software/docs/angle/intro/)

Facts have typed predicates, keys and references to other facts. `scip.Symbol`, `Definition`, `Reference`, `DefinitionLocation`, `ReferenceLocation`, `ReferenceTarget`, `DefinitionUses`, `DefinitionRole`, `ReferenceRole`, `EnclosingRange`, `EnclosingSymbol`, `IsImplementation` and `IsImplemented` are examples in the `scip` namespace. The [role schema](https://github.com/facebookincubator/Glean/blob/main/glean/schema/source/scip.angle#L104-L132) explicitly warns that a missing fact can mean the producer omitted a bit or the converter skipped roles. An agent cannot rule out a write from that absence. Angle supports projection, variables, type annotations, equality, `where` and nested predicate patterns. For example `src.File "project/myfile.js"` matches a file fact. Full schema, language-specific predicates and generated APIs exceed this scope.

- **CLI names on the reference page**, prefix `glean`: `list`, `create`, `write`, `finish`, `dump`, `delete`, `derive`, `index`, `query`, `restore`, `validate`, `validate-schema`, `stats`, `unfinish`. `--db NAME/INSTANCE` selects a dataset. `create --stacked DB` layers over a base subject to schema compatibility. `finish` marks a completed dataset. `unfinish` is for development. `query` supports `--page-bytes`, `--page-facts`, `--expand`, `--limit`, `--output`, `--stats`, `--profile`, `--timeout`, `--omit-results`, inline queries, `@file` or `-` for stdin.
- **Interactive** `glean shell --db-root DIR` or `--service HOST:PORT`. Shell reference names: `:database`, `:list`, `:list-all`, `:describe`, `:describe-all`, `:index`, `:load`, `:create`, `:schema`, `:use-schema`, `:reload`, `:edit`, `:limit`, `:more`, `:expand`, `:pager`, `:count`, `:profile`, `:debug`, `:statistics`, `:quit`. Quick start also shows `:db` and `:stat`. Page through limited answers before making a negative claim.
- **Rust** `glean index rust-scip DIR --db-root DB --db NAME/INSTANCE` uses rust-analyzer SCIP plus `scip-to-glean`. The Rust page also shows `:index rust-scip DIR`, despite the generic shell page's shorter language list. Prefer its explicit CLI recipe. Private custom indexers mentioned in the README are outside the public distribution.

### 8. Stack graphs — valid name-binding paths

[Project status](https://github.com/github/stack-graphs/blob/main/README.md) · [CLI README](https://github.com/github/stack-graphs/blob/main/tree-sitter-stack-graphs/README.md) · [subcommands](https://github.com/github/stack-graphs/blob/main/tree-sitter-stack-graphs/src/cli.rs) · [path rules](https://github.com/github/stack-graphs/blob/main/stack-graphs/src/paths.rs) · [index](https://github.com/github/stack-graphs/blob/main/tree-sitter-stack-graphs/src/cli/index.rs) · [query](https://github.com/github/stack-graphs/blob/main/tree-sitter-stack-graphs/src/cli/query.rs)

A reference pushes a symbol. Resolution follows scope and symbol operations until the definition pops it. Valid bindings start and end with empty stacks. This constrains paths that an unrestricted reachability search would accept. Per-file work can be reused without invoking a compiler. The implementation is in Rust, which does not establish Rust language-rule coverage. GitHub says it no longer supports or updates this repository.

**CLI** `tree-sitter-stack-graphs` with `cli` feature: `index SOURCE_DIR` (`-f`/`--force`, `--continue-from`, `--max-file-time`, `--stats`, `--verbose`, `--hide-error-details`, `--wait-at-start`), `status SOURCE_DIR`, `query definition SOURCE_PATH:LINE:COLUMN` (`query` accepts `--stats`, `--wait-at-start`), `clean` (`--delete` removes database), `init`, `match`, `parse`, `test`, [`visualize`](https://github.com/github/stack-graphs/blob/main/tree-sitter-stack-graphs/src/cli/visualize.rs) (default `stack-graph.html`), feature-gated `lsp`. SQLite can cache errors as well as successful work. Force reindex when rules change. Definition lookup prints source lines when available. A binding path supplies no execution order.

### 9. clangd — overlay a live AST on stored references

[Index design](https://clangd.llvm.org/design/indexing) · [SymbolIndex API](https://github.com/llvm/llvm-project/blob/main/clang-tools-extra/clangd/index/Index.h) · [indexer](https://github.com/llvm/llvm-project/blob/main/clang-tools-extra/clangd/indexer/IndexerMain.cpp) · [remote guide](https://clangd.llvm.org/guides/remote-index) · [configuration](https://clangd.llvm.org/config)

C/C++ precedent. Merge declarations by opaque `SymbolID`. A `Ref` links a symbol and a location, a `Relation` links two symbols with a kind. `MergedIndex` overlays an open-file `FileIndex` on broader data. `BackgroundIndex` queues compilation database entries, caches `.idx` shards and captures template instantiation references disabled elsewhere. A live hit can be useful while workspace coverage remains incomplete.

**Index CLI subset:** `clangd-indexer --executor=all-TUs compile_commands.json > clangd.dex`, or pass source files. `--format=yaml` or `--format=binary` (RIFF). `clangd -index-file=clangd.dex` loads a static artifact. `clangd-index-server proj.idx /proj` serves an offline index that needs regeneration. Config `Index.Background`, `Index.External` with `File` or `Server` and `MountPoint` govern coverage. External configuration implicitly suppresses background indexing under the mount unless re-enabled. Other server and Clang driver switches omitted.

**C++ lookup API:** `fuzzyFind`, `lookup`, `refs`, `containedRefs`, `relations`, `reverseRelations`, `indexedFiles`, `estimateMemoryUsage`. An agent should resolve the candidate ID and check index coverage before expanding to relations.

## Syntax and source search

### 10. Tree-sitter — map syntax even during a broken edit

[README](https://github.com/tree-sitter/tree-sitter/blob/master/README.md) · [CLI](https://tree-sitter.github.io/tree-sitter/cli/) · [command enum](https://github.com/tree-sitter/tree-sitter/blob/master/crates/cli/src/main.rs) · [navigation](https://tree-sitter.github.io/tree-sitter/4-code-navigation.html) · [Rust tags](https://github.com/tree-sitter/tree-sitter-rust/blob/master/queries/tags.scm)

Incremental concrete syntax trees connect named children to parents and fields. A query attaches captures to nodes. An application must persist results or feed edits back into its parser. Rust rules label functions, methods, modules, macros, traits and types. `@reference.call` matches plain identifiers, method fields and macro invocations in the linked file. A macro invocation is not a resolved Rust function call. A qualified path need not match the simple identifier pattern.

**CLI, complete command enum and aliases** after `tree-sitter`: `init-config`, `init` (`i`), `generate` (`gen`, `g`), `build` (`b`), `parse` (`p`), `test` (`t`), `version` (`publish`), `fuzz` (`f`), `query` (`q`), `highlight` (`hi`), `tags`, `playground` (`play`, `pg`, `web-ui`), `dump-languages` (`langs`), `complete` (`comp`).

- [`tags FILE`](https://tree-sitter.github.io/tree-sitter/cli/tags.html) prints tags. [`query QUERY_PATH FILE`](https://tree-sitter.github.io/tree-sitter/cli/query.html) prints matches or `--captures`. Both accept `--scope`, `--paths`, `--grammar-path`, `--config-path`, `--test-number`, `--time`, `--quiet`, `--rebuild`. Query additionally accepts `--lib-path`, `--lang-name`, `--test`, `--byte-range`, `--row-range`, `--containing-byte-range`, `--containing-row-range`. Containing ranges require the whole match to fit.
- **Query vocabulary:** `(function_item name: (identifier) @name) @definition.function` is the Rust rule. Other roles include `@definition.method`, `@definition.interface`, `@reference.implementation`. Tagging can use `@doc`, `#strip!`, `#select-adjacent!`. [Predicates and directives](https://tree-sitter.github.io/tree-sitter/using-parsers/queries/3-predicates-and-directives.html) include `#eq?`, `#match?`, negated and `any-` variants, `#any-of?`, `#is?`, `#is-not?`, `#set!`. Host handling matters. Grammar authoring, parser bindings and highlighting options omitted.

### 11. Universal Ctags and readtags — cheap, inspectable symbol tables

[README](https://github.com/universal-ctags/ctags/blob/master/README.md) · [ctags manual, 6.2.0](https://docs.ctags.io/en/latest/man/ctags.1.html) · [readtags manual, 6.2.0](https://docs.ctags.io/en/latest/man/readtags.1.html) · [Rust parser](https://github.com/universal-ctags/ctags/blob/master/parsers/rust.c#L58-L71)

`ctags` maps names to files and addresses, with optional kind, scope, signature and role fields. Reference tags depend on the parser. Regenerate after edits. An agent can inspect `ctags --list-kinds-full=Rust` and `ctags --list-roles=Rust` before looking for callers. The linked Rust kind table lists `module`, `struct`, `interface`, `implementation`, `function`, `enum`, `typedef`, `variable`, `macro`, `field`, `enumerator`, `method`, `constant`.

- **CLI**, no subcommand required: `ctags -R --languages=Rust -f tags src`. Filter with `--kinds-Rust`, request fields with `--fields`, extras with `--extras=+r` for supported references, `--roles-<LANG>.<kind>` for role selection. `--output-format` values `u-ctags`, `e-ctags`, `etags`, `xref`, `json`. Check `--list-output-formats` and `--list-features` for the build.
- **Discovery flags** with prefix `--list-`: `aliases`, `excludes`, `extras`, `features`, `fields`, `kinds`, `kinds-full`, `languages`, `map-extensions`, `map-patterns`, `map-rexprs`, `maps`, `mline-regex-flags`, `output-formats`, `params`, `pseudo-tags`, `regex-flags`, `roles`, `subparsers`. Parser-definition options and per-language parameters omitted.
- **`readtags` actions**: `NAME`, `-l`/`--list`, `-D`/`--list-pseudo-tags`. `readtags -t tags -en audit_log` requests extension fields and line numbers. Select input and matching via `-t`, `-s`, `-i`, `-p`. Output controls include `-A`, `-C`, `-E`, `-e`, `-n`, `-P`. Lisp-style expressions `-Q` filter, `-S` sort, `-F` format, with `-H filter`, `-H sorter`, `-H formatter` for the full operators. For instance `-Q '(eq? $kind "function")'` assumes long kind names were stored.

### 12. cscope — a small line protocol for C cross-references

[Project home](https://cscope.sourceforge.net/) · [project-hosted manual](https://cscope.sourceforge.net/cscope_man_page.html) (generated 2002, home announces 15.8a in 2012)

`cscope.out` indexes symbols, definitions, apparent calls, macros and includes. Changed files or changed input lists trigger incremental rebuilds. The fuzzy C parser can miss function-pointer cases. No Rust semantics verified. Agents get file, function, line and text rather than a stable symbol ID.

**All query fields in this manual**, counted from zero: `0` symbol, `1` definition, `2` functions called, `3` callers, `4` text, `5` **change** text (mutates files), `6` egrep pattern, `7` filename, `8` includers. `cscope -b -q -R` builds recursively with inverted lookup. `cscope -d -L -3 main` makes one lookup without updating. `-l` starts the line interface, where `3main` requests callers, `c` toggles case, `r` rebuilds and `q` exits. In the screen UI `Ctrl-R` rebuilds.

Other manual options: `-f` database, `-F` saved results, `-i` file list, `-I` include path, `-s` extra directory, `-k` kernel mode, `-P` path prefix with `-d`, `-p` displayed path components, `-u` force rebuild, `-U` timestamp check, `-C` ignore case, `-T` eight-character matching, `-c` uncompressed, `-e` suppress editor prompts, `-h`, `-V`. Screen paging and substitution keymaps omitted. Later assignment queries are unverified in this historical reference.

### 13. OpenGrok — definition search, history and a distinct REST vocabulary

[README](https://github.com/oracle/opengrok/blob/master/README.md) · [setup](https://github.com/oracle/opengrok/wiki/How-to-setup-OpenGrok) · [tools](https://github.com/oracle/opengrok/blob/master/tools/README.md) · [Rust analyzer](https://github.com/oracle/opengrok/blob/master/opengrok-indexer/src/main/java/org/opengrok/indexer/analysis/rust/RustAnalyzer.java)

Search indexed documents and cross-reference symbols, then inspect source, annotations or history. The Rust implementation uses a tokenizer and Ctags language definition. Name collisions remain possible. Reindex and publish the configuration before assuming the web application reflects the new tree. The README calls for a clean index on minor version changes and a full reindex plus configuration work on major changes.

- **All tools listed in the tools README:** `opengrok`, `opengrok-config-merge`, `opengrok-deploy`, `opengrok-groups`, `opengrok-indexer`, `opengrok-java`, `opengrok-mirror`, `opengrok-projadm`, `opengrok-reindex-project`, `opengrok-sync`. Wrapper `opengrok-indexer -a JAR --` passes indexer arguments such as `-c CTAGS -s SRC -d DATA -H -P -S -G -U WEBAPP -R READ_CONFIG -W WRITE_CONFIG`. Deployment, authentication and individual admin subcommands omitted.
- **[UI query help](https://github.com/oracle/opengrok/blob/master/opengrok-web/src/main/webapp/help.jsp):** `full:`, `defs:`, `refs:`, `path:`, `hist:`, `type:`. Example `refs:sprintf path:usr/src/cmd/cmd-inet/usr.sbin`. Combine phrases, parentheses, `AND`/`&&`, `OR`/`||`, `NOT`/`!`, `+`, `-`, `/regex/`, `?`, `*`, fuzzy or proximity `~`, ranges `[]` or `{}`, boost `^`, backslash escapes.
- **[REST v1 search controller](https://github.com/oracle/opengrok/blob/master/opengrok-web/src/main/java/org/opengrok/web/api/v1/controller/SearchController.java)** and [parameter literals](https://github.com/oracle/opengrok/blob/master/opengrok-indexer/src/main/java/org/opengrok/indexer/web/QueryParameters.java): `GET` relative route `search`, parameters `full`, `def`, `symbol`, `path`, `hist`, `type`, `projects`, `maxresults`, `start`, `sort`, `maxhitsperfile`. Returns grouped hits with counts and window. `def` and `symbol` differ from the UI's plural fields. Check access and paging at the deployment.

### 14. Zoekt — fast text candidates across revisions

[Maintained fork README](https://github.com/sourcegraph/zoekt/blob/main/README.md) · [query guide](https://github.com/sourcegraph/zoekt/blob/main/doc/query_syntax.md) · [search flags](https://github.com/sourcegraph/zoekt/blob/main/cmd/zoekt/main.go) · [Git flags](https://github.com/sourcegraph/zoekt/blob/main/cmd/zoekt-git-index/main.go)

Trigram postings connect text to files, branches and repositories. [Ctags definitions](https://github.com/sourcegraph/zoekt/blob/main/doc/ctags.md) improve ranking. A Rust text hit can include disabled source. Compare branch and checkout before passing a candidate to a compiler query.

- **README command set:** `zoekt-index -index DIR SRC`, `zoekt-git-index -index DIR REPO` (`-branches`, `-prefix`, `-allow_missing_branches`, `-submodules`, `-incremental`, `-delta`, `-language_map`, `-meta`, `-repo_cache`), `zoekt-local-sync` with roots or `list`, `remove` and optional `-f` for forced operations. Services `zoekt-indexserver -mirror_config FILE -data_dir DIR`, `zoekt-mirror-github`, `zoekt-webserver -index DIR -rpc`. The index server periodically fetches and reindexes. Other mirror adapters and service tuning omitted.
- **Search CLI:** `zoekt -index_dir DIR -jsonl 'sym:audit_log lang:rust'`. `-shard`, `-r` (show repository), `-l` (filenames), `-sym` (experimental), `-debug`, `-v`. **All query guide fields:** `archived:`, `case:` (`yes`, `no`, `auto`), `content:`/`c:`, `file:`/`f:`, `fork:`, `lang:`, `meta.<field>:`, `public:`, `regex:`, `repo:`/`r:`, `sym:`, `branch:`/`b:` (`HEAD` selects default), `type:`/`t:` (`filematch`, `filename`, `file`, `repo`). Whitespace means conjunction. Use lowercase `or`, unary `-`, parentheses, regex and quoted terms.
- **[JSON HTTP](https://github.com/sourcegraph/zoekt/blob/main/doc/json-api.md)** `POST /api/search` or `/api/list` with `Q`, optional `RepoIDs` and `Opts` such as `NumContextLines`, `EstimateDocCount`, `UseBM25Scoring`. **[gRPC](https://github.com/sourcegraph/zoekt/blob/main/grpc/protos/zoekt/webserver/v1/webserver.proto)** `Search`, `StreamSearch`, `List`. A matching filename or estimated count is only a lead.

## Call paths and visual review

### 15. Go callgraph and digraph — choose the algorithm before traversing

[callgraph v0.54.0 help and implementation](https://github.com/golang/tools/blob/v0.54.0/cmd/callgraph/main.go) · [digraph commands](https://github.com/golang/tools/blob/v0.54.0/cmd/digraph/doc.go) · [implementation](https://github.com/golang/tools/blob/v0.54.0/cmd/digraph/digraph.go)

`callgraph` recomputes an SSA function graph for Go package inputs. An edge has caller, callee and call-site information. **CLI** `callgraph [flags] package...` has no subcommands. `-algo=static` misses dynamic targets, `cha` uses class hierarchy analysis, default `rta` uses rapid type analysis rooted at main or test, `vta` uses variable type analysis. `-test`, `-tags`, `-cpuprofile`, `-memprofile`, `-help`. `-format` accepts `digraph`, `graphviz`, empty output or a Go template using `Caller`, `Callee`, `Filename`, `Offset`, `Line`, `Column`, `Dynamic`, `Description` and `posn`.

**All `digraph` commands** on unlabelled stdin edges: `nodes`, `degree`, `transpose`, `preds`, `succs`, `forward`, `reverse`, `somepath`, `allpaths`, `sccs`, `scc`, `focus`, `to dot`. `allpaths` returns the edge set on such paths, not an ordered list of execution traces. The set representation collapses duplicate endpoint pairs. Keep the template output to recover sites.

### 16. Go Guru — help text can outlive its analysis

[Deprecated package v0.1.1-deprecated](https://pkg.go.dev/golang.org/x/tools/cmd/guru@v0.1.1-deprecated) · [help](https://github.com/golang/tools/blob/cmd/guru/v0.1.1-deprecated/cmd/guru/main.go) · [mode switch](https://github.com/golang/tools/blob/cmd/guru/v0.1.1-deprecated/cmd/guru/guru.go)

**CLI** `guru [flags] MODE FILE:#BYTE` or `FILE:#START,#END`. The dispatcher routes `definition`, `describe`, `freevars`, `implements`, `referrers`, `what`. `help`/`-help` prints usage. **Rejected by this version:** `callees`, `callers`, `callstack`, `peers` despite help, also `pointsto`, `whicherrs`. Do not use that help as evidence for a working caller query.

`-json` selects structured output instead of `pos: text`. `-modified` reads an archive of unsaved buffers from stdin for a fresh query. Other parsed switches are `-tags`, `-scope`, `-reflect`, `-ptalog`, `-cpuprofile`. Parsing a points-to option cannot restore removed modes. Useful precedent: make the selected byte range and overlay explicit when resolving an implementation.

### 17. cargo-callgraph — a historical Rust compiler fork

[README and retrospective](https://github.com/robinmoussu/cargo-callgraph/blob/master/README.md) · [toolchain file](https://github.com/robinmoussu/cargo-callgraph/blob/master/rust-toolchain)

The unfinished prototype extracts static function dependencies through forked rustdoc machinery and writes `target/doc/dependencies.dot`. **README invocation modes**: `cargo run -- test/test1/src/main.rs` from its source tree, or `env RUSTDOC=../../target/debug/cargo-callgraph cargo doc` from its example project. Render with `dot -Txlib target/doc/dependencies.dot` or `dot -Tpng target/doc/dependencies.dot > graph.png`. No `cargo callgraph` subcommand inferred. Regenerate the hardcoded output per run.

The file pins `nightly-2021-02-16`, while the README has an earlier sample. The author calls out indirect calls through pointers and `&dyn Trait`, compiler maintenance and unreadable whole-project renderings around 500 lines. Treat this as design history. A bounded local caller list is more practical for an agent.

### 18. Sourcetrail — filter a trail and inspect its source

[Archived README](https://github.com/CoatiSoftware/Sourcetrail/blob/master/README.md) · [2021.4.19 manual](https://github.com/CoatiSoftware/Sourcetrail/blob/2021.4.19/DOCUMENTATION.md#custom-trail) · [index options](https://github.com/CoatiSoftware/Sourcetrail/blob/2021.4.19/src/lib/utility/commandline/commands/CommandlineCommandIndex.cpp) · [config options](https://github.com/CoatiSoftware/Sourcetrail/blob/2021.4.19/src/lib/utility/commandline/commands/CommandlineCommandConfig.cpp)

Offline index of named symbols with call, inheritance, include and membership edges. C, C++, Java and Python listed. Custom indexer support is not evidence of bundled Rust support. Original maintainers archived it in 2021.

- **CLI** `sourcetrail index PROJECT.srctrlprj` (`--project-file`, `--incomplete`, `--full`, `--shallow` where supported), `sourcetrail config --show`. Config options `--indexer-threads`, `--use-processes`, `--logging-enabled`, `--verbose-indexer-logging-enabled`, `--jvm-path`, `--maven-path`, `--jre-system-library-paths`, `--global-header-search-paths`, `--global-framework-search-paths`.
- **UI** Search Field → active symbol → Custom Trail Dialog → **To Target Symbol**, **All Referenced** or **All Referencing**. Set Maximum Depth, Layout Direction, Node Filters and Edge Filters, then Search. A node activates it, an edge opens the source location in Code View. Updated files refresh includes dependents. Incomplete & updated also retries errors. All files discards the previous index. A depth cap or interrupted index can hide paths.

### 19. SciTools Understand — commercial project database with public APIs

[Vendor and trial](https://scitools.com/) · [und catalog](https://docs.scitools.com/und/index.html) · [graph catalog by language](https://docs.scitools.com/graphs/index.html) · [Calls](https://docs.scitools.com/graphs/Calls.html) · [Data Flow In](https://docs.scitools.com/graphs/Data_Flow_In.html)

Public documentation for a licensed product. The vendor identifies Rust support as new in Understand 8.0. No installation or trial used. Entities are connected by typed references with source locations. Calls can include possible dynamic targets. Data Flow In starts at an object, finds functions that modify it, then follows objects those functions use. The illustrated examples are not Rust precision tests.

- **All top-level `und` catalog names:** `add`, `ai`, `analyze`, `annotate`, `arch`, `codecheck`, `create`, `export`, `import`, `license`, `list`, `metrics`, `process`, `projectinfo`, `purge`, `remove`, `report`, `settings`, `uperl`, `version`. `und help COMMAND` for details. Settings, licensing, reports and plugin internals omitted.
- [Create](https://docs.scitools.com/und/create.html) `und create -db demo.und` with optional `-gitcommit`, `-gitrepo`, `-refdb`, `-local`, `-languages`. Still [add files](https://docs.scitools.com/und/add.html) via `und add src demo.und`. [Analyze](https://docs.scitools.com/und/analyze.html) `und -db demo.und analyze -changed` versus default `-all` or `-files`. Output switches `-errors`, `-warnings`, `-accuracy`, `-progress`, `-sarif FILE`. [List](https://docs.scitools.com/und/list.html) `files`, `arches`, `roots`, `baselines`, `settings`. [Export](https://docs.scitools.com/und/export.html) example `und export -dependencies file csv output.csv demo.und`. [AI](https://docs.scitools.com/und/ai.html) `-searchindex` and `-overviews` use separate derived data, with `-changed` or `-all`.
- **UI** right-click → **Graphical Views**. Entries explicitly naming Rust in the catalog: **Butterfly**, **Called By**, **Calls**, **Calls & Called By**, **Data Flow In**, **Data Flow Out**, **Data Flow Out & Data Flow In**, **Imported By**, **Imports**, **Imports & Imported By**, **Object References**, **Required By**, **Requires**, **Requires & Required By**. Generic “Any” views and unrelated languages omitted.
- **Python graph subset:** `understand.open` → [Db](https://docs.scitools.com/python/api/understand.Db.html) `lookup`, `lookup_uniquename`, `ents`, `ent_from_id`, `files`, `draw`, `close`. [Ent](https://docs.scitools.com/python/api/understand.Ent.html) `ref`, `refs`, `filerefs`, `ents`, `depends`, `dependsby`, `parent`, `control_flow_graph`, `draw`, `parsetime`, `uniquename`. [Ref](https://docs.scitools.com/python/api/understand.Ref.html) `ent`, `scope`, `file`, `line`, `column`, `kind`, `kindname`, `isforward`, `macroexpansion`. Preserve sites rather than just unique endpoints when reviewing multiple assignments.

## MCP consumers

### 20. Crux — reveal narrow tools only when needed

[v0.12.0 README and tool tables](https://github.com/pedr0v/crux/blob/v0.12.0/README.md)

Merged `.scip-nav/index.scip` backs compact text answers, including Rust via `rust-analyzer scip`. The MCP read path can report missing or stale data. Refresh separately. An unreferenced export inside this corpus could have external users.

- **README CLI names:** `crux` with `--profile slim` or `full`, `capabilities`, `census --repo DIR --format json`, `prepare --repo DIR --output FILE --format json`, `check --index FILE` or `check DIR`, `architecture DIR`, `setup codex`, `setup claude`, `unsetup codex`, `unsetup claude`, `self-update --check`. `--project` scopes a setup note. The architecture CLI may prepare a missing index. No package-graph analysis here.
- **MCP, slim:** `scip_index`, `scip_architecture`, `scip_find`, `scip_map`, `scip_outline`, `scip_expand`. Full or expanded adds `scip_search`, `scip_def`, `scip_refs`, `scip_callers`, `scip_dead`. `scip_map` accepts up to eight names, defaults to 20 references and 20 callers per symbol and reports remaining results with an offset. `ref_limit` tops out at 200. Summaries are withheld for truncated sections. This makes a partial answer visible even in compact text.

### 21. Jarvis — per-tool capability failures

[Public distribution v0.11.1](https://github.com/jarvis-intelligence/jarvis-index/blob/v0.11.1/README.md) · [MCP roster](https://github.com/jarvis-intelligence/jarvis-index/blob/v0.11.1/plugin/skills/jarvis-use/references/tool-roster.md) · [architecture note](https://github.com/jarvis-intelligence/jarvis-index/blob/v0.11.1/docs/system-architecture.md)

The development repo is private. The linked release describes public distribution and plugins, with the CLI independently versioned. Its language table lists TypeScript/JavaScript, Python, Swift and Java/Kotlin, not Rust. It selects one plurality language per repository and marks some Android/Gradle projects search-only. **Documented CLI subset** `jarvis --version`, `jarvis index PATH` (`--scheme` for multiple Xcode schemes), `jarvis status SLUG`, `jarvis reindex SLUG --scip`, stdio `jarvis-server`. Public documents do not establish a complete private binary command list.

**MCP, all ten roster names:**

- `documentSymbols`, `goToDefinition` can return Tree-sitter syntax when SCIP is insufficient. Ambiguity returns candidates. `findReferences` includes definition sites. `callHierarchy` returns one level of incoming and outgoing calls. `typeHierarchy` returns super/subtypes. These last three require appropriate SCIP coverage. Missing data yields `requiredCapability`, `reason` and `recovery`. These are product-level interpretations of its index.
- `indexRepo` starts work asynchronously. Poll `getIndexStatus` with `repo_path` to compare against HEAD. Without it the roster says `stale` remains false without a check. Preserve the immutable `generation`, provider and coverage counts. A HEAD comparison alone cannot certify dirty buffers.
- `searchCode` uses Zoekt. `semanticSearch` is registered but unavailable in the Homebrew edition. `blastRadius` is listed for completeness only. The architecture page's nine-tool list omits `indexRepo`. The release README and detailed roster both include it.

## Three documentation walkthroughs

### A. Reconcile a Rust caller with a missing definition

Based on the [existing audit experiment](candidates.md#2-make-every-empty-answer-explain-itself), [analyzer CLI](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/flags.rs) and [SCIP reference](https://github.com/scip-code/scip/blob/v0.10.0/docs/CLI.md). This is a reproduction recipe, not a new run.

1. In the feature fixture, keep the existing compiler caller and its build key. For a separate analyzer run, put `{"cargo":{"features":["codec-core/audit"],"allTargets":false},"cfg":{"setTest":false}}` in `audit.json`. Use an authorized build workspace because workspace loading may run build logic.
2. Generate separate artifacts, then inspect coverage before interpreting differences:

   ```sh
   rust-analyzer scip . --output default.scip
   rust-analyzer scip . --config-path audit.json --output audit.scip
   scip lint audit.scip
   scip stats --from audit.scip
   scip print --json audit.scip
   scip snapshot --from audit.scip --to audit-sites --strict
   ```

3. Match `audit_log` by document, symbol and role. Convert zero-based ranges for the reviewer. Compare the use at line 48 and definition at line 72 with default output. The existing report observed **0 → 2 → 0** across defaults, selected feature and defaults again with its embedded analyzer. The commands above do not establish parity of every target or test setting. Read the body before asserting that an audit record exists.

### B. Turn a Go edge list into a focused question

The [callgraph help example](https://github.com/golang/tools/blob/v0.54.0/cmd/callgraph/main.go#L128-L151) pipes the tool's own graph into [digraph](https://github.com/golang/tools/blob/v0.54.0/cmd/digraph/doc.go):

```sh
callgraph -format=digraph golang.org/x/tools/cmd/callgraph |
  digraph succs golang.org/x/tools/cmd/callgraph.main
```

This asks for immediate successors of `main`. Use `forward` for transitive reachability, or `somepath` with a second node to investigate one route. Return to the producer with `-format='{{.Filename}}:{{.Line}}:{{.Column}} {{.Dynamic}} {{.Caller}} -> {{.Callee}}'` and the same package selection before citing a site. The text graph loses dispatch labels and repeated locations.

### C. Separate callers from other references in Kythe

Using [the serving CLI](https://github.com/kythe/kythe/blob/master/kythe/go/serving/tools/kythe/kythe.go) and [current xref options](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/commands_xrefs.go), start with an existing authorized table. Pick one returned ticket by corpus and language before the second command.

```sh
kythe --api "$TABLE" --json identifier --languages java EntrySet
kythe --api "$TABLE" --json xrefs --references call --callers direct --anchor_text "$TICKET"
kythe --api "$TABLE" --json xrefs --references noncall --callers none "$TICKET"
```

Compare call anchors and ordinary uses, following any continuation tokens. Definitions and declarations have their own switches. To include potential overriding methods, repeat with `--callers overrides` and label the widened set. The [call graph rules](https://kythe.io/docs/schema/callgraph.html) explain why a forward declaration can require another lookup.

## Three proposed trials for Parseltongue

These are **proposals**, not shipped fields or switches. v2.1.5 already supplies `inspect`, focused queries, row provenance, limits and read-only SQL. Keep existing callers compatible and Cargo execution explicit. Start with hand-assembled cards for [the candidate review](candidates.md#the-product-decision).

### 1. Proposed: attach a coverage receipt to each requested section

Borrow Jarvis's per-tool capability check and Crux's distinction between a complete and truncated section. On `inspect`, show the selected build, snapshot, producer, source revision, last successful verification and coverage of `defs`, `calls` and `impls` separately. An empty section should say whether identity was ambiguous, the item was inactive, the producer lacked coverage or a complete in-scope search missed. Keep `returned` and `truncated` independent. Offer one actionable follow-up without running it.

**Rust counterexample:** `codec-core/audit` enables the call, while a default-feature symbol index misses its definition. A new SCIP export can recover that name without populating implementation relationships.

An illustrative card for the mismatched providers, using the [existing fixture observations](candidates.md#2-make-every-empty-answer-explain-itself):

```text
audit_log · requested codec-core/audit
callers   rustc          1 observed: FastCodec::encode, line 48
defs      analyzer       0 under default features · selected build not checked
next      inspect the source body at line 72, then compare a feature-matched export
```

**Reject the trial if** switching default → audit → default in either indexing order leaks a use across builds, a compiler caller disappears when analyzer collection fails, or an empty relationship list becomes “no implementations”. Also break the build once, retain prior evidence under its old identity, repair and compare each scoped card with a clean rebuild. Treat an old database without a scope key as unknown.

### 2. Proposed: keep a call-site key when compressing a path

Borrow Kythe's anchor plus two typed links. Store a reversible reference from each compact edge to the build unit, body, MIR stage, block, terminator and source range. Carry the argument-to-parameter pairing when crossing a call. Return to the same caller on normal or unwind paths. Record the coordinate encoding before joining analyzer sites to compiler rows.

**Rust counterexample:** one line contains `if ok { publish(&mut a) } else { publish(&mut b) }` with a non-ASCII comment before it. Both endpoints are identical. UTF-8 bytes and UTF-16 columns differ. A caller/callee pair or line-only join can attribute the write to the wrong flag.

**Reject the trial if** expanding the summary fails to recover two distinct sites, reversing the condition does not change the selected flag for a fixed input, or a function-pointer substitution still produces an unconditional direct store. Compare exact columns, branch values and target places to MIR and a two-input host test. Keep unresolved dispatch visible.

### 3. Proposed: separate the fast lead from the evidence that closes a review

Use clangd's overlay distinction and Glean's dataset identity. A missing or stale snapshot may return a source location with its revision immediately. Only promote it after matching the build selection, source revision, toolchain and relevant inputs. Show pending and superseded work. Keep a current source lead and an older verified call visually separate.

**Rust counterexample:** an edit removes `audit_log(*guard)` while the old snapshot is readable. Before the refresh finishes, switch a feature or change a build-script input without editing the caller. The same path now names three states.

**Reject the trial if** two concurrent readers can see the old edge as current, a late producer overwrites a newer result, a source lookup starts Cargo, or a feature-only change reuses the wrong proof. Compare against clean rebuilds and measure time to first correct location separately from time to first correct compiler edge. Include the [cooldown replay](candidates.md#where-the-wait-goes).

**Reject for v2.1.6:** auto-promoting every non-definition SCIP occurrence inside a function to a compiler `CALLS` edge. `let callback = publish` takes a value without invoking it. A later indirect call may target another function. Reclassifying either from spelling would manufacture the path the reviewer is trying to verify.

## Second-pass corrections and gaps

| First impression | Primary-source correction |
|---|---|
| An LSIF-to-SCIP swap gives all analyzer evidence | [Rust emitter](https://github.com/rust-lang/rust-analyzer/blob/2026-09-07/crates/rust-analyzer/src/cli/scip.rs#L182-L228) can omit empty files and leaves occurrence diagnostics empty. Check protocol version and position units. |
| The SCIP CLI contents list is exhaustive | [Generated help](https://github.com/scip-code/scip/blob/v0.10.0/docs/CLI.md) includes `test` in the body. SQLite conversion is `expt-convert`. `print` requires a positional path. |
| Swift's README option table and cache description agree with the code | [Single-repo options](https://github.com/jarvis-intelligence/scip-swift/blob/main/Sources/scip-swift/Commands/IndexCommand.swift) add `--destination` and `--no-demangle`. The README mentions both 3 and 5 for the symbol format. [Manifest source](https://github.com/jarvis-intelligence/scip-swift/blob/main/Sources/scip-swift/Caching/IndexManifest.swift#L105) sets 5. |
| Kythe's historical examples can be copied literally | [Current registry](https://github.com/kythe/kythe/blob/master/kythe/go/services/cli/cli.go) registers `identifier`, `decor`, `xrefs`, `nodes`. The old `search`, `refs` and singular `node` examples are not current registered names. |
| Glean's `lsif-rust` URL identifies its producer | [Current Rust recipe](https://glean.software/docs/indexer/lsif-rust/) says `rust-scip`. Generic shell language coverage differs. |
| Go Guru and Jarvis overview counts are sufficient | [Guru dispatcher](https://github.com/golang/tools/blob/cmd/guru/v0.1.1-deprecated/cmd/guru/guru.go) rejects old pointer modes. [Jarvis release roster](https://github.com/jarvis-intelligence/jarvis-index/blob/v0.11.1/plugin/skills/jarvis-use/references/tool-roster.md) documents ten tools and Homebrew availability limits. |

**Unreachable and unconfirmed leads, 2026-12-25:**

- The [analyzer commit linked from candidates](https://github.com/rust-lang/rust-analyzer/blob/bf6b2099d6351c37039b01447a9bb64f9a54a586/crates/rust-analyzer/src/cli/scip.rs) returned 404 here, as did raw producer paths at that hash. Used tag `2026-09-07` and rolling sources. Identity with embedded `0.3.3146` remains unverified.
- [GNU GLOBAL manual](https://www.gnu.org/software/global/globaldoc_toc.html) was unreachable from this environment. [ra-callgraph](https://github.com/heinzelotto/ra-callgraph) and [codeflow](https://github.com/coleleavitt/codeflow) surfaced in repository search, but root `README.md` requests on `main` and `master` returned 404. No commands inferred. GitHub contents API lookups were rate-limited. Google search returned a script challenge. Discovery relied on targeted repository search and upstream links.
- `scip-dotnet` root README paths failed. Used the publisher's NuGet documentation. Swift README paths under `swiftlang` and `sourcegraph` failed, but the Jarvis architecture note led to its public `scip-swift` producer. The [SCIP roster](https://github.com/scip-code/scip/blob/main/README.md) names Scala under Java. No independent Scala recipe verified. Additional producer bindings, private deployment variants and unlisted adapters remain open.
- Guessed OpenGrok search and REST wiki pages failed. Used the shipped help and Java controller. The old Understand manual path failed, replaced by the public `und` catalog. The docs.rs stack-graphs CLI module URL failed, replaced by the repository command enums. Kythe's guessed `/docs/kythe-cli.html` and `/docs/getting-started/` failed, replaced by its [documentation index](https://kythe.io/docs/) and current dispatcher.
- No current cscope binary comparison, private implementation audit, analyzer cross-version compatibility test or dynamic-dispatch accuracy measurement was made. The proposed rejection tests still need to run.
