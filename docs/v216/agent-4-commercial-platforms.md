# Commercial and hosted code graphs

[v2.1.6 candidates](candidates.md) · Agent 4 · Documentation reviewed **2026-12-25** · [Operations](#operation-comparison) · [Walkthroughs](#three-documentation-walkthroughs) · [Proposals](#proposed-parseltongue-experiments) · [Gaps](#gaps-and-access-failures)

**First experiment: give a reviewer a way to ask whether a result is complete for a specified build.** Moderne documents five reasons to refuse a complete answer. Lineai preserves useful lower bounds. GitLab Orbit shows edited text even when graph refresh fails. Together these address a real [v2.1.5 failure mode](../../README.md#8-build-verification-and-limits): the compiler can expose a caller of `audit_log` while the analyzer returns zero definitions. Deleting the function on that evidence would be a mistake.

## Operation comparison

Read across a row before substituting one product for another. A reference can be a use without a call. An aggregate dependency can represent hundreds of sites. A history edge can exist without any shared symbol.

| Product | Find the starting point | Follow or explain an edge | What bounds the answer |
|---|---|---|---|
| [GitLab Orbit](#gitlab-orbit) | `grep`, `schema` | `context`, GQL `ANY SHORTEST` | Local edits vs server default branch, permissions, hop limit |
| [Moderne](#moderne) | `mod search`, `findMethods` | `navigate definition --references`, `codeNavigate` | Source set, dependency version, index coverage, pagination |
| [Lineai](#lineai-former-codelogic-repository) | `lineai-graph-search` | `lineai-graph-impact`, `lineai-graph-path-explain` | Materialized view, server capabilities, incomplete traversal |
| [JetBrains](#jetbrains-rustrover-and-intellij-idea) | `search_symbol` | `analyze_calls`, resume with `treePath` | IDE resolution, exact signature, selected scope, display budget |
| [Sourcegraph](#sourcegraph) | `src search`, `keyword_search` | `go_to_definition`, `find_references` | Revision, producer, package identity, accessible repos |
| [GitHub](#github) | Web `symbol:`, CLI `gh search code` | Symbols pane, dependency review | Different engines, active vs default branch, package vs symbol |
| [Understand](#scitools-understand) | `und list`, `Ent.refs()` | `Ent.dependsby()`, `und export -dependencies` | Project file set, last analysis, compile vs link mode |
| [Lattix](#lattix) | Partition or delta tag | `ldcreport -impact` or `-uses` | Model, filters, transitive closure |
| [Structure101](#structure101-for-java) | Slice scope and level | Dependency breakout, `report-dependencies` | Parsed classes and project filters |
| [NDepend](#ndepend) | `ndepend-search-code-metrics` | Matrix cell → paths query → graph | .NET solution, analysis snapshot and baseline |
| [Sonargraph](#sonargraph) | Cycle view | Compute weighted candidate removals | Active model, constraints, analyzer configuration |
| [CodeScene](#codescene) | Hotspot or file | `change-coupling`, X-Ray | Co-change definition, history window |
| [Greptile](#greptile) | PR, finding or knowledge base | Review context and synthesized documents | Repository and published section version |
| [Augment](#augment-context-engine) | `codebase-retrieval` | Ranked context, then read source | Working directory or connected default branches |
| [Cursor](#cursor-and-grok-build) | Semantic search historically, Instant Grep in successor docs | Open a match or ask Explore for a summary | Index generation, local edits, model context |
| [CodeViz](#codeviz) | `CodeViz: Show Webview` | Click node or connection | Generated diagram and refresh state |
| [Swimm](#swimm-explore) | `Analyze Repo` | Expand module → call tree → `Code` | Analysis run and generated explanation |
| [CodeSee](#codesee-action) | Workflow event | Generate and upload map | Historical action only, service unverified |

## Method and scope

Pass one followed the named products, targeted web and public GitHub repository searches, upstream READMEs, vendor indexes, help tables of contents and API references. Discovery included GitLab's old knowledge-graph route leading to Orbit and hello2morrow's separate Build manual. Pass two checked command tables against examples, product editions, action manifests and pinned README content. [Corrections](#second-pass-corrections) record conflicts. Only public documentation was read. No product command, agent tool, query, upload or workflow below was executed. No accounts, private projects or customer instances were accessed.

**Reading key.** Unless explicitly versioned, each entry uses rolling first-party docs as read on 2026-12-25. Links to GitHub snapshots use the observed revision where available. Command lists use a shared prefix followed by separate suffixes. Examples are documentation examples or labeled adaptations. UI labels, prompt names, MCP tools, HTTP routes and shell commands are different interfaces. Public documentation does not establish free product access. Missing support means unverified here. Only explicit Rust evidence is called out. Coverage is bounded by the cited catalogs, with omissions specified locally.

## Graph navigation for agents

### GitLab Orbit

[Overview and editions](https://docs.gitlab.com/orbit/) · [CLI](https://docs.gitlab.com/orbit/cli/) · [Agent setup](https://docs.gitlab.com/orbit/agents/) · [Indexing](https://docs.gitlab.com/orbit/how-it-works/) · [Schema and Rust](https://docs.gitlab.com/orbit/schema/)

Premium and Ultimate on GitLab.com, Self-Managed and Dedicated. Hosted nodes include projects, branches, files, definitions, merge requests, pipelines and jobs. The server reindexes the default branch on changes and applies permissions at query time. A server definition ID includes project, branch, path, qualified name and position. Moving code can change it. Rust `.rs` has cross-file `CALLS` and `EXTENDS`, with no other reference relationships promised. No Cargo feature selection is established by that row.

The local graph is code only, works offline without an account, requires Git 2.38+ and uses a DuckDB file per indexed commit. `grep` and `context` refresh new commits and edited files. If indexing an edit fails or takes over two seconds, `grep` marks the file `(edited since index)` and omits its definitions. An agent can still open the matching line. Direct SQL readers should check which revision was indexed.

**CLI command table**, under `glab orbit` or standalone `orbit`. The setup guide specifies `glab` 1.126+. Wrapper options `--yes`, `--install`, `--update` belong to `glab orbit`.

- `workspace index`, `workspace list`, `workspace sql`, `workspace schema`, `workspace reset`. SQL is read-only. Local commands accept `--db`. Index options include `--async`, `--wait`, `--timeout` in seconds. Async reports `indexing`, `indexed` or `queued` as JSON. Reader wait timeout exits `75`.
- `grep` supports `-F`, `-A`, `-B`, `-C`, `-w`, `-l`, `-c`, `-g`, `-t`, regex, `def:`, `class:` and remote `mr:`, `issue:`, `commit:`, `comment:`. Plain words ignore case, underscores and hyphens. `context` takes names, qualified names, paths, `path:start-end`, directories, `mr:`, `issue:`, `branch:`, `pipeline:`, `job:` or GitLab URLs. No target asks about the current branch's MR and failed jobs.
- `query` takes GQL or `--file` with a JSON body. `--response-format llm` gives TOON, `raw` JSON, `gql` a text table. `status` supports `--full-path`, `--namespace-id`, `--project-id`, `--response-format`. `schema` accepts node names. Remaining entries: `skills get`, `setup`, `uninstall`, `config` (example `config set telemetry.enabled false`), `version`. Additional per-command flags outside the public table require binary help.

**[GQL](https://docs.gitlab.com/orbit/queries/query-language/) and [query examples](https://docs.gitlab.com/orbit/queries/).** GQL became the default in GitLab 19.4.7, 19.5.5 and 19.6. Bound at least one node by ID or literal property, both ends for shortest paths. `LIMIT` alone is insufficient. Connected `MATCH`, `WHERE`, `AND`, `NOT`, `=`, `<>`, `!=`, `<`, `<=`, `>`, `>=`, `IN`, `STARTS WITH`, `ENDS WITH`, `CONTAINS`, `IS NULL`, `IS NOT NULL`, `token_match`, `all_tokens`, `any_tokens`, `type(r)`, `RETURN`, `properties(n)`, projections, `AS`, `count`, `count(DISTINCT x)`, `sum`, `avg`, `min`, `max`, `date_trunc`, `ORDER BY`, `SKIP` or `OFFSET`, `LIMIT`, `CALL db.schema()`, `DEBUG`. Variable-length edges stop at three hops. `ANY SHORTEST` and `SHORTEST 1` return a witness. Cyclic patterns, writes, `OR`, `OPTIONAL MATCH` and `count(*)` are rejected. `File.content`, `Definition.content` and `MergeRequest.diff` are fetched at query time.

**[MCP](https://docs.gitlab.com/orbit/agents/mcp/)** at `/api/v4/orbit/mcp` exposes `list_commands` and `invoke_command`. The invocable commands are `query_graph`, `get_graph_schema` (`expand_nodes`), `get_response_format`. GitLab's general MCP server instead exposes individual tools via the optional `orbit` toolset. **[REST](https://docs.gitlab.com/api/orbit/)** under `/api/v4/orbit`: `POST /query`, `POST /query/:name`, `GET /skills`, `GET /skills/:name`, `GET /skills/:name/*path`, experimental `GET /grep` and `POST /context`. GraphQL `Query.orbit` is experimental. The documented default shared query quota is 60 per minute. HTTP `429` maps to CLI `5`.

### Moderne

[CLI catalog including search and navigation](https://docs.moderne.io/user-documentation/moderne-cli/cli-reference.md) · [Remote MCP tool schemas](https://docs.moderne.io/user-documentation/agent-tools/mcp/remote-server.md)

`mod build` creates Lossless Semantic Trees. Trigrep indexes text, type attribution, dependencies and authors. `mod search` reads a local working set or `moderne://<organization>` within account permissions. Local repositories without an index are skipped. Earlier indexes can require rebuilding for resolved-name matching. Navigation reports the source set anchoring a lookup and uses its resolved dependency version. This matters when two services import different versions of a library. The cited examples cover Java and other ecosystems, with no Rust equivalence assumed.

**CLI, complete `navigate` family and `search` options.**

- `mod navigate definition` takes an overload-aware symbol or file position. `--anchor`, `--at`, `--in`, `--organization` / `--org`, `--lines` (`0` for location), `--references` (outgoing references), `--depth` (implies references, up to 5), `--callee-lines`. `mod navigate symbols` lists declarations by line with `--in`, `--references`. `mod navigate read` accepts `path[:line]`, `--from`, `--to`, `--in`.
- `mod search`: `-m` / `--max` defaults to 100 matching files, overridden by `count:` or `count:all`. `--output` accepts `rich`, `plain`, `summary`, `repositories`. `--syntax` accepts `sourcegraph`, `zoekt`, `sql`. `--save` and `--name` retain organization results as a changeset. `-y` / `--yes` confirms a scan.
- Query vocabulary: implicit AND, `OR`, `NOT`, parentheses, phrases, slash regex, negated filters, `file:`, `repo:`, `lang:`, `case:yes`, `scope:code`, `scope:strings`, `scope:comments`, `select:file`, `select:symbol.<kind>`, `dependency:`, `call:`, `ref:`, `ref.new:`, `ref.call:`, `ref.field:`, `ref.any:`, `ref.[type,call]:`, `ref.owner:`, `sym:`, `implements:`, `extends:`, `annotated:`, `returns:`, `throws:`. `call:java.util.List.remove(int)` selects an overload. `*` matches one parameter and `..` any number. Two adjacent call filters must match a single symbol. Intersect separate file results for “file containing both”. Organization SQL exposes `search()`, `search_lines()`, `search_matches()`, `organizations()`, `recipe()`. Omitted: full mainframe symbol taxonomy, structural patterns, SQL column lists and non-navigation command trees including recipes, configuration, agent launchers and Git.

**Remote MCP, all 17 listed names.** `codeSearch`, `codeSearchSql`, `findMethods`, `findTypes`, `findImplementations`, `usageExamples`, `readFile`, `codeNavigate`, `searchForRecipe`, `describeRecipeOptions`, `describeRecipeDataTables`, `runRecipe`, `processDataTableSql`, `listOrganizations`, `createUserOrganization`, `updateUserOrganization`, `deleteUserOrganization`. `findMethods` accepts `organizationId`, `method`, `language`, `limit`, `after`, `requireComplete`. It includes subtype calls. `readFile` can read the search commit. `codeSearch` with `requireComplete: true` errors on missing index coverage, unchecked access, remaining pages, query warnings or a per-file cap. A narrowly scoped search can satisfy that contract where a broad one cannot.

### Lineai (former CodeLogic repository)

[Original repository redirect](https://github.com/CodeLogicIncEngineering/codelogic-mcp-server) · [Pinned README](https://raw.githubusercontent.com/lineai-intelligence/lineai-mcp-server/8dc4b9351631699a18bde32eb1dca360d0854423/README.md) · [Architecture and endpoint mapping, version 1.3.2 in document](https://raw.githubusercontent.com/lineai-intelligence/lineai-mcp-server/8dc4b9351631699a18bde32eb1dca360d0854423/docs/architecture.md)

Public connector to a credentialed dependency service. A scanned workspace's materialized view connects code entities and database objects. Pin `materialized_view_id` or choose `workspace` on any tool. Without overrides, the default workspace's latest view can move between calls. View resolution, method lookups and impact results can be cached. Discover edge types on the actual deployment. The README specifies API 25.10.0+ for connector versions 0.4.0+, with graph routes and newer bounded behavior independently deployment-dependent.

**MCP, all eight.** `lineai-method-impact` takes `method`, optional `class` and `depth`. A fully qualified class disambiguates a short name. Ambiguous matches return candidates. `lineai-database-impact` takes `entity_type` (`table`, `view`, `column`), `name`, and `table_or_view` for columns. The architecture notes impact lookup for at most the first five matches.

| MCP suffix after `lineai-graph-` | HTTP under `/api/ai-retrieval/graph/` | Inputs and interpretation |
|---|---|---|
| `capabilities` | `GET capabilities` | View-specific relationships, limits and flags |
| `search` | `POST search` | `query` or `q`, `identity_prefix`, `prefer_latest_scan`, `limit`. Compare ranked `hits` to `totalHitCount` |
| `impact` | `POST impact` | `seed_node_ids`, `direction` upstream, downstream or both, `depth` 1–10, default 3. Upstream finds dependents |
| `path-explain` | `POST path` | `from_node_id`, `to_node_id`, `max_depth`. A shortest path in this view |
| `validate-change-scope` | `POST validate-change-scope` | `seed_node_ids`, `proposed_change_summary`. Heuristic checklist |
| `owners` | `POST owners` | `node_id` or `identity_prefix`. Best-effort owner-like properties |

MCP accepts documented snake-case arguments, HTTP uses camelCase. Short-name and database lookups use `POST /api/ai-retrieval/search/` plus `shortname`, `table`, `column` or `view`. Legacy full impact uses `GET /api/dependency/impact/full/{id}/list?viewId=…`. The method tool can fall back to that route. Check `status`, `truncated`, `nodeCount`, `staticAnalysisGap`, `assumptionsApplied` and ignored-option notices before presenting an impact set. Older servers can ignore traversal limits. `partial` establishes a lower bound.

### JetBrains RustRover and IntelliJ IDEA

[RustRover MCP](https://www.jetbrains.com/help/rust/mcp-server.html) · [Rust navigation](https://www.jetbrains.com/help/rust/navigating-through-the-source-code.html) · [IntelliJ MCP](https://www.jetbrains.com/help/idea/mcp-server.html) · [IntelliJ hierarchy](https://www.jetbrains.com/help/idea/viewing-structure-and-hierarchy-of-the-source-code.html) · 2026.3 help, integrated server since 2025.2

The IDE must be running with MCP enabled and access approved. The active project model supplies declarations and call hierarchy. Source, source jars or decompiled libraries can contribute where resolvable. RustRover explicitly lists `analyze_calls`, though the shared examples are Java and do not establish Rust trait or macro completeness. No snapshot pin or refresh latency guarantee appears in these tool descriptions.

- **MCP, analysis, code insight and search groups:** `analyze_calls`, `build_project`, `get_file_problems`, `get_project_dependencies`, `get_project_modules`, `lint_files`, `get_symbol_info`, `search_file`, `search_regex`, `search_symbol`, `search_text`. Also useful: `read_file`, `generate_psi_tree`, `rename_refactoring`, `get_run_configurations`, `execute_run_configuration`. Other IDE operations including database, terminal, debugging, patching and inspection scripting are outside scope.
- `search_symbol` takes `q`, `paths`, `include_external`, `limit`, `projectPath`. `analyze_calls` takes `symbolFqn`, `analysisKind` (`INCOMING_CALLS` or `OUTGOING_CALLS`), `depth` (default 5), `maxChildren` (50), `maxNodes` (1,000), `treePath`, `childOffset`, `timeout`, `projectPath`. Ambiguity returns exact signatures. The text tree includes `filePath` and a copyable signature path per node. Reopen a subtree and page siblings instead of restarting at the root.
- **UI:** RustRover `Go to Declaration or Usages`, `Go to implementation`. IntelliJ `Navigate` → `Type Hierarchy`, `Method Hierarchy` or `Call Hierarchy`. Method overrides, class inheritance and call edges differ. A field's call hierarchy lists using methods. Switch callers/callees, choose `Project`, `Test`, `All`, `This class` or a custom scope, `Pin Tab`, refresh or export text.

## Hosted search and code intelligence

### Sourcegraph

[Navigation types](https://sourcegraph.com/docs/code-navigation.md) · [Precise setup](https://sourcegraph.com/docs/code-navigation/precise-code-navigation.md) · [Pinned Rust indexer README](https://raw.githubusercontent.com/scip-code/scip-rust/faeca11e25ed06bbcc2d5b986c0d9ce228cd7dd8/README.md)

On an authorized instance the UI offers hover, smart summaries, Go to definition, Find references, Implementations, Supers, dependency navigation and symbol search. Precise navigation links occurrences by indexed symbol identity. Cross-repo links need matching package versions, indexes on both sides and access. `rust-analyzer scip .` is the documented Rust indexing command wrapped by `scip-rust`. Processing and commit-graph refresh precede availability. A nearby commit can supply translated positions. Edited lines can fail translation. Web hovers and definitions can fall back to search heuristics. Optional syntactic results belong to the references panel, whose selected source can differ from the hover. An agent should record both revision and result source.

**[CLI README](https://raw.githubusercontent.com/sourcegraph/src-cli/0c22d33e963ac52f9952fd80b27facfe98cef640/README.md) and [root help](https://sourcegraph.com/docs/cli/references.md).** All root names below, graph-adjacent subtrees expanded. Use `src -h` or `src <subcommand> -h` against the installed version.

- [**`src search`**](https://sourcegraph.com/docs/cli/references/search.md): `-json`, `-explain-json`, `-stream`, `-display` (stream-only display cap, statistics continue), `-less`, `-trace`, `-dump-requests`, `-get-curl`, `-insecure-skip-verify`, `-user-agent-telemetry`. Avoid leaking tokens through diagnostic output. Use `--` before a leading negative filter. [**`src search-jobs`**](https://sourcegraph.com/docs/cli/references/search-jobs.md): `cancel`, `create`, `delete`, `get`, `list`, `logs`, `restart`, `results`.
- [**`src code-intel upload`**](https://sourcegraph.com/docs/cli/references/code-intel/upload.md) is the [listed child](https://sourcegraph.com/docs/cli/references/code-intel.md). Default `./index.scip`. Identity flags `-repo`, `-commit` (40-character hash), `-root`, `-file`, `-indexer`, `-indexerVersion`. Transport and reporting `-json`, `-open`, `-no-progress`, `-max-concurrency`, `-max-payload-size`, `-ignore-upload-failure`, `-github-token`, `-gitlab-token`, `-trace`, `-insecure-skip-verify`. Internal `-associated-index-id`, `-upload-route`. Ignoring upload failure defeats an exit-code freshness check.
- [**`src api`**](https://sourcegraph.com/docs/cli/references/api.md) accepts stdin, `--query`, `--vars` or `variable=value`. GraphQL errors exit `2`. [**`src lsp`**](https://sourcegraph.com/docs/cli/references/lsp.md) proxies code intelligence. Both have request tracing and transport options. [**`src repos`**](https://sourcegraph.com/docs/cli/references/repos.md): `add-metadata`, `delete`, `delete-metadata`, `get`, `list`, `update-metadata`. [**`src codeowners`**](https://sourcegraph.com/docs/cli/references/codeowners.md): `create`, `delete`, `get`, `update`.
- Other roots under `src`: `abc`, `auth`, `batch`, `config`, `debug`, `extsvc`, `login`, `orgs`, `serve-git`, `snapshot`, `users`, `version`. Their nested administration, batch and authentication options and individual job flags are omitted.

**[Query syntax](https://sourcegraph.com/docs/code-search/queries.md).** Adapted CLI example: `src search -json 'lang:rust type:symbol /^alert$/ select:symbol.function'`. That finds declaration names. Start a reference lookup separately.

- Keyword terms, quoted phrases, `/regex/`, `AND`, `OR`, `NOT`, parentheses, `-filter:`. `NOT` cannot negate a group. `patterntype:` accepts `keyword`, `regexp`, `standard`, `literal`, `structural`.
- `repo:` / `r:`, `rev:` / `revision:`, `file:` / `f:` / `path:`, `lang:` / `l:` / `language:`, `content:`, `context:`, `case:`, `fork:`, `archived:`, `visibility:`, `index:`, `count:`, `timeout:`. `repo:…@revision` is an alternative to `rev:`. `index:only` excludes unindexed revisions. `type:` values `file`, `path`, `repo`, `symbol`, `diff`, `commit`. History filters `author:`, `committer:`, `after:` / `since:`, `before:` / `until:`, `message:` / `m:` / `msg:`.
- Predicates after `repo:` are `has.file`, `has.path`, `has.content`, `has.description`, `has.topic`, `has.meta`, `has.commit.after`. After `file:` use `has.content`, `has.owner`, `has.contributor`. `rev:at.time` selects by date. `select:` projects and deduplicates `repo`, `file`, `file.path`, `file.directory`, `file.owners`, `content`, `symbol`, `symbol.<kind>`, `commit.diff.added`, `commit.diff.removed`. Full kind and glob tables at the syntax link.

**APIs.** [Streaming search](https://sourcegraph.com/docs/api/stream-api.md) uses `GET /.api/search/stream` with `q`, `v`, `t`, `max-line-len`, `cm`, `display`, `cl`. SSE events: `matches`, `progress`, `filters`, `alert`, `done`. Preserve warnings even after matches arrive. [GraphQL](https://sourcegraph.com/docs/api/graphql.md) at `/.api/graphql` is designated a debug API without compatibility guarantees. The CLI example is `echo 'query($query: String!) { search(query: $query) { results { resultCount } } }' | src api 'query=Router'`. The HTTP manual separately demonstrates `matchCount`. Check the instance schema. [Versioned external API](https://sourcegraph.com/docs/api.md) rollout starts at 7.0, with deployment-specific OpenAPI under `/api-reference`. No private schema introspection was attempted.

**[MCP](https://sourcegraph.com/docs/api/mcp.md)** requires instance enablement and `MCP#ACCESS`. `/.api/mcp` and compatibility alias `/.api/mcp/all` list `read_file`, `list_files`, `list_repos`, `list_refs`, `keyword_search`, `nls_search`, `evaluator`, `go_to_definition`, `find_references`, `commit_search`, `diff_search`, `compare_revisions`, `get_contributor_repos`, `code_finder`, `deepsearch`, `deepsearch_read`, `deepsearch_list`. The last three also form `/.api/mcp/deepsearch`. Navigation takes `repo`, `path`, `symbol`, optional `revision`. Start at a use for definition and at the definition for references, whose `limit` defaults to 10.

The separate [beta batch endpoint](https://sourcegraph.com/docs/agentic-batch-changes/mcp.md) `/.api/mcp/abc` lists `start_batch_change`, `start_batch_change_unattended`, `list_batch_changes`, `read_batch_change`, `answer_batch_change_question`, `decide_batch_change_approval`, `list_batch_change_standing_approvals`, `revoke_batch_change_standing_approval`, `list_batch_change_workspaces`, `read_batch_change_workspace_diff`, `read_batch_change_workspace_logs`, `read_batch_change_spec`, `read_batch_change_transcript`, `message_batch_change`, `control_batch_change_turn`, `stop_batch_change`. These are workflow operations with separate permissions. None supplies a Rust compiler witness.

### GitHub

[Web query syntax](https://docs.github.com/en/search-github/github-code-search/understanding-github-code-search-syntax) · [Search limits](https://docs.github.com/en/search-github/github-code-search/about-github-code-search) · [Code navigation](https://docs.github.com/en/repositories/working-with-files/using-files/navigating-code-on-github) · [CLI help](https://cli.github.com/manual/gh_search_code) · [Pinned MCP README](https://raw.githubusercontent.com/github/github-mcp-server/abadc771cdadacb4de16dc59dd8faf748ee82ab6/README.md)

**Web.** Tree-sitter associates names with definitions and reference locations within a repository. Rust is listed. Click a highlighted symbol or use the symbols pane → `In this file`, `Search for this symbol in this repository`, `all repositories`, `All Symbols`. Navigation requires an active branch and fewer than 100,000 files. New web code search covers indexed default branches, including accessible private repositories, with exclusions, a 1,000-character query limit and at most 100 results. An agent cannot infer exhaustive caller coverage.

- Operators `AND`, `OR`, `NOT`, parentheses, quotes, slash regex, `(?-i)` for case sensitivity, glob paths. Qualifiers `repo:`, `org:`, `user:`, `enterprise:`, `language:`, `license:`, `path:`, `symbol:`, `content:`, `is:archived`, `is:fork`, `is:vendored`, `is:generated`. Bare terms can match paths. The manual's `language:rust symbol:/^String::to_.*/` searches definitions only.
- **CLI** `gh search code <query>` uses legacy search. Full options `--extension`, `--filename`, `--jq` / `-q`, `--json`, `--language`, `--limit` / `-L` (30), `--match` (`file` or `path`), `--owner`, `--repo` / `-R`, `--size`, `--template` / `-t`, `--web` / `-w`. JSON fields `path`, `repository`, `sha`, `textMatches`, `url`. Adapted example: `gh search code try_lock --language=rust --json path,sha,url`.
- **MCP**, code search and direct revision follow-ups only: `search_code` uses REST search with `query`, `fields`, `sort`, `order`, `page`, `perPage` (up to 100). Its README also lists `filename:`, `extension:`, `in:file`, `in:path`, `size:`. Follow with `get_file_contents`, `get_commit`, `list_commits`, `search_commits`, `list_branches`, `list_tags`. Other server toolsets and repository writes omitted. Do not transfer the web regex example into REST.
- **Dependency graph REST**, examples version `2026-03-10`, under `/repos/{owner}/{repo}/dependency-graph`: [submission](https://docs.github.com/en/rest/dependency-graph/dependency-submission) `POST /snapshots`, [review](https://docs.github.com/en/rest/dependency-graph/dependency-review) `GET /compare/{basehead}`, [SBOM](https://docs.github.com/en/rest/dependency-graph/sboms) `GET /sbom/generate-report` then `GET /sbom/fetch-report/{sbom_uuid}` (ready → temporary redirect to SPDX JSON). The synchronous `GET /sbom` carries a retirement date of 2026-11-13. Treat it as retired. These describe software packages and manifest or snapshot changes between revisions. They cannot resolve Rust calls.

## Analysis databases and architecture tools

### SciTools Understand

[Documentation hub](https://docs.scitools.com/index.html) · [Complete `und` index](https://docs.scitools.com/und/index.html) · [Graph catalog](https://docs.scitools.com/graphs/index.html) · [Python `Ent`](https://docs.scitools.com/python/api/understand.Ent.html)

Licensed desktop and headless analyzer. Entities are connected by typed references. File, class and architecture dependencies aggregate underlying sites. Agents can keep the exported table and drill into individual references through Python. The analysis reflects the last run and selected files.

**All `und` root commands**: `add`, `ai`, `analyze`, `annotate`, `arch`, `codecheck`, `create`, `export`, `import`, `license`, `list`, `metrics`, `process`, `projectinfo`, `purge`, `remove`, `report`, `settings`, `uperl`, `version`. `und help <command>` mirrors command pages. Graph subset in detail:

- [Create](https://docs.scitools.com/und/create.html) `-db`, `-languages`, `-local`, `-gitcommit`, `-refdb`, `-gitrepo`. A commit sets content provenance. [Add](https://docs.scitools.com/und/add.html) files separately, with `-watch` and `-subdir` for directories. [Analyze](https://docs.scitools.com/und/analyze.html) `-all` (default), `-changed`, `-files` including `@list`, `-accuracy`, `-errors`, `-warnings`, `-progress`, `-sarif`.
- [List](https://docs.scitools.com/und/list.html) `files` (`-tree`), `arches`, `roots`, `baselines`, `settings`. [Architecture](https://docs.scitools.com/und/arch.html) `arch -list`, `arch -generate <name>` with `-name`, `-options`, `-force`. `remove -arch` removes an instance.
- [Export](https://docs.scitools.com/und/export.html) defaults to settings XML. `-arch` exports architecture XML. `-dependencies [options] file|class|arch …` accepts CSV, matrix or Cytoscape output. Put the architecture name immediately after `arch`. `-mode` chooses `compile` or `link`. `-col`, `-format`, `-sort`, `-group` do not apply to Cytoscape. `-macros` and `-includes` take `-lang`. `-changes` takes `-cmpdb`, `-kinds`, `-columns` for comparison CSV. `-annotations` writes SARIF. Omitted: language-specific settings, non-graph job options and plugin APIs.

**UI and Python.** Right-click → `Graphical Views`. Rows explicitly naming Rust: `Butterfly`, `Called By`, `Calls`, `Calls & Called By`, `Data Flow In`, `Data Flow Out`, `Data Flow Out & Data Flow In`, `Imported By`, `Imports`, `Imports & Imported By`, `Object References`, `Required By`, `Requires`, `Requires & Required By`. Applicability varies by entity and plugin. `Ent.refs()` and `filerefs()` filter sites. `depends()` and `dependsby()` return dictionaries from another entity to reference lists. `draw()` takes graph, filename, options, variant, format and `save_legend`. None of these catalog labels establishes Cargo configuration or MIR fidelity.

### Lattix

[Licensed LDC suite](https://docs.lattix.com/lattix/commandLineTools/commandLineApplications.html) · [Update](https://docs.lattix.com/lattix/commandLineTools/Using_ldcupdate.html) · [Report](https://docs.lattix.com/lattix/commandLineTools/Using_ldcreport.html) · [Difference](https://docs.lattix.com/lattix/commandLineTools/Using_ldcdiff.html) · [Tagging and impact](https://docs.lattix.com/lattix/userGuide/Tagging_and_Impact_Analysis.html)

A dependency structure matrix groups individual elements into partitions. A changed partition can have direct users, transitive dependents and its own dependencies. Refresh the project from inputs before attributing impact. A tag provides a reusable seed set, such as the changes from a JAR update. The compiler and code paths actually used at runtime remain separate questions.

- Seven LDC executables: `ldcupdate`, `ldcreport`, `ldcdiff`, `ldcscript`, `ldcget`, `ldcpublish`, `ldclicense`. `ldcupdate` creates or refreshes projects with `-module:`, `-compound`, `-import`, `-merge`, `-allowexternals`, `-deltatags`, `-repartition`, `-loadpartitions`, `-generatedetailedreport`, `-deltaviolations`, `-save:` among its options. Module-specific importers, scripting, licensing and repository transfer options omitted.
- `ldcreport` selectors `-cycles`, `-largest_cycles`, `-member_cycles`, `-summary`, `-rules`, `-worklist`, `-violations`, `-flagged`, `-system_metrics`, `-architecture_metrics`, `-object_oriented_metrics`, `-public`, `-private`, `-unused`, `-impact`, `-uses`, `-external`, `-xmlExport` and user-defined reports. Limit via `-source:`, `-target:`, `-sourceAtomFilter:`, `-resultAtomFilter:`, `-closure`, `-showmembers`, `-filtername:`, `-reportview:`. `-impact` follows users and `-uses` follows dependencies.
- `ldcdiff` compares two project files. `-generatedetailedreport`, `-deltaviolations`, `-exportDeltaTags:` and `-subreports:` isolate changes. Shared reporting options include `-reportFile:` and `-report:` with `txt`, `excel97-2003`, `excel`, `excel2007`, `csv`, `sarif`, `xml`, `html`, `json`, `png`, `jpeg`, `none`. Availability depends on report type. SARIF is documented for impact and violations, including the `violations_with_lines` custom report.

### Structure101 for Java

[Suite](https://www.sonarsource.com/structure101/docs/java/studio6/Content/Welcome%20to%20Structure101.htm) · [Dependency graphs](https://www.sonarsource.com/structure101/docs/java/studio6/Content/graphs/dependency-graphs.htm) · [Slice](https://www.sonarsource.com/structure101/docs/java/studio6/Content/perspectives/slice.htm) · [Build launcher](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/installandrun.htm) · Studio 6 help dated 2023-07-11, historical

Studio shows classes, packages and their dependencies as a diagram or matrix. Slice by scope, level and tangle. Selecting an aggregate edge opens its code-level causes via dependency breakout. A package cycle can arise from grouping even when no individual classes form a cycle. Workspace links the visualization to source. A reviewer can test a proposed regrouping in Studio before touching code.

**Build** requires a BUILD license and Java 8+. The launcher example is `java -Xmx512m -jar structure101-java-build.jar structure101-build-config.xml`. Alternative paths use `-Djava.library.path` and `-licensedirectory`. [Operations](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/operations.htm) run in XML order against project inputs. [Recommended configuration](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/recommended-configuration.htm) shows `check-key-measures`, `check-spec`, `check-architecture`, `publish`, `report-summary` and a last-good snapshot baseline. Further operation examples: [report-key-measures](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-report-key-measures.htm), [report-spec](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-report-spec.htm), [report-architecture](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-report-architecture.htm), [report-actions](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-report-actions.htm), separately documented [check-actions](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-checkactions.htm).

[**`report-dependencies`**](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-reportdeps.htm) takes `local-project`, `output-file`, `type-filter` (example `references||calls`), `from-filter`, `to-filter`, `show-summary`. The summary reveals edge names and counts. Verify the export encoding before parsing: the introduction says XML, the argument table says CSV, and the example filename ends in `.tab`. Older v4/v5 operations and CI plugin settings omitted.

### NDepend

[MCP catalog](https://www.ndepend.com/docs/mcp-server) · [Pinned connector README](https://raw.githubusercontent.com/ndepend/NDepend.MCP.Server/4c1717ba2909292769042ab69007c77ed9155305/README.md) · [Dependency graph and paths](https://www.ndepend.com/docs/visual-studio-dependency-graph) · [CQLinq](https://www.ndepend.com/docs/query-code-with-csharp-linq)

MIT connector, proprietary NDepend API, evaluation or license, redistributable 2026.1.3+. This is a .NET solution graph. Initialize a session, reanalyze after changes or recompilation, and compare the analysis snapshot to its baseline. Callers, callees, usage paths and cycles can be rendered as diagrams. Stale session data can survive until refresh.

**All 14 MCP suffixes after `ndepend-`**: `initialize-from-solution` first, `run-analysis`, `run-analysis-build-report`, `search-code-metrics`, `list-dependencies` (SVG), `list-issues`, `get-issue-details-to-fix-it`, `list-all-rules-summary`, `list-rules-detailed`, `list-quality-gates-status`, `get-sources`, `diff-sources`, `gen-code-query-and-rule`, `run-code-query-or-rule`. The last can check compilation alone. General console switches, rule library and complete LINQ API omitted.

**UI/query.** In the matrix, right-click a cell → `Edit a code query that matches paths`. The example combines `t.DepthOfIsUsedBy(...)` and `t.DepthOfIsUsing(...)`, filters each depth to at most two, orders by both and exports the matched types to a graph. Preserve those bounds when reporting paths. A black cycle cell can be opened directly. This is a useful way to expose how a visualization was derived.

### Sonargraph

[Standalone manual](https://eclipse.hello2morrow.com/doc/standalone/content/index.html) · [Cycle breakup](https://eclipse.hello2morrow.com/doc/standalone/content/cycle_break_up.html) · [Build manual](https://eclipse.hello2morrow.com/doc/build/content/index.html) · [Command-line configuration](https://eclipse.hello2morrow.com/doc/build/content/integrating_with_shell.html) · version 27.8.1

**UI.** Right-click the background of the Cycle view → Cycle Breakup → `Compute`. Directed dependencies within a cycle receive a proposed removal order balancing edge weight and how many cycles an edge breaks. The `Breakup` table tracks effects on cyclicity and node count. Drag constraints to `Remove` or `Keep If Possible`, use `Remove Violations`, then recompute. A preferred edge may still be selected. Reviewers can treat the ordered list as a refactoring hypothesis.

**Build.** `java -cp <classpath> com.hello2morrow.sonargraph.build.client.SonargraphBuildRunner ./startup.xml` refreshes a configured system for reporting. Append `snapshotDirectory=../System.sonargraph` to override XML or `resendFailedUploads` for the separate retry task. License or activation required. Graph-relevant parameters `systemDirectory`, `languages`, `analyzerExecutionLevel` (`FULL`, `ADVANCED`, `BASIC`, `MINIMAL`), `compilerDefinitionPath`, `virtualModel`, `workspaceProfile`, `qualityModelFile`, `snapshotDirectory`, `snapshotFileName`, `baselineReportPath`, `reportDirectory`, `reportFileName`, `reportFormat` (XML, HTML or both), `reportType` (`standard` system/module metrics, `full` all levels), `splitByModule`. Check Architect license restrictions on snapshots and model settings. A substituted quality model can ignore project scripts, architecture files and analyzer settings.

`failSet` supports `failOnEmptyWorkspace`, `failOnIssues`, `include`, `exclude`, `issueType`, `severity`, `resolution`. Exit `0` success, `1` policy failure, `2` handled failure, `3` unexpected exception. The manual also lists Maven goals `create-report`, `dynamic-report`, `resend-failed-uploads`, `create-or-update-system` and Gradle tasks `sonargraphReport`, `sonargraphDynamicReport`, `resendFailedUploads`, `sonargraphCreateOrUpdateSystem`. Omitted: Ant, Jenkins, upload, licensing and runtime tuning options.

## History, reviews and contextual maps

### CodeScene

[Change coupling](https://codescene.io/docs/guides/technical/change-coupling.html) · [Rust language support](https://codescene.io/docs/usage/language-support.html) · [CLI](https://codescene.io/docs/cli/index.html) · [Hosted MCP](https://codescene.io/docs/ai-assistant/connect.html) · [Report library](https://codescene.io/docs/ai-assistant/reports.html)

Files or components acquire logical dependencies via same commit, same programmer in a time window, or shared ticket ID. Hover a label to highlight dependents. Red, blue and yellow indicate strengthening, weakening and stable coupling. Group by team, inspect `Sum of Couplings` or X-Ray a cluster. A bulk formatting commit is a plausible false lead. Agents can prioritize a second file to inspect, subject to the history window and last project analysis. Rust support includes `content_filter` for `test_code` within application files.

- **Hosted** `https://codescene.io/mcp` requires account access. `list_report_skills` discovers report prompts: `portfolio-overview`, `architectural-hotspots`, `refactoring-targets`, `key-person-risk`, `change-coupling`, `pull-request-safeguards`, `new-code-insights`, `contributor-spotlight`. Client example `/mcp__codescene__refactoring-targets`. These are prompt IDs.
- **Local** [CodeHealth server](https://codescene.io/docs/developer-tools/mcp/codescene-mcp-server.html), [README](https://raw.githubusercontent.com/codescene-oss/codehealth-mcp/e920dd603bd8d1c464293c399156ccb4949c0342/README.md), [tool usage notes](https://raw.githubusercontent.com/codescene-oss/codehealth-mcp/e920dd603bd8d1c464293c399156ccb4949c0342/AGENTS.md): `cs-mcp` checks local code and can fetch project results. Named MCP examples `login`, `switch_account`, `verify_installation`, `select_codescene_project`, `analyze_change_set`, `pre_commit_code_health_safeguard`, `code_health_review`, `code_health_score`, `code_health_refactoring_business_case`, `explain_code_health`, `explain_code_health_productivity`, `list_technical_debt_hotspots`, `list_technical_debt_goals`, `show_mcp_usage_overview`.
- **CLI overview**, under `cs`: `version`, `delta` (`--interactive --staged` or `--git-hook --staged`), `review`, `check`, `rules-config`, `check-rules`, `auth login` (`--no-browser`), `auth status`, `auth logout`, `auth list-accounts`. This is the documented overview and named server examples, not a live capability dump or full binary help.

### Greptile

[Index model](https://www.greptile.com/docs/how-greptile-works/graph-based-codebase-context.md) · [MCP tools and examples](https://www.greptile.com/docs/mcp/tools.md)

Greptile describes a stored repository graph of directories, files, classes, functions, variables and external calls. Edges cover containment, calls, imports, dependency and variable usage. The review process queries this graph. The public MCP surface exposes findings and documents, with no direct neighbor query in this catalog. With OAuth use `get_me` to select an organization. `list_repositories` supplies `name`, `remote`, `defaultBranch` and `remoteUrl` for self-hosted SCM.

**All 30 MCP names**, grouped by the manual:

- Account and PR: `get_me`, `list_repositories`, `get_repository`, `list_namespaces`, `list_pull_requests`, `get_merge_request`, `list_merge_request_comments`.
- Reviews: `list_code_reviews`, `get_code_review`, `create_code_review`, `list_findings`, `search_greptile_comments`.
- Rules, settings and organization: `list_custom_rules`, `get_custom_rule`, `create_custom_rule`, `update_custom_rule`, `delete_custom_rule`, `get_review_settings`, `update_review_settings`, `list_members`, `list_invitations`, `create_invitation`, `delete_invitation`.
- Knowledge and analytics: `list_knowledge_bases`, `list_knowledge_base_documents`, `get_knowledge_base_document`, `search_knowledge_base`, `list_analytics_filter_options`, `get_analytics_overview`, `list_analytics_findings`.

Use `namespaceId` to list paths, then read `index.md` or `docs/**.md`. Reads follow the current published section. `sectionVersions.docs` can be null when no synthesized documentation exists. `search_knowledge_base` accepts `query`, `limit` (default 10, max 50) without cursor or truncation flag. Do not interpret a short list as exhaustive or a document version as a commit. Graph refresh latency was not specified.

### Augment Context Engine

[Local and remote indexing](https://docs.augmentcode.com/context-services/mcp/overview.md) · [Auggie command reference](https://docs.augmentcode.com/cli/reference.md) · [Client quickstart](https://docs.augmentcode.com/context-services/mcp/quickstart-claude-code.md) · [SDK reference](https://docs.augmentcode.com/context-services/sdk/api-reference.md)

Credentialed, metered service. The vendor describes relationships across files, services and repositories. The published retrieval result is formatted context for an LLM. No public typed edge enumeration or guarantee of complete callers was found in these interfaces. Use it for an unfamiliar term, then inspect cited code. Local server mode indexes working files as they change. Remote mode tracks pushes to selected GitHub App repositories' default branches. A local process alone establishes no offline guarantee.

- **MCP:** Auggie 1.2.3+ per the CLI reference. `auggie --mcp` exposes `codebase-retrieval` over stdio. Default Git root or current directory outside a repo. `-w .` narrows the scope. `--mcp-auto-workspace` takes absolute `directory_path` on each search and reuses the workspace index. Combining it with `-w` prewarms one workspace. Workspace options include `--workspace-root`, `--add-workspace`, `--discover-workspaces[=depth]`, `--no-discover-workspaces`, `--wait-for-indexing`, `--allow-indexing`, `--augment-cache-dir`.
- **CLI** reference names under `auggie`: `command list`, `command <command-name>`, `command help`, `session list`, `session stats`, `model list`, `plugin marketplace add`, `install`, `remove`, `update`, `list`, `config`, `mcp add`, `mcp add-json`, `mcp list`, `mcp remove`, `cloud`, `auth login`, `auth logout`, `auth status`, `token print`, `token revoke`, `upgrade`. `mcp` manages client configuration. `--mcp` serves retrieval. Cloud children and unrelated session flags omitted.
- **SDK** `DirectContext` TypeScript methods plus differing Python spellings: `create`, `importFromFile` / `import_from_file`, `import` / `import_state`, `addToIndex` / `add_to_index`, `removeFromIndex` / `remove_from_index`, `clearIndex` / `clear_index`, `getIndexedPaths` / `get_indexed_paths`, `search`, `searchAndAsk` / `search_and_ask`, `waitForIndexing` / `wait_for_indexing`, `exportToFile` / `export_to_file`, `export`. `FileSystemContext`: `create`, `search`, `searchAndAsk` / `search_and_ask`, `close`. Inspect indexed paths and wait for completion before relying on a hit list.

### Cursor and Grok Build

[Semantic search, 2025-11-06](https://cursor.com/blog/semsearch) · [Indexing, 2026-01-27](https://cursor.com/blog/secure-codebase-indexing) · [Regex search, 2026-03-23](https://cursor.com/blog/fast-regex-search) · [Current Search help](https://docs.grok.com/build/agents-window/agent/tools/search)

The Cursor engineering posts describe two different indexes. A natural-language question like “where do we handle authentication?” returned code segments from asynchronous embeddings of syntactic chunks. A tree of file and directory hashes drove server synchronization. The first index could answer after 80% completion. When reusing a team's index, the service could answer earlier from content shared with the client while other changes synchronized. For regex, the local index mapped n-grams to candidate files, layering edits over a Git commit. These relationships help retrieve text. They do not identify a Rust call target.

The product pages now announce “Cursor is now Grok Build”. The successor's Search help explicitly describes local indexing without stored codebase embeddings for search. Agent uses `Instant Grep` automatically for specific symbols, with regex such as `import.*PaymentService` and word boundaries. `Explore` runs multiple searches and returns a summary. These are agent features, with no CLI or MCP names established by the page. Opening a hit can send content in a model request. A local search index does not imply local inference.

### CodeViz

[Pinned extension README](https://raw.githubusercontent.com/Autological-Inc/CodeViz-Public/7dcca530e4638600d84605821ede360f141a039a/README.md) · [Marketplace](https://marketplace.visualstudio.com/items?itemName=CodeViz.codeviz) · [Product model](https://www.codeviz.ai/)

VS Code 1.60+ and internet required. The extension advertises local static analysis and embeddings alongside LLM-generated maps from architecture elements to function calls. Natural-language questions focus a diagram. Click nodes and connections to open source, create a context prompt or export Mermaid and Draw.io. The vendor's general language claim does not establish Rust dispatch resolution.

**All listed palette commands** under `CodeViz:` are `Show Webview`, `Regenerate Architecture` (reloads the top-level view), `Check for Updates`, `Disable Auto Updates` (marked unstable), `Enable Auto Updates`. Distinguish diagram regeneration from extension update checks. No per-edge refresh contract or agent traversal API was identified.

### Swimm Explore

[Explore model](https://docs.swimm.io/explore-codebase/) · [IDE workflow](https://docs.swimm.io/explore-codebase/explain-codebase/)

The Swimm IDE plugin's `Analyze Repo` runs static analysis and discovers logical modules. Expand a module for files, components and its usage call tree. All documented module actions: `Explain` generates flow, complexity and business-rule explanations, `Overview` a short description, `Diagram` a code-coupled dependency diagram, `Code` the underlying file. A reviewer can edit and save the explanation as a Swimm doc. Use `Code` to check a generated assertion. The workflow specifies analysis completion, without a per-commit freshness promise or published traversal command.

### CodeSee Action

[v2 README](https://raw.githubusercontent.com/Codesee-io/codesee-action/v2/README.md) · [v2 manifest](https://raw.githubusercontent.com/Codesee-io/codesee-action/v2/action.yml) · historical integration only

`Codesee-io/codesee-action@v2` is a composite GitHub Action. The example schedules mapping on pushes to `main` and `pull_request_target` events `opened`, `synchronize`, `reopened`. Inputs `codesee-token`, `codesee-url`, `lang-setup` (`all`, `none` or a list from `node`, `python`, `jdk`, `rust`, `.net`). The manifest uses Rust stable with Cargo and rustc to inspect packages, and names `Detect Languages`, `Generate Map`, `Upload Map`, `Insights`. A successful trigger alone cannot certify a current map, especially with the example's `continue-on-error`. Public vendor map docs failed to resolve. Node and edge semantics, current service availability and map actions remain unverified. This is evidence of workflow design only.

## Three documentation walkthroughs

These are paper traces using vendor examples. The expected outputs below come from the manuals.

### 1. Find the owner of a match in an edited checkout

[Orbit CLI example](https://docs.gitlab.com/orbit/cli/) · [Server query example](https://docs.gitlab.com/orbit/queries/)

```sh
glab orbit workspace index .
glab orbit grep read_file
glab orbit context read_file
```

The sample grep output places the definition at `src/utils.py:1-2`, points the import in `src/main.py` back to it, and encloses the use on line 10 in `Method run:8-10`. The agent can open the enclosing method rather than every match. `context` asks for the definition and its surroundings. Stop at an edited-file warning before trusting an old enclosing definition.

For a separate server question, replace the project placeholder in `glab orbit query "MATCH (p:Project {full_path: '<my-group/my-project>'}) RETURN p.name, p.full_path LIMIT 1"`. Use `--response-format raw` for JSON. This locates the authorized project. It does not establish that `run` from the working tree has reached the default branch.

### 2. Distinguish callers from calls made inside a declaration

[Moderne CLI examples](https://docs.moderne.io/user-documentation/moderne-cli/cli-reference.md) · [Remote search completeness](https://docs.moderne.io/user-documentation/agent-tools/mcp/remote-server.md)

```sh
mod search . 'call:java.util.List.add -file:src/test' --output=plain
mod navigate symbols moderne://ALL/Default src/main/java/org/springframework/samples/petclinic/owner/OwnerController.java
mod navigate definition moderne://ALL/Default org.springframework.samples.petclinic.owner.OwnerController.processFindForm --references --depth 2
```

The first example finds calls to a resolved method in indexed local repositories. The second and third form a separate hosted example. Start with declarations in the Petclinic controller, select `processFindForm`, then follow its outgoing references and what those methods call. Retain the returned anchor to resolve the same dependencies later. To review removal of a method, search its incoming uses instead. For a remote MCP `codeSearch` review, `requireComplete: true` returns an error if more pages remain.

### 3. Make a matrix cell inspectable

[Understand analysis](https://docs.scitools.com/und/analyze.html) · [Dependency export examples](https://docs.scitools.com/und/export.html) · [Python reference](https://docs.scitools.com/python/api/understand.Ent.html)

```sh
und -db myProject.und analyze -changed
und export -dependencies class matrix output.csv myProject.und
und export -dependencies -col refs froments -sort to -format short file csv sites.csv myProject.und
```

Start with an existing populated project. The last example changes the output filename to preserve both files. The matrix summarizes class relationships. The file report retains reference and originating-entity columns. Those aggregations have different keys. Resolve the class in the database and inspect `depends()` on the source or `dependsby()` on the destination for reference objects before naming a responsible call. Use the same analysis and dependency mode throughout.

## Proposed Parseltongue experiments

The [v2.1.5 CLI](../../README.md#6-cli-reference) already exposes `inspect`, focused queries, SQL, provenance and truncation counts. It keeps CBM separate. The following are **proposals**, initially simulated on captured rows for the [blind first-use trial](candidates.md#which-experience-should-we-test-first). No new command is assumed to ship.

### 1. Attach a coverage decision to each section of `inspect`

Borrow Moderne's explicit completeness requirement, Lineai's lower bound and Orbit's stale marker. Given a proposed `--build` selection, return a small receipt per requested section: snapshot, selected units, completed units, missing producers, known matches, shown matches, first gap and next check. Distinguish a complete scan with a truncated display from a scan of only some units. A maintainer seeking all callers can require both coverage and delivery. A browsing agent can still open the first witness.

**Rust counterexample.** In [fixture 2](candidates.md#2-make-every-empty-answer-explain-itself), the audit build has a compiler call at line 48 even if default-only analyzer coverage misses the definition at line 72. A downstream workspace caller can also have a different package label from the definition.

**Reject if:** replay defaults → audit → defaults and reverse the order, fail one downstream target, then cap the display at one. Reject a claimed complete absence while a producer is missing, any lost positive compiler witness, any `prior-build` row called current, or a cap reported as an indexing failure. Repair the target and require the gap to disappear for that selection only.

### 2. Continue a path by site identity and recover its constituent evidence

Borrow JetBrains' subtree continuation and Structure101's dependency breakout. A proposed brief `inspect` response shows one caller group plus a continuation tied to snapshot, Cargo unit, resolved body, exact call site, direction and ordering. On expansion return the original sites with producer and spans. When identity evidence is missing, show candidates. Reject a cursor from another snapshot rather than silently reusing its offset.

**Rust counterexample.** [The `twice<T>` fixture](candidates.md#how-should-one-duckdb-graph-answer-at-several-scales) has eight calls and only two `u32` sites. A short name collapses substitutions. A line number can also collapse two calls on one line.

**Reject if:** page one site at a time and compare the union to the uncapped rows, checking for duplicates. Require lines 8 and 13 for `twice::<u32>` or a specific missing-substitution explanation. Include a same-line pair distinguished by column, repeat with tests disabled, then move a call before resuming. Reject any dropped site, leaked test harness, silent substitution guess or stale continuation.

### 3. Reopen a behavioral claim when its evidence changes

Borrow NDepend's source baseline and Lattix's changed-element seed. Proposed review record: selected build, caller site, body span and digest, success branch, external contract if supplied, discriminating test and its last observation. A body or contract change invalidates the associated conclusion even if the edge survives. Keep this as a local review experiment until it saves maintainer time.

**Rust counterexample.** [Retrying `write_all("ABCD")`](candidates.md#agent-4--can-i-retry-the-whole-write) after `TimedOut` can yield `ABCD` or `ABABCD` depending on whether the sink accepted a prefix. The caller graph and error variant can be identical. Likewise the [audit caller](candidates.md#what-can-the-graph-establish) reaches a body that discards the count.

**Reject if:** use a controlled writer that accepts zero bytes in one case and two bytes in another before timeout. Retry the whole payload and assert the resulting bytes separately. Change only the sink contract and replay the review. Reject a safe-retry conclusion from reachability, a prior receipt reused under the changed contract, or a claim of persisted audit data for the no-op body.

**Reject for v2.1.6:** a combined “impact confidence” score mixing co-change, generated summaries, textual references and compiler calls. A formatting commit can raise coupling while a feature switch removes the only call. Use history to order candidates. Keep build-specific witnesses and missing coverage independently visible.

## Second-pass corrections

| First-pass ambiguity | Primary check and consequence |
|---|---|
| Orbit query guide calls `query_graph` a tool | [Endpoint reference](https://docs.gitlab.com/orbit/agents/mcp/) distinguishes standalone `invoke_command` dispatch from the general GitLab toolset. |
| Precise hover implies precise references | [Sourcegraph selection rules](https://sourcegraph.com/docs/code-navigation.md) allow a separately selected search source. [GraphQL](https://sourcegraph.com/docs/api/graphql.md) also carries no stable integration guarantee. |
| GitHub web regex transfers to CLI, and all SBOM routes listed are current | [CLI manual](https://cli.github.com/manual/gh_search_code) identifies legacy search. [REST notice](https://docs.github.com/en/rest/dependency-graph/sboms) retires the single-request operation. |
| `--references` supplies incoming uses | [Moderne navigation](https://docs.moderne.io/user-documentation/moderne-cli/cli-reference.md) follows what the declaration refers to. Use `call:` or `findMethods` for callers. |
| CodeLogic tool names can be inferred from the old repository name | [Redirect](https://github.com/CodeLogicIncEngineering/codelogic-mcp-server) and [connector README](https://raw.githubusercontent.com/lineai-intelligence/lineai-mcp-server/8dc4b9351631699a18bde32eb1dca360d0854423/README.md) establish `lineai-` names and independent server compatibility. |
| NDepend README says 14 but the named bullets yield 13 | [Vendor table](https://www.ndepend.com/docs/mcp-server) includes `ndepend-diff-sources`. Check the installed server before assuming parity. |
| Structure101 help opens an empty shell | The [help manifest](https://www.sonarsource.com/structure101/docs/java/studio6/Data/HelpSystem.xml) led to dated topic pages. The [report format conflict](https://www.sonarsource.com/structure101/docs/java/studio6/Content/cli/headless-reportdeps.htm) remains unresolved. |
| Cursor indexing descriptions disagree on embeddings | [January's engineering post](https://cursor.com/blog/secure-codebase-indexing) describes a hosted semantic index. [Successor help](https://docs.grok.com/build/agents-window/agent/tools/search) explicitly excludes stored codebase embeddings for search. Keep the two generations separate. |

## Gaps and access failures

- **Cursor:** the [codebase-indexing route](https://cursor.com/docs/context/codebase-indexing) and [docs index](https://cursor.com/llms.txt) redirected to Grok documentation. The engineering posts recover prior retrieval behavior. No named traversal API or continuity of hosted semantic search was verified.
- **CodeSee:** [Explore your map](https://docs.codesee.io/docs/explore-your-map), the docs root and `www.codesee.io` failed DNS resolution. The action sources above are reachable. No current feature claim follows from the old workflow.
- **CodeLogic and CodeViz:** `docs.codelogic.com`, `codelogic.com`, `www.codelogic.com` and `docs.codeviz.ai` failed DNS. A guessed CodeLogic npm page returned 403. The project redirects, READMEs and Marketplace supplied narrower verifiable interfaces. No legacy CLI was confirmed.
- **Recovered routes:** `docs.codescene.com` failed DNS. A guessed CodeScene MCP README, SciTools' old support listing, `/docs/dependency-graph` at NDepend, GitLab's guessed `/user/project/repository/code_intelligence/`, JetBrains `/help/rustrover/mcp-server.html` and Structure101 `Data/Toc.xml` returned 404. The linked CodeScene, Understand, NDepend, Orbit, `/help/rust/` and Studio manuals were reachable. Version-specific deployment parity remains unknown.
- **Discovery limits:** Google and DuckDuckGo presented interstitials, Brave returned 429, Yahoo returned 500 and Bing results were noisy. GitHub repository search returned leads, including unrelated namesakes. Commit API requests hit rate limits. Public repository pages exposed revision IDs and the pinned raw READMEs were reachable. No search snippet or third-party fork was used as command evidence. Private catalogs, runtime help, gated API schemas, plan entitlements beyond the cited docs and live accuracy remain untested.

## Private repository access and graph coverage

These additional rolling references document repository access and graph navigation as of 2026-12-25.

### Symvanta

The [hosted service](https://symvanta.com/mcp) documents authenticated graph access. The [Claude plugin](https://github.com/Symvanta/claude-plugin#commands) lists twelve slash commands. Under `/symvanta:` they are `ask`, `blast`, `trace`, `route`, `status`, `architecture`, `scope`, `branch`, `working-tree`, `tests`, `recent`, `setup`.

The [plugin decision table](https://github.com/Symvanta/claude-plugin/blob/HEAD/skills/symvanta/SKILL.md) groups MCP operations under `init`, `ask_codebase`, `find_node`, `locate`, `find_http_route`, `relate`, `map`, `list_file_symbols`, `list_tests_for`, `diff_impact`, `adr`, `estimate_scope`, `source`, `history`, `library`, `ref`, `create_project`, `add_repository` and `list_installations`. Permissions vary. The documented `relate` kinds are `callers`, `blast_radius`, `dependencies`, `implementers`, `heritage`, `chain` and `path`. Its path search has a six-hop bound. A branch pin and a working-tree overlay select different inputs. Parseltongue would also need the Cargo build selection.

### DeepWiki and Devin

An adjacent documentation interface. The [public DeepWiki MCP](https://docs.devin.ai/work-with-devin/deepwiki-mcp) lists `read_wiki_structure`, `read_wiki_contents` and `ask_wiki_question` (legacy alias `ask_question`). [Authenticated Devin MCP](https://docs.devin.ai/work-with-devin/devin-mcp) also lists `list_wiki_repos` and supports authorized private repositories. Scope here is the repository documentation group. A grounded answer can suggest an entry point. Establish a compiler call edge separately.

### Kivgraph and snapshot identity

The [CLI reference](https://kivgraph.dev/docs/cli/) separates project setup, publishing and inspection. The [MCP reference](https://kivgraph.dev/docs/mcp-tools/) describes type-checked Rust edges. These are documented claims. In particular, test selection by path in `impact` can miss an inline Rust test module. A statement about “no tests” needs target coverage and an explicit definition of test membership.

| Interface | Documented names |
| --- | --- |
| CLI under `kivgraph`, project and publication | `help`, `init`, `index`, `serve`, `daemon` with `install`, `remove`, `status`, `ui`, `stop`, `profile` with `create`, `list`, `use`, `remove`, `toolchain status`, `toolchain install pyright`, `toolchain remove pyright` |
| CLI, inspection and diagnostics | `doctor` with `repositories`, `storage`, `graph`, `graph status`, `stats`, `logs`, `tool-stats`, `impact --base REF` with `--depth`, `--max-nodes`, `--limit`, `--allow-stale`, `--json` |
| CLI, maintenance and integration | `version`, `upgrade`, `clean`, `rollback`, `snapshot`, `update`, `configure`, each of `mcp`, `skill`, `hook` with `install`, `status`, `remove`, plus `instructions install`, `completion`, `rebuild`, `benchmark generate-graph` |
| MCP, before publication by default | `index_project`, `start_index_project`, `get_index_status` |
| MCP, additional tools after publication | `find_by_intent`, `find_symbol`, `get_symbol`, `get_source`, `get_file_outline`, `find_references`, `find_implementations`, `find_cross_repo_consumers`, `trace_dependencies`, `get_blast_radius`, `list_repositories`, `graph_status` |

A detailed single-profile `find_references` result supplies `file_path`, `start_line` and `publication` to reopen a callable with `get_source`. This addresses a race for agents. If another agent reindexes between questions, the follow-up still names the generation it means. Test Parseltongue by rebuilding between two reads and checking that a moved line cannot silently select another function.
