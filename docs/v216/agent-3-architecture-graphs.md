# Architecture, builds and dependency graphs

[v2.1.6 candidates](candidates.md) · Agent 3 · Documentation survey, **2026-12-25** · 22 entries

**Start with the unit that produced the Rust answer.** A firmware crate and its host-side code generator can both depend on the same package version. Only the generator enables `std`. A package-level “yes, `std` is enabled” can send an agent to the wrong implementation. Ask for the selected unit, the edge that brought it in and the compiler evidence for the particular call. Keep an explicit gap wherever the join fails.

The [v2.1.5 README](../../README.md#6-cli-reference) already gives agents `index`, `inspect`, `cfg`, `callers`, `callees` and read-only `sql`. The [pager](../../README.md#5-demo) has two valid `alert` answers across builds. The [limits](../../README.md#8-build-verification-and-limits) include default-only analyzer coverage and `prior-build` rows. The [build selector](candidates.md#1-carry-the-build-through-every-answer) and the experiments below are **proposed**. The immediate systems question is which check can guard a write in this particular program.

**Jump to** [operations](#operation-comparison) · [walkthroughs](#three-worked-questions) · [Rust](#rust-and-cargo) · [build systems](#build-systems) · [imports and bytecode](#imports-and-bytecode) · [architecture and hosted products](#architecture-and-hosted-products) · [proposals](#proposed-experiments-for-parseltongue) · [audit and gaps](#method-second-pass-and-gaps).

## Operation comparison

Read `A → B` below as “A depends on B” unless a row gives another relation. A traversal in reverse asks who depends on B. A rendering can reverse arrows independently. A path answers a question only within its stated universe.

| Question | Operation to start with | Evidence returned | What remains open |
|---|---|---|---|
| Who requested this feature? | `cargo tree -e features -i syn` | Package and feature chains | Effective features on each compiler invocation |
| Which dependency did that renamed crate resolve to? | `cargo metadata --format-version=1` | Local library name, package ID, kind, platform predicate | Which units used it |
| Does the build split host and target? | Cargo nightly `--unit-graph`, guppy `host_features()` | Planned units or simulated feature sets | Successful compilation and executed behavior |
| Why is this module coupled? | `crawk why`, Nx edge click, NDepend coupling matrix | References, files or members behind an aggregate | Whether the edge is an actual call |
| Could this file change affect a target? | Buck2 `owner`, Bazel `rdeps`, Pants `dependents`, Nx `affected` | Candidate owners, reverse closure or tasks | Whether a test asserts the affected result |
| Does the selected configuration keep the dependency? | Bazel or Buck2 `cquery` | Target plus configuration | Which function uses it |
| What generates this output? | Bazel `aquery` `outputs`, Buck2 `all_outputs` | Declared producing action and inputs | Whether it ran, hit cache or produced the deployed bytes |
| Which version won and why? | Gradle `dependencyInsight`, Maven `dependency:tree -Dverbose` | Selection reasons or omitted nodes | Compatibility of the replacement |
| Is a layer boundary crossed? | ArchUnit slices, ArchUnitRust, dependency-cruiser rules | Violations in a particular extraction | Missing classes, macros, ignored edges, baseline debt |
| Which call could reach the write? | Parseltongue `v2_call_edges` scoped by `build_config` | A static call site and producer | Branch feasibility, matched arguments, actual write and persistence |
| What did the design intend? | Structurizr DSL views | Authored relationships | Agreement with a build |
| Did a dependency change between revisions? | GitHub dependency review, rustograph `change-impact` | Package delta or source impact candidates | Whether the changed contract invalidates a guarantee |

## Three worked questions

These are readings of upstream examples. No surveyed product was run, installed or connected to a workspace. Commands throughout are documented forms or combinations of documented options. Example names belong to their respective projects.

### Who requested `syn/full`?

From the [Cargo Book example](https://doc.rust-lang.org/cargo/commands/cargo-tree.html#examples):

```sh
cargo tree -e features -i syn
cargo tree -e features -i syn --no-dedupe
cargo tree --format "{p} {f}"
```

1. Start at `syn v1.0.17` in the inverted output. `full` leads to `rustversion v1.0.2`. Follow its repeated branch back through `rustversion`'s default feature to `myproject`. The root selection is labeled `command-line`.
2. `quote` has two activation paths through `printing` and `proc-macro`. `(*)` means a subtree was already expanded. Expand repeats before claiming there is one requester. The format string lists enabled features but loses that explanation.
3. In a workspace, decide whether to add `--workspace` before reporting no other dependents. For host versus firmware, compare unit records next. None of these trees identifies a call to a parser.

### Does the selected target still need all three libraries?

The [Bazel ash example](https://bazel.build/query/cquery) uses a `select()` in `//tree:ash`.

```sh
bazel query "deps(//tree:ash)" --noimplicit_deps
bazel cquery "deps(//tree:ash)" --define species=excelsior --noimplicit_deps
```

The first result includes `common-ash`, `manna-ash` and `white-ash`. In the second, only `manna-ash` remains from those three. Both `americana` and `excelsior` configuration settings still appear. Each configured result carries a configuration ID. Counting every label as a linked library would be wrong even after configuration. For a generated file, the [separate action example](https://bazel.build/query/aquery) uses `bazel aquery 'outputs("foo.out", //target_b)'` to locate a producer. It answers a different question from “did the last build run that action?”

### Which consumer pulled in the older codec?

In [Gradle 9.9.4's `scm` example](https://docs.gradle.org/9.9.4/userguide/viewing_debugging_dependencies.html), JGit brings in a transitive version and the project requests another.

```sh
./gradlew -q dependencies --configuration scm
./gradlew -q dependencyInsight --dependency commons-codec --configuration scm
```

Read the first tree from consumer to dependency. Then read the second report from `commons-codec:commons-codec:1.7` back to its requesters. The project requested `1.7` directly. `1.6 -> 1.7` marks the older request from `httpclient:4.3.6`, itself required by JGit. Preserve that losing request and the selection reason when reviewing an upgrade. Repeating this with `--single-path` would give one witness and could hide the competing route.

## Rust and Cargo

### 1. Cargo — package, feature and unit graphs

Rolling [command catalog](https://doc.rust-lang.org/cargo/commands/cargo.html), [tree](https://doc.rust-lang.org/cargo/commands/cargo-tree.html), [metadata](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html), [resolver](https://doc.rust-lang.org/cargo/reference/resolver.html#feature-resolver-version-2) and [unstable unit graph](https://doc.rust-lang.org/cargo/reference/unstable.html#unit-graph). Scope: the two stable leaf commands and the unit emission option. Other Cargo verbs and general terminal/configuration options omitted.

- **CLI `cargo tree`** prints a dependency tree for the current resolution. Select `-p/--package`, `--workspace`, `--exclude` with workspace, `--target` (host by default, `all` broadens). `-e/--edges` takes `normal`, `build`, `dev` (default trio), `all`, `features`, `no-normal`, `no-build`, `no-dev`, `no-proc-macro`. `features` alone includes other kinds. Avoid mixing positive dependency kinds and their exclusions. `-i/--invert SPEC` reverses within the selected tree. `-d/--duplicates` implies inversion and looks for multiple versions. Use `--prune`, `--depth N` or `--depth workspace`, `--no-dedupe`, `--charset utf8|ascii`, `--prefix indent|depth|none`, `-f/--format` with `{p}`/`{package}`, `{l}`/`{license}`, `{r}`/`{repository}`, `{f}`/`{features}`, `{lib}`. `cargo tree -e normal,build` approximates a build. Feature unification limits exact comparisons.
- **CLI `cargo metadata --format-version=1`** emits JSON. Both commands accept `--manifest-path`, `-F/--features`, `--all-features`, `--no-default-features`, `--locked`, `--offline`, `--frozen`. Resolution can need the network or lockfile changes. `--frozen` combines offline and locked. `--filter-platform host-tuple` or a target tuple narrows `resolve` only, which otherwise spans platforms. `--no-deps` gives workspace packages and `resolve: null`.
- **JSON join:** `packages[].dependencies` declares requirements, renames, requested features and conditions. `workspace_members` and `workspace_default_members` delimit selections. Join `resolve.nodes[].id` to package IDs. Prefer `deps[].pkg` plus `name` and every `dep_kinds[]` pair of `kind` (`null` normal, `build`, `dev`) and `target` over the flat `dependencies` array. `name` can be an alias. Treat IDs as opaque. `nodes[].features` cannot encode separate feature sets for all uses of one package.
- **Nightly CLI** `cargo +nightly build --unit-graph -Z unstable-options` emits a plan without building. Also documented for `check`, `run`, `test`, `bench`, `doc` and other build commands. JSON `version`, `roots`, `units[]`, `pkg_id`, `target`, `profile`, `platform`, `mode`, `features`, `is_std` and `dependencies[].index` plus `extern_crate_name` separate invocations. Modes include `build`, `check`, `test`, `doc`, `doctest`, `run-custom-build`. Host platform can be null. Indices address **that document**. Regenerate on selection/input change. Use this unstable schema as a test oracle with a version guard, never as evidence that rustc succeeded.

### 2. cargo-depgraph — compact package diagrams

v1.6.0 [README and legend](https://github.com/jplatte/cargo-depgraph/blob/v1.6.0/README.md) and [CLI declarations](https://github.com/jplatte/cargo-depgraph/blob/v1.6.0/src/cli.rs). One CLI, `cargo depgraph --all-deps --dedup-transitive-deps | dot -Tpng > graph.png`. Each invocation uses Cargo metadata and emits DOT. Graphviz renders the image. Squares mark roots/workspace members, gray indicates target specificity, dotted and dashed edges distinguish optional and transitively optional dependencies. Colors describe kinds relative to roots.

- `--all-deps` combines `--build-deps`, `--dev-deps`, `--target-deps`. Also `--root`, `--workspace-only`, `--depth`, `--focus`, `--include`, `--exclude`, `--hide`, `--dedup-transitive-deps`. Focus retains paths to the chosen packages from workspace dependents.
- `--features`, `--all-features`, `--no-default-features`, `--filter-platform`, `--manifest-path`, `--frozen`, `--locked`, `--offline`, `-Z`, `--help`. `--hide` keeps a package's contribution to kind resolution. `--exclude` drops it. Deduplication can remove a **direct** edge with an alternate transitive route of the same kind. Use the unreduced graph to decide which manifest to edit.

### 3. guppy — query an immutable Cargo snapshot

[guppy 0.19.1](https://docs.rs/guppy/0.19.1/guppy/), [PackageGraph](https://docs.rs/guppy/0.19.1/guppy/graph/struct.PackageGraph.html), [CargoSet](https://docs.rs/guppy/0.19.1/guppy/graph/cargo/struct.CargoSet.html). Rust **API**, no CLI in scope. `CargoMetadata::parse_json` → `build_graph()` → `metadata(&package_id)` → `direct_links()` → `link.to().id()` lets an agent inspect an existing capture offline. A `FeatureGraph` node is a package and declared feature, with edges for feature dependencies.

- Selected construction and traversal: `PackageGraph::from_json`, `from_metadata`, `from_command`, `workspace`, `package_ids`, `packages`, `depends_on`, `directly_depends_on`, `cycles`, `query_workspace`, `query_workspace_paths`, `query_workspace_names`, `query_directed`, `query_forward`, `query_reverse`, `resolve_all`, `resolve_none`, `resolve_ids`, `resolve_workspace`, `resolve_workspace_paths`, `resolve_workspace_names`, `resolve_package_name`, `feature_graph`. Results use `PackageSet` or the analogous `FeatureQuery` and `FeatureSet`.
- `FeatureSet::into_cargo_set` simulates selection. Compare `host_features`, `target_features`, `host_direct_deps`, `target_direct_deps`, `proc_macro_links`, `build_dep_links`, `host_links`, `target_links`. Recreate the immutable graph when metadata changes. Simulation is limited by input resolution and options. Iterator, summary, property-test and platform helper APIs omitted.

### 4. cargo-modules — inside one Rust crate

[v0.28.0 README with command help](https://github.com/regexident/cargo-modules/blob/v0.28.0/README.md). All documented `cargo modules` subcommands: `structure`, `dependencies`, `orphans`, `help`. Reanalyze the selected crate to update the view.

- Shared analysis flags: `--lib`, `--bin`, `-p/--package`, `--manifest-path`, `--target`, `--features`, `--all-features`, `--no-default-features`, `--cfg-test`, `--verbose`, `-h/--help`. `structure` prints a visibility-aware item tree. `dependencies` emits DOT for items, structural links and uses. Both support `--focus-on`, `--max-depth`, `--no-fns`, `--no-traits`, `--no-types`.
- `structure` adds `--sort-by` (name, visibility, kind), `--sort-reversed`. `dependencies` adds `--no-externs`, `--no-modules`, `--no-sysroot`, `--no-uses`, `--layout`, `--acyclic`. `cargo modules dependencies --lib --acyclic` errors on cycles. `orphans --deny` makes unlinked source files a failure. Distinguish a file outside the module tree from a linked module that nobody imports. A use edge alone gives no call site.

### 5. crawk — ask why two modules are connected

v0.7.1 [README](https://github.com/BartoszCiesla/crawk/blob/v0.7.1/README.md), [dependency model](https://github.com/BartoszCiesla/crawk/blob/v0.7.1/docs/dependency-model.md), [parser](https://github.com/BartoszCiesla/crawk/blob/v0.7.1/src/cli/mod.rs). Syntactic pass per crate. `list -T` exposes targets, but this tag merges identically named library and binary modules. The [rolling model](https://github.com/BartoszCiesla/crawk/blob/master/docs/dependency-model.md) separates them. References include imports, annotations and qualified paths. Workspace siblings are external. Most `cfg` branches coexist, test-module filtering does not remove every individually gated item, and macros are not expanded.

- **CLI** `crawk` accepts `-p/--path`, `-v/--verbose`, `-l/--log-file`, `-h/--help`. Five commands share `-t/--include-tests`, `-f/--format`. `list [MODULE]` adds `--depth`, `--filter`, `--source`, `--visibility`, `--targets` and plain/table output. `use MODULE` adds `--recursive`, `--expand`, `--depth`, `-G/--resolve-globs`. `why SOURCE TARGET` adds `--recursive`. Both show plain/grouped results.
- `deps` adds `--depth`, `--cycles [detect|highlight]`, `--show-apis`, `--orphans`, `--path SOURCE TARGET`, plain/grouped/DOT output. `--depth` collapses module paths. `crawk deps --path parser visitor` returns **all shortest** routes. No route can still exit zero. Rerun `crawk why analyzer reference` on adjacent modules for references. `--path` conflicts with `--show-apis`, cycles and orphans. Highlighting needs DOT.
- `check` adds `--init`, `-c/--config`, `--show-apis`, plain output. Tests layer and banned-edge rules over that same graph. Exit `0` clean, `1` violations, `2` error. An entry module can be an orphan and still be essential.

### 6. ArchUnitRust — a renderer-independent receipt

[archunit 0.0.9](https://docs.rs/archunit/0.0.9/archunit/), [ProjectGraphBuilder](https://docs.rs/archunit/0.0.9/archunit/struct.ProjectGraphBuilder.html), [README](https://github.com/LukasNiessen/ArchUnitRust). Rust **API**, distinct from Java ArchUnit. Scope is the graph builder, excluding metric, rule and test macro catalogs. Source files are nodes. Imports and references aggregate to file edges carrying sets of import kinds. All `cfg` branches combine. Parse failures skip files with diagnostics. Macro expansions and generated code are gaps.

- `project_graph()` or `dependency_graph()`, also `project_graph_in(path)` or `dependency_graph_in(path)`. `include_external_dependencies`, `include_self_dependencies`, undirected `focus_on`, outgoing `reachable_from`, incoming `dependents_of`. Multiple selectors form a **union**, then an induced subgraph. `collapse_to_folder_depth`, `collapse_by_pattern`, `collapse_by_pattern_with_replacement`, `titled`, `with_check_options`, `snapshot`, `summary`. For same-process edits use `CheckOptions::new().with_clear_cache(true)`.
- Example: `project_graph().focus_on("src/**", 1).collapse_to_folder_depth(2).snapshot()`. Compare `raw_edge_count` before collapse with `edge_count` after. `render` and `export` have `to_` and `export_as_` forms with suffixes `dot`, `mermaid`, `d2`, `csv`, `json`, `html`. Reuse one snapshot for display and machine review. A collapsed count cannot identify which written reference to change.

### 7. rustograph — compare Rust evidence levels and transport limits

[v0.7.0 README, usage and graph model](https://github.com/ictechgy/rustograph/blob/v0.7.0/README.md#usage) · [MCP contract](https://github.com/ictechgy/rustograph/blob/v0.7.0/README.md#mcp-server). Commands from the tagged README. Flags cover navigation, analysis and interchange, excluding detailed bridge schemas and Git trust settings.

- **CLI `rustograph`**: `help`, `graph --level crate|module|type|symbol`, `cycles --level ... --exclude-nested-modules`, `dead --root ID --retain-external-trait-impls --explain ID`, `rules` with `--config`, `--write-baseline`, `--baseline`, `--format sarif`, `deps` for unused dependencies and duplicate versions. `--strict` makes findings fail for cycles, rules and deps. `graph --out FILE` saves JSON, `--format mermaid` renders. Graph readers accept `--dir` or `--graph` and scope options `--deps`, `--tests`, `--retain-public`, `--semantic`, `--no-cache`, `--focus`, `--target`, `--exclude-tests`.
- `search TEXT`, `query ID`, `impact ID` (reverse), `paths FROM TO` with `--max` and `--budget`, `change-impact --base REF` with `--head REF` or `--working-tree`. `rustograph impact mycrate::Type --depth 3` returns candidates. Ordinary query/impact depth zero lifts depth but keeps the result cap. `schema` emits persistence facts. `routes --role server|client` supports route facts, with `--wrappers` for clients. `reach` and `impact --format language-traversal` support roots via `--roots-from`, `--max-depth`, `--max-reached`, `--revision`, `--generated-at`.
- **MCP** `rustograph mcp` over stdio: `rustograph_summary`, `rustograph_query`, `rustograph_impact`, `rustograph_paths`, `rustograph_search`, `rustograph_cycles`, `rustograph_dead`, `rustograph_rules`, `rustograph_deps`. Startup snapshot except `rustograph_deps`, which harvests the workspace on first request and checks identity for loaded snapshots. Search before retrying a partial ID. Limits include `max` 10,000 generally, paths 1,024 and path `budget` 1,000,000.
- `contains` is ownership, excluded from cycles and rules. Preserve `depends`, `uses`, `references`, `implements`, `signature` and `call` separately. Unknown receivers can fan out to tentative calls. Self-recursion is omitted from symbol cycles. Harvesting can run `cargo metadata`. Even with `--graph`, `--target` invokes the toolchain. Optional semantic analysis runs workspace build scripts and procedural macros. Do not silently enable it on untrusted code.

### 8. RustViz — ownership timelines as a boundary case

v2.1.1 [README](https://github.com/rustviz/rustviz/blob/v2.1.1/README.md) and [CLI enum](https://github.com/rustviz/rustviz/blob/v2.1.1/rustviz-cli/src/lib.rs). A timeline of values, moves and loans beside code, outside the package graph. Regenerated for a single compiling Rust file. Useful for explaining one ownership transition. Raw pointers, async, user-defined macros and operations inside closures limit coverage.

**CLI** `rustviz svg foo.rs` writes code and timeline panels (`-o/--output DIR`), `rustviz html foo.rs` embeds both (`-o/--output FILE`, `--title`). `init` bootstraps the nightly/plugin with `--plugin-git`, `--plugin-rev`, `--skip-toolchain`, `--skip-plugin`, `--dry-run`. **API** `rustviz_lib::Rustviz::new`, `code_panel_string()`, `timeline_panel_string()`. Also playground and mdBook integrations. Setup scripts and server deployment options omitted. A visualized move cannot establish that a later retry read the intended field.

## Build systems

### 9. Bazel — four different universes

Rolling HEAD [catalog](https://bazel.build/reference/command-line-reference), [query](https://bazel.build/query/language), [cquery](https://bazel.build/query/cquery), [aquery](https://bazel.build/query/aquery), [mod](https://bazel.build/external/mod-command). [rules_rust](https://github.com/bazelbuild/rules_rust/blob/main/README.md) provides Rust build rules. Scope: these four commands, their documented operators and principal graph controls. Excludes build/startup flags, experimental toggles, most serialization switches and custom Starlark extensions.

**`bazel query`** uses the post-loading target graph. Targets, rules and files are related by build prerequisites, including possible `select()` alternatives. `bazel query 'somepath(foo/..., //bar/baz:all)'` gives an arbitrary witness. `allpaths` gives the graph of nodes on paths, which can be much smaller than listing each path.

- **Language:** target patterns, grouping, `let name = expr in expr`, `$name`, `set(...)`, `union`/`+`, `intersect`/`^`, `except`/`-`. `deps(S[, depth])`, `rdeps(universe, S[, depth])`, `same_pkg_direct_rdeps`, `siblings`, `some`, `somepath`, `allpaths`, `kind`, `filter`, `attr`, `visible`, `labels`, `tests`, `executables`, `buildfiles`, `loadfiles`. Sky Query adds `allrdeps` and `rbuildfiles`. Use `--order_output=no` with `--universe_scope` or `--infer_universe_scope`. Inferring a universe from the leaf alone can discard its users. Sky Query forbids graph and rank formats.
- **CLI:** `--query_file`, `--output_file`, `--order_output`, `--implicit_deps`, `--tool_deps`, `--nodep_deps`, `--strict_test_suite`, `--consistent_labels`, `--relative_locations`, `--max_query_expression_depth`, `--graph:factored`, `--graph:node_limit`, `--graph:conditional_edges_limit`, `--xml:line_numbers`, `--xml:default_values`, `--proto:output_rule_attrs`. `--output` values in the language reference: `build`, `label`, `label_kind`, `location`, `package`, `graph` (DOT), `minrank`, `maxrank`, `xml`, `proto`, `streamed_proto`, `textproto`, `streamed_jsonproto`. Record exclusions such as `--notool_deps` in a witness.

**`bazel cquery`** analyzes configured targets for current options. A label can occur under several configurations. The guide excludes `allrdeps`, `buildfiles`, `loadfiles`, `rbuildfiles`, `siblings`, `tests`, `visible` and adds `config(expr, word)` for a configuration hash or `null`. Use `bazel config` or prior output to find IDs. `bazel cquery "config(//bar, 3732cc8)" --universe_scope=//foo` is the guide's example. A previous hash need not exist in a new universe.

- `--universe_scope`, `--implicit_deps`, `--tool_deps`, `--include_aspects`, `--show_config_fragments`, `--proto:include_configurations`, `--transitions=lite|full|none`. Catalog outputs `label`, `label_kind`, `textproto`, `transitions` (requires lite/full), `proto`, `streamed_proto`, `jsonproto`. The guide also documents `graph`, `files` with `--output_groups`, and `starlark` with `--starlark:expr` or `--starlark:file`. Output API: `format(target)`, `build_options(target)`, `providers(target)`.

**`bazel aquery`** relates configured actions and artifacts through input/output consumption. Action-specific regex filters `inputs`, `outputs`, `mnemonic` may wrap target expressions and each other. `deps(inputs(...))` is invalid. `bazel aquery 'inputs(".*cpp", deps(//src/target_a))'` finds actions consuming matching inputs.

- `--include_commandline`, `--include_artifacts`, `--include_aspects`, `--include_param_files`, `--include_file_write_contents`, `--include_pruned_inputs`, `--prune_unused_actions`. Guard command lines and file contents as sensitive. `--output` includes `text`, `proto`, `jsonproto`, `textproto`. The guide also lists `summary`, `commands`, the catalog `streamed_proto`. `--skyframe_state` reads existing server action state without reanalysis, across targets. No target literal allowed there, only `proto` or `textproto` per guide.

**`bazel mod`** queries **external module resolution**. `graph`, `deps`, `path`, `all_paths`, `explain`, `show_repo`, `show_extension`, `show_toolchains`, `show_execution_platforms`, `tidy` (modifies files). Example `bazel mod graph --include_unused --verbose` shows losing versions and reasons. Graph controls: `--from`, `--depth`, `--cycles`, `--include_builtin`, `--include_unused`, `--verbose`, `--extension_info hidden|usages|repos|all`, `--extension_filter`, `--charset`, `--output text|json|graph`. Inspection controls include `--base_module`, `--all_repos`, `--all_visible_repos`, `--extension_usages`, `--toolchain_type`. `all_paths` simplifies shared suffixes, showing only the first shortest route through a given direct dependent. Keep this caveat with the result.

### 10. Buck2 — tell a skipped node from a missing dependency

Rolling [command index](https://buck2.build/docs/users/commands/) and [Rust library rule](https://buck2.build/docs/prelude/rules/rust/rust_library/). Links pair CLI and expression reference. Scope: query family and previous-build explanation, omitting common/profiling flags, BXL and `audit`.

- [`buck2 uquery`](https://buck2.build/docs/users/commands/uquery/) · [operators](https://buck2.build/docs/users/query/uquery/). Targets as written, all `select()` branches. `buck2 uquery 'owner("//buck2/app/buck2/src/lib.rs")'` finds owners. `--allow-partial-graph` skips broken nodes and edges in open-ended portions, explicit literals still must resolve.
- [`buck2 cquery`](https://buck2.build/docs/users/commands/cquery/) · [operators](https://buck2.build/docs/users/query/cquery/). Resolved platform and transition per target. `-u/--target-universe`, `--show-providers`, `--target-platforms`, `-m/--modifier`. `buck2 cquery "deps('//foo:bar', 1, toolchain_deps())"` isolates toolchain needs.
- [`buck2 aquery`](https://buck2.build/docs/users/commands/aquery/) · [operators](https://buck2.build/docs/users/query/aquery/). Experimental declared action → producer of consumed output. `--target-platforms`, `-m/--modifier`. `all_actions` returns declared actions, `all_outputs` actions for `DefaultInfo` outputs. [`buck2 explain`](https://buck2.build/docs/users/commands/explain/) instead maps **last build** actions to targets in a browser. `-o/--output`, `--stack`, deprecated `--upload`. The page says upload to Manifold is automatic. Do not assume local-only behavior.
- **Operator inventory:** `deps`, `rdeps`, `somepath` (shortest), `allpaths`, `kind`, `filter`, `attrfilter`, `attrregexfilter`, `nattrfilter`, `union`/`+`, `intersect`/`^`, `except`/`-`. Traversal filters `first_order_deps`, `target_deps`, `configuration_deps`, `exec_deps`, `toolchain_deps`. Target environments additionally list `owner`, `inputs`, `buildfile`, `allbuildfiles`, `rbuildfiles`, `targets_in_buildfile`, `testsof`. Those seven are unavailable in action queries. `labels` is listed as unimplemented. `buck2 uquery "testsof(deps(//buck2/app/buck2:buck2))"` identifies associated tests, with no assertion guarantee.
- **Shared CLI:** `buck2 docs uquery`, `buck2 docs cquery`, `buck2 docs aquery` describe expressions. Query arguments support `%s`, `%Ss`. `-A/--output-all-attributes`, `-B/--output-basic-attributes`, `-a/--output-attribute` (plural deprecated), `--json`, `--dot`, `--dot-compact`, `--output-format dot|dot_compact|json|starlark|html`. Requery after configuration or build-file edits. Persist the universe and partial status with exports.

### 11. Pants — select by address and export adjacency

Pants 2.33 [introspection](https://www.pantsbuild.org/2.33/docs/using-pants/project-introspection), [goals](https://www.pantsbuild.org/2.33/reference/goals), [dependencies](https://www.pantsbuild.org/2.33/reference/goals/dependencies), [dependents](https://www.pantsbuild.org/2.33/reference/goals/dependents), [paths](https://www.pantsbuild.org/2.33/reference/goals/paths). Introspection guide scope, excluding other backend goals and global options. Each query reflects selected file/target addresses in the project's target graph. JSON exports are snapshots.

- **CLI `pants`** `list ::` enumerates targets, `--filter-target-type=python_test` narrows selection. `dependencies` and `dependents` are direct by default. `--transitive` expands, `--closed` includes the inputs. `--format=text|json`, `--output-file`, `--sep`. `pants dependents --transitive --format=json src::` emits reverse closure per address. Omit `--transitive` to reconstruct immediate adjacency.
- `pants paths --from=helloworld/main.py --to=helloworld/translator/translator.py` lists paths between addresses with optional output file. `filedeps --absolute --transitive` expands to files including BUILD inputs. `peek --exclude-defaults` returns JSON with attributes, sources and fingerprints. `count-loc` measures size. A file can represent multiple target contexts. Take addresses from the report before proposing checks. Native Rust analysis unconfirmed here.

### 12. Nx — project edges, task prerequisites and agent tools

Rolling [graph UI](https://nx.dev/docs/features/explore-graph), [CLI catalog](https://nx.dev/docs/reference/nx-commands), [MCP catalog](https://nx.dev/docs/reference/nx-mcp). Scope: graph, show, task graph switches and the MCP tool list. Excludes generator, migration, execution and cloud administration options. Nx derives project edges from code, installed dependencies, TypeScript configuration and plugins, caches the graph and reanalyzes changed files. A task edge means its prerequisite must succeed. Plugin coverage matters.

- **CLI** `nx graph --focus=todos-feature-main`. `--exclude`, `--groupByFolder`, `--affected`, `--base`, `--head`, `--files`, `--stdin`, `--uncommitted`, `--untracked`, `--view projects|tasks`, `--targets`, `--watch`, `--open`, `--host`, `--port`, `--print` (JSON), `--file=output.json` or `--file=output.html`. `nx show projects` accepts `--projects`, `--with-target`, `--affected`, `--type`, `--exclude`. `nx show project NAME` with `--json` or `--web`. `nx show target`, `nx show target inputs`, `nx show target outputs`, with `--check PATH` for inputs/outputs.
- `nx run`, `nx run-many`, `nx affected` support `--graph`, `--graph=output.json`, `--graph=stdout`. Example `nx affected -t=build --graph`. **UI:** search, hide/show, focus by proximity, group and expand folders, choose Start and End in project tooltips, click a dependency for contributing files, save PNG. Click task nodes for executor and hash inputs. These files are useful witnesses for a proposed Rust check.
- **MCP** `npx nx mcp --no-minimal` for Nx ≥21.4, `npx nx-mcp@latest` launcher for older versions. `--transport stdio|sse|http`, `--port`, `--tools`, `--minimal`, `--no-minimal`, `--disableTelemetry`, `--debugLogs`, `--help`. Default minimal mode hides `nx_workspace`, `nx_workspace_path`, `nx_project_details`, `nx_available_plugins`, `nx_generators`, `nx_generator_schema`. Without a workspace path the guide lists only `nx_docs` and `nx_available_plugins` as possible tools. `nx_visualize_graph`, `nx_current_running_tasks_details`, `nx_current_running_task_output` require Nx Console with the workspace open in VS Code or Cursor at startup. `ci_information`, `ci_task_output`, `update_self_healing_fix` require Nx Cloud connection. The last records an apply/reject decision, not a read-only lookup. CI pipeline resources are separate from tools. No Rust plugin assumed.

### 13. Gradle — retain reasons alongside selected versions

[Gradle 9.9.4 dependency reports](https://docs.gradle.org/9.9.4/userguide/viewing_debugging_dependencies.html). All report tasks named here, excluding the rest of the build CLI. **Tasks** under `./gradlew`: `dependencies`, project-qualified `:app:dependencies`, `buildEnvironment` for buildscript classpath, `resolvableConfigurations`, `dependencyInsight`. Query the resolution for the relevant configuration after changing build files. The report represents that configuration, so a test classpath can disagree with production.

`./gradlew -q dependencies --configuration testRuntimeClasspath` prints selected component versions and transitive requests. `(*)` repeats a subtree, `(c)` marks a constraint, `(n)` an unresolved item. `dependencyInsight --dependency NAME --configuration NAME` adds inverted paths and reasons. `--single-path` samples, `--all-variants` broadens variant reporting. `--scan` gives a web report, outside this local survey's execution boundary. Keep unresolved nodes visible when comparing results.

### 14. Maven Dependency Plugin — retain omitted nodes

[3.11.0 goal index](https://maven.apache.org/plugins/maven-dependency-plugin/plugin-info.html), [tree](https://maven.apache.org/plugins/maven-dependency-plugin/tree-mojo.html), [filters](https://maven.apache.org/plugins/maven-dependency-plugin/examples/filtering-the-dependency-tree.html), [render-dependencies](https://maven.apache.org/plugins/maven-dependency-plugin/render-dependencies-mojo.html). Re-resolve the current Maven project for each report. Edges are artifact requirements. An omitted node may still explain a version choice.

- **Goals under `mvn dependency:`** `tree`, `render-dependencies`, `collect`, `display-ancestors`, `list`, `list-classes`, `list-repositories`, `build-classpath`, `analyze`, `analyze-dep-mgt`, `analyze-duplicate`, `analyze-exclusions`, `analyze-only`, `analyze-report`, `resolve`, `resolve-plugins`, `resolve-sources`, `sources` (deprecated), `add`, `remove`, `copy`, `copy-dependencies`, `get`, `go-offline`, `properties`, `purge-local-repository`, `unpack`, `unpack-dependencies`, `help`. Non-tree goal parameters omitted. `render-dependencies` uses a Velocity template.
- **Tree properties** via `-D`: `includes`, `excludes`, `scope`, `verbose` (include omitted nodes), `outputType` (`text`, `dot`, `graphml`, `tgf`, `json`), `outputFile`, `appendOutput`, `outputEncoding`, `tokens`, `skip`. `mvn dependency:tree -Dexcludes=org.codehaus.plexus` filters the serialized result. Patterns match `[groupId]:[artifactId]:[type]:[version]`. Keep an unfiltered report before concluding a dependency disappeared.

## Imports and bytecode

### 15. dependency-cruiser — focus the view or constrain extraction

v18.9.1 [README](https://github.com/sverweij/dependency-cruiser/blob/v18.9.1/README.md), [CLI reference](https://github.com/sverweij/dependency-cruiser/blob/v18.9.1/doc/cli.md), [parser](https://github.com/sverweij/dependency-cruiser/blob/v18.9.1/bin/dependency-cruiser.mjs), [executables](https://github.com/sverweij/dependency-cruiser/blob/v18.9.1/package.json), [JS exports](https://github.com/sverweij/dependency-cruiser/blob/v18.9.1/src/main/index.mjs). JS, TypeScript and related modules → resolved dependencies. Rule example: `forbidden` with `from.pathNot` set to `^test` and `to.path` set to `^test` catches non-test modules depending on test code. Report violations before grouping into folders.

- **CLI aliases** `dependency-cruiser`, `dependency-cruise`, `depcruise`. `dependency-cruiser --output-type dot src test lib index.ts`. Setup and rules: `--init`, `-c/--config`, `--validate` alias, `--no-config`, `--info`, `--metrics`, `--no-metrics`, `--baseline`, `--baseline-mode full|shrink-only|format`, `--ignore-known`, `--no-ignore-known`. Shrink-only removes fixed violations without accepting new ones.
- Extraction and filtering: `--do-not-follow`, `--include-only`, `--exclude`, `--max-depth`, `--module-systems`, `--ts-pre-compilation-deps`, `--ts-config`, `--webpack-config`, `--preserve-symlinks`. Pre-compilation dependencies can disappear from emitted JavaScript. `--focus` plus `--focus-depth` gives neighbors, `--reaches` transitive dependents, `--affected [revision]` changes and their dependents (default `main`), `--highlight`, `--collapse` by regex or folder depth. Keep the original extraction to check what aggregation hid.
- Freshness: `--cache`, `--cache-strategy metadata|content`, `--no-cache`. Metadata strategy uses Git. `--progress cli-feedback|performance-log|ndjson|none`, `--no-progress`, `--prefix`, `--suffix`, `-f/--output-to`, `-T/--output-type`. Reporters in the CLI guide: `err`, `err-long`, `dot`, `ddot`, `archi`/`cdot`, `flat`/`fdot`, `dot-webpage`, `mermaid`, `d2`, `err-html`, `markdown`, `html`, `csv`, `teamcity`, `azure-devops`, `text`, `json`, `anon`, `baseline`, `metrics`, `null`.
- `depcruise-fmt` reformats saved JSON. Its printed help lists `--output-to`, `--output-type`, `--include-only`, `--focus`, `--exclude`, `--collapse`, `--exit-code`, `--version`, `--help`. `depcruise-baseline` and `depcruise-wrap-stream-in-html` are deprecated in favor of `--baseline` and `dot-webpage`. **API** `cruise`, `format`, `allExtensions`, `getAvailableTranspilers`. Rule schema and reporter customization omitted.

### 16. Madge — diagnose missing modules before trusting cycles

v8.0.0 [README/API](https://github.com/pahen/madge/blob/v8.0.0/README.md), [CLI](https://github.com/pahen/madge/blob/v8.0.0/bin/cli.js). One CLI `madge [options] <src...>`. Build a JS/TS module adjacency map from files or directories, or ingest a predefined tree with `--stdin`. Re-scan after source or resolver changes. `madge --depends wheels.js path/src/app.js` finds dependents. `madge --circular --image graph.svg path/src/app.js` narrows the image to cycles.

- `--basedir`, `--extensions`, `--require-config`, `--webpack-config`, `--ts-config`, `--include-npm` (shallow), `--exclude`, `--summary`, `--circular`, `--depends`, `--orphans`, `--leaves`, `--json`, `--image`, `--layout`, `--dot`, `--rankdir`, `--no-color`, `--no-spinner`, `--no-count`, `--warning`, `--debug`. Check skipped files with `--warning`. An orphan has no incoming links, a leaf no outgoing links.
- **JS API** `madge(path, config)` resolves a promise to an object with `obj()`, `warnings()`, `circular()`, `circularGraph()`, `depends()`, `orphans()`, `leaves()`, `dot()`, `image()`, `svg()`. Config object fields and parser-specific tuning omitted. Missing resolution can break a real cycle into an apparently acyclic chain.

### 17. pydeps — arrow direction is a display choice

v3.0.9 [README and help](https://github.com/thebjorn/pydeps/blob/v3.0.9/README.rst), [parser](https://github.com/thebjorn/pydeps/blob/v3.0.9/pydeps/cli.py). One **CLI** `pydeps pydeps --max-bacon=4 --cluster`. Python source and the current import environment determine which bytecode import instructions and modules are found. Files never imported can be absent. By default arrows go **from the imported module** to its importer. `--reverse` changes that drawing. Recompute when environment or paths change.

- Discovery: `--find-package` (parser also accepts `--fname` in this mode), `--include-missing`, `--pylib`, `--pylib-all`, `--externals`, `--only`, `-x/--exclude`, `-xx/--exclude-exact`. `--max-bacon` defaults to two hops, zero unbounded. `--max-module-depth`, `--noise-level`, `--show-cycles`, `--show-deps`, `--show-raw-deps`, `--deps-output`. Inspect raw edges before filtering hubs.
- Render: `-T` SVG or PNG, `-o`, `--display`, `--noshow`/`--no-show`, `--no-output`, `--show-dot`, `--dot-output`, `--nodot`/`--no-dot`, `--rankdir TB|BT|LR|RL`, `--cluster`, `--min-cluster-size`, `--max-cluster-size`, `--keep-target-cluster`, `--collapse-target-cluster`, `--rmprefix`, `--start-color`. Graphviz needed for images. Other switches `--config`, `--no-config`, `--debug`, `--debug-mf`, `--log`, `--verbose`, `--version`, `--help`. Library internals excluded.

### 18. jdeps — audit the supplied Java artifacts

[Oracle JDK 25 man page](https://docs.oracle.com/en/java/javase/25/docs/specs/man/jdeps.html). One **CLI** `jdeps [options] path ...`. Class files, directories or JARs → class/package dependencies, or module reads. Freshness equals the supplied artifacts and lookup paths. `jdeps demo/jfc/Notepad/Notepad.jar` shows dependencies including `java.desktop`. `-dotoutput DIR` writes per-archive DOT and `summary.dot`. An API signature alone can create an edge.

- Reports: `-dotoutput/--dot-output`, `-s/-summary`, `-v/-verbose`, `-verbose:package`, `-verbose:class`, `-apionly/--api-only`, `-jdkinternals/--jdk-internals`, `-q/-quiet`, `-version/--version`, `-?/-h/--help`. Paths and roots `-cp/-classpath/--class-path`, `--module-path`, `--upgrade-module-path`, `--system`, `--add-modules`, `--multi-release`, `-m/--module`.
- Module operations `--generate-module-info`, `--generate-open-module`, `--check`, `--list-deps`, `--list-reduced-deps`, `--print-module-deps`, `--ignore-missing-deps`. Reduced output drops implied reads. Keep raw dependencies to explain a path.
- Filter classes with `-include`. Filter dependencies with one of `-p/-package/--package`, `-e/-regex/--regex`, `--require`. Also `-f/-filter`, `-filter:package`, `-filter:archive`, `-filter:module`, `-filter:none`, `--missing-deps`, `-R/--recursive`, `--no-recursive`, `-I/--inverse`, `--compile-time`. Inverse requires a package, regex or required module. `--ignore-missing-deps` can make a negative answer misleading.

### 19. ArchUnit — make a dependency question executable

[Java ArchUnit 1.5.1 user guide](https://www.archunit.org/userguide/html/000_Index.html). Java **API**, selected dependency and architecture rule families. No standalone CLI in this scope. `new ClassFileImporter().importPackages("com.mycompany.myapp")` imports compiled classes. Also `importPath`, `importClasspath`, `withImportOption`. JUnit `@AnalyzeClasses` and `@ArchTest` allow reuse across tests. Recompile before interpreting a source edit. Missing dependencies can become partial stubs, especially with `resolveMissingDependenciesFromClassPath=false`.

- `getAccessesFromSelf()` exposes `JavaMethodCall`, `JavaConstructorCall`, `JavaFieldAccess`. Use the appropriate access class when a rule cares about a call. General class dependencies are broader. `classes().that().resideInAPackage("..service..").should().onlyBeAccessed().byAnyPackage("..controller..", "..service..")` defines a rule evaluated by `check(importedClasses)`.
- `layeredArchitecture`, `consideringAllDependencies`, `whereLayer`, `mayOnlyBeAccessedByLayers`, `onionArchitecture`, `slices().matching("com.myapp.(*)..").should().beFreeOfCycles()`, `notDependOnEachOther`, `modules().definedByPackages`, `CycleDetector.detectCycles`, `adhereToPlantUmlDiagram`. `FreezingArchRule.freeze` records prior violations and removes fixed ones. For an agent reviewing a migration, show baseline count alongside new violations. Remaining predicates, metrics and JUnit configuration omitted.

## Architecture and hosted products

### 20. Structurizr — distinguish a design edge from extracted evidence

Rolling [command catalog](https://docs.structurizr.com/commands), [binaries v2026.09.19](https://docs.structurizr.com/binaries), [DSL](https://docs.structurizr.com/dsl/language), [export](https://docs.structurizr.com/export), [inspect](https://docs.structurizr.com/inspect), [validate](https://docs.structurizr.com/validate), [list](https://docs.structurizr.com/list). Public docs. Open core: commands except `server` are described as free and open source. The authored JSON/DSL workspace can lag implementation. Treat it as a design claim or policy input.

- **CLI prefix** `java -jar structurizr.war`. Complete names in `/commands`: `playground`, `local`, `server`, `export`, `push`, `pull`, `branches`, `create`, `delete`, `lock`, `unlock`, `merge`, `validate`, `inspect`, `list`, `version`, `help`. Local viewing allows layout edits. Remote administration and synchronization flags excluded.
- `validate`, `list`, `inspect` accept `-workspace`. `inspect` adds `-inspector`, `-severity` with `error,warning,info,ignore`, and returns the displayed violation count. `java -jar structurizr.war export -workspace workspace.json -format mermaid` exports views. Optional `-output`. Other formats `plantuml`, `plantuml/structurizr`, `plantuml/c4plantuml`, `websequencediagrams`, `static`, `png`, `svg`, `json`, `theme` or exporter class. Browser-based PNG/SVG requires appropriate Playwright dependencies. Some view features are lost in export.
- **DSL** `workspace` → `model` contains `person`, `softwareSystem`, `container`, `component`, deployment elements and `->` relationships. `!impliedRelationships` affects derived relationships. `views` supports `systemLandscape`, `systemContext`, `container`, `component`, `filtered`, `dynamic`, `deployment`, `custom`. `include`, `exclude`, `autoLayout` control views. Keep the original element IDs when comparing a diagram with the extracted implementation. Styling and scripting grammar omitted.

### 21. NDepend — open the evidence behind one matrix cell

Commercial .NET product, rolling public [Visual Studio graph guide](https://www.ndepend.com/docs/visual-studio-dependency-graph), [dependency structure matrix](https://www.ndepend.com/docs/dependency-structure-matrix-dsm), [licensing](https://www.ndepend.com/purchase). Scope is documented graph and matrix UI actions, not the build-machine CLI or complete CQLinq API. No license or project access used.

- **UI** right-click in Solution Explorer or editor → **Show on Dependency Graph**, or append an element. Search by name or regex, keep/remove matches, expand/collapse, center, group by assembly/namespace/type or cluster. Filter generated, third-party (default exclusion) or non-public elements. Select callers, callees or both with depth, children, Classes Implementer or Derived Classes. With a baseline use Changes Map. Click an edge for coupling graph/matrix, double-click for coupling graph. Export SVG, PNG, GraphML or JSON.
- **Matrix UI:** row and column elements can be different sets. Weight cells by coupled members or direct and indirect depth of use. A black cell in the latter mode signals a cycle. Click to open a path or cycle, right-click **Open this dependency** to drill down. **Edit a code query that matches paths** generates CQLinq using `DepthOfIsUsedBy` and `DepthOfIsUsing`. Matrix export: HTML, Excel, PNG or graph. A member count is a static coupling weight, not runtime frequency.
- **Freshness:** `.ndgraph` saves the actions used to produce the view. Restoring replays them against the analysis and can fail on a renamed or missing pivot. An agent should distinguish replay against current evidence from proof of what a reviewer previously saw.

### 22. GitHub dependency graph — repository visibility is part of scope

Hosted product, rolling public [overview](https://docs.github.com/en/code-security/concepts/supply-chain-security/dependency-graph), [explorer](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/secure-your-dependencies/explore-dependencies), [ecosystems](https://docs.github.com/en/code-security/reference/supply-chain-security/dependency-graph-supported-package-ecosystems). Public and private repositories and forks can have the feature enabled. Dependents are reported only for public repositories. Cargo/Rust is listed with `Cargo.lock` and `Cargo.toml`. Manifests, lockfiles and submitted snapshots determine freshness. A dirty working tree can differ.

- **UI** Insights → Dependency graph → search packages with `ecosystem:` and `relationship:direct`, `relationship:transitive` or `relationship:inconclusive`. Use **Show paths** when transitivity is supported. Check license and manifest. **Dependents** is a reverse public view. A private consumer can be invisible.
- **REST** under `/repos/{owner}/{repo}/dependency-graph/`, docs examples use `X-GitHub-Api-Version: 2026-03-10`. [Review](https://docs.github.com/en/rest/dependency-graph/dependency-review) `GET compare/{basehead}` with `base...head` and optional `name` for a manifest. The reference documents `403` for forks or private repos without GitHub Advanced Security. [SBOM](https://docs.github.com/en/rest/dependency-graph/sboms) `GET sbom`, `GET sbom/generate-report`, `GET sbom/fetch-report/{sbom_uuid}` for SPDX-compatible export. Fine-grained tokens need Contents read for these GETs. Public resources can be read anonymously. [Submission](https://docs.github.com/en/rest/dependency-graph/dependency-submission) `POST snapshots` needs Contents write and includes revision, detector, job and scan time. Listed for provenance only. No calls to dependency graph endpoints were made. GraphQL, security alerts and general repository APIs omitted.

## Proposed experiments for Parseltongue

These are designs and rejection tests, **not shipped commands or measured results**. Start each at `inspect` and keep existing JSON stable unless the caller opts in. A read-only lookup must never launch Cargo. Collect extra evidence only during authorized preparation. Keep CBM source evidence and compiler rows independently attributable.

### A. Attach a unit witness to the selected call

**Proposed first.** Extend the [selected build](candidates.md#1-carry-the-build-through-every-answer) with an expandable answer to “why this unit?” Show one chain from the requested workspace target through dependency kind, alias and feature request to the effective compiler unit. Mark each hop declared, resolved, planned or compiler-observed. Display the effective feature set separately from the request. Record snapshot, opaque package ID, target kind/name, host/target role, platform, profile, mode, toolchain and producer. Keep the compiler invocation identity when available. A plan-only or ambiguous match should stop at that boundary. Borrow Cargo's unit split and Bazel's explicit universe.

Example of the **proposed display**, with one missing record: “Firmware library → normal `log`: `std` off in plan, compiler record missing. Build script → build dependency `log`: `std` requested and observed. Next: recover the firmware invocation.” Neither row says the library invoked a logging function.

**Rust counterexample.** A resolver-2 `#![no_std]` library depends on `log` normally and via `[build-dependencies]` with `features = ["std"]`, as in the [resolver example](https://doc.rust-lang.org/cargo/reference/resolver.html#feature-resolver-version-2). A build script uses the host copy. One package version can yield two effective feature sets. A second consumer may rename the dependency. Neither its local spelling nor its package version identifies the invocation.

**Reject if:** in a proposed fixture with pinned features, compare normalized nightly unit JSON against independently captured compiler arguments for a production build, then enable `std` normally and repeat in reverse indexing order. Require distinct host and normal evidence on the first build, the newly enabled feature on the second, and correct aliases on both. Delete one compiler record and require a visible gap. Reject the design for any false `std` claim, missing downstream caller in the same selection, cross-snapshot join or inferred compilation success. A stable installation lacking unit data must still answer existing queries.

### B. Expand a module edge into one typed site

**Proposed.** For a selected owner, group direct sites by source module, destination module, relation and unit. Return the first site, total, omitted count and exact source span. Let the next lookup expand the group without changing snapshots. Preserve import, re-export, type reference, function value, direct call and unresolved dispatch as distinct evidence where the producer can tell. If it cannot, retain the broader reference. Use the ideas behind `crawk why`, Nx edge-to-file and ArchUnitRust's before/after counts. Keep paths bounded and computed on demand.

**Rust counterexample.** Module `facade` re-exports `device::publish` as `send`. `install` stores `facade::send` in an `Option<fn()>`. `flush` calls the stored pointer. Only `force` directly calls `facade::send()`. An import graph can connect all three to the same device. A direct-call rule should flag only `force`. The indirect route is still worth reviewing.

**Reject if:** add a second same-name `publish`, remove `force` and then restore it behind a feature. Compare expanded direct sites with `v2_call_edges` for each `build_config` and a hand-labeled fixture. Require one direct site when active, none when absent, and separate reference/indirect evidence or explicit unknowns. Cap output at one site, expand and compare counts. Reject on invented direct calls, disappearing uncertainty, stale owner selection or an aggregate that cannot reproduce the original evidence.

### C. Replay a verification question when a build input changes

**Proposed.** Save the selected question and its previous evidence separately. On a new snapshot, compute reverse dependents **within a named universe** from changed inputs, then return one candidate check with its input → unit → consumer → test chain, producer freshness and omitted alternatives. Prefer a known owner over name similarity. Missing build-script or proc-macro inputs widen the check or leave it open. A successful test run and a test that checks the changed outcome are different observations. Borrow NDepend's replay, Pants' addresses and the [candidate review loop](candidates.md#the-product-decision).

**Rust counterexample.** `build.rs` emits `cargo::rerun-if-changed=policy.txt` and writes a constant in `OUT_DIR` read with `include!`. Change only `policy.txt` so a completion check ignores a generation. The helper name, caller, package graph and tracked `.rs` files stay fixed. The [Cargo change-detection contract](https://doc.rust-lang.org/cargo/reference/build-scripts.html#change-detection) explains why a Rust-source-only diff misses the change.

**Reject if:** seed two consumers and an unrelated workspace member. Have one test use matching tickets only, another reuse a slot with a stale generation. Compare the suggested scope and stale/current labels with an independent clean rebuild and full test run for both policies. Hide the producer input, rename a pivot and interrupt one rebuild. Reject on a missed failing consumer without a coverage warning, a stale answer marked current, or a passing smoke test presented as evidence for the stale-generation case. If scope always expands to the whole workspace with complete inputs, the optimization has not earned its cost.

**Reject for v2.1.6:** a single untyped, transitively reduced “impact” graph used as a deletion or test-skipping oracle. A direct dependency can disappear in the reduced view. A host-only edge can remain in a union. A re-export can connect a caller that never invokes the function. A compact diagram is useful when every aggregate links back to the direct typed rows and discloses its filters.

## Method, second pass and gaps

**Pass 1 — discover and read.** Located the local README and candidates through Codebase Memory. Read the v2.1.5 build, evidence and CLI sections and the candidate tasks for a Rust systems programmer. Followed named projects to upstream manuals, READMEs and examples. Targeted [GitHub repository search](https://api.github.com/search/repositories?q=rust+architecture+dependencies+graph&per_page=10) found crawk and rustograph. [crates.io](https://crates.io/api/v1/crates?q=dependency%20graph&per_page=20) and [docs.rs](https://docs.rs/releases/search?query=dependency+graph) surfaced guppy, ArchUnitRust and version leads. General search was less useful. Selected additional tools for version mediation, dependency matrices and private-repository visibility. No search result alone supports a command claim.

**Pass 2 — verify the surface.** Revisited help blocks, parser declarations, generated API pages, CLI catalogs and edition-specific guides. Compared rolling READMEs with available tags. Counts refer to numbered entries, not distinct binaries. Names grouped after a prefix are alternatives. Options listed together are inventories, not necessarily valid combinations. Libraries, operators, UI gestures and MCP tools are labeled separately. One-shot results describe the supplied files, artifacts or resolution at collection time unless a cache, server snapshot or replay is identified above. Agent uses and evidence limits are analysis of those contracts. Public documentation only, including for commercial and private-repository features. No private code, credentials, licenses, product sessions, builds or uploads used.

| Second-pass finding | Correction applied |
|---|---|
| Cargo `tree` defaults to the host. `metadata` resolution spans platforms. `--filter-platform` leaves declarations intact. | Record platform and graph layer before diffing. `--no-deps` means resolution absent. |
| cargo-modules help text mentions `--cargo-all-features` in prose, but the option table spells `--all-features`. | Use the listed spelling. |
| crawk v0.7.1 shares target namespaces. Rolling documentation splits them. Its parser also restricts highlight to DOT. | Kept tag behavior separate and qualified highlighting. |
| Bazel `somepath` is arbitrary. Buck2 documents shortest. Bazel `mod all_paths` simplifies paths. Buck2 `labels` has a heading but no implementation. | Kept operator contracts separate. |
| Bazel HEAD command catalog and individual `cquery`/`aquery` pages list different output sets. | Reported the extra formats by source. Confirm against the deployed binary before depending on them. |
| Pants 2.29 labels itself deprecated. Nx hides workspace MCP tools by default. | Rechecked the three Pants goals at 2.33 and recorded `--no-minimal` plus editor conditions. |
| dependency-cruiser v18.9.1 CLI prose lists `amd, cjs, es6` as defaults. Parser help also lists `tsd`. | Default set unresolved. Specify `--module-systems` explicitly when comparing graphs. Retained deprecated wrapper status. |
| Older pydeps examples use `--show`. Current parser exposes `--no-show` with display enabled by default. | Did not treat the old example as a supported flag. |
| The current Structurizr command catalog includes `local` and `server`. NDepend persists actions, not just a frozen list. | Used the current distribution syntax and separated view replay from historical evidence. |

**Access gaps and unconfirmed leads, 2026-12-25:**

- Google returned a JavaScript retry page. DuckDuckGo returned a challenge. Bing returned generic Rust results. Discovery relied on targeted public registry and repository search plus direct sources. Private projects, undocumented commands and the wider web cannot be claimed exhaustive.
- Bazel `/versions/8.4.0/query/{language,cquery,aquery}` returned 404. The cited HEAD pages were readable. Structurizr `/cli` returned a shell without a usable command list. `/commands` and individual pages supplied the inventory. NDepend `/docs/dependency-graph` returned 404. The Visual Studio guide linked by its DSM page worked.
- GitHub's crawk `contents/src` lookup returned 403 rate limit. The guessed `src/cli.rs` returned 404, resolved via `src/cli/mod.rs`. The guessed dependency-cruiser `bin/dependency-cruise.mjs` returned 404. The package manifest maps that alias to `bin/dependency-cruiser.mjs`.
- Pants 2.33 `/docs/using-pants/concepts/dependencies` and `/docs/using-pants/key-concepts/dependencies` returned 404. Target inference internals were not verified. Nx `/docs/technologies/rust/introduction` and `Monodon/nx-rust`'s `main/README.md` returned 404. These failures do not establish lack of Rust support.
- No live test of MCP availability, private-repository permissions, enterprise editions, cache invalidation or example outputs. Rust support is directly sourced for the Rust entries, Bazel rules, Buck2 rules and GitHub's Cargo inventory. The other entries contribute comparison patterns only.
