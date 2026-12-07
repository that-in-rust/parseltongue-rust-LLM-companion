# Reference Catalog: Old Parseltongue `v1.7.2` + Top 20 CodeGraph & Agent-LSP Tools

Collected READMEs and `SKILL.md` / agent-instruction files so we can pick and choose the exact CLI commands, MCP tool names, and Skill structure for Phase 2 (`d02-phase-20261207`).

---

## 1. Collected Inventory (21 References · 35 Skill / Agent Files)

| # | Folder | Tool / Repo | Category | README | Skills / Agent Docs Collected |
|---:|---|---|---|---|---|
| 00 | [`00-parseltongue-v1.7.2/`](00-parseltongue-v1.7.2/) | **Parseltongue `v1.7.2`** *(our legacy baseline)* | 26-endpoint CozoDB graph API | [README](00-parseltongue-v1.7.2/README.md) | Embedded 6-step Agent System Prompt |
| 01 | [`01-codebase-memory-mcp/`](01-codebase-memory-mcp/) | **DeusData/codebase-memory-mcp** | Tree-sitter + C-LSP graph MCP + CLI | [README](01-codebase-memory-mcp/README.md) | Built-in `install` prompt injection |
| 02 | [`02-graphify/`](02-graphify/) | **safishamsi/graphify** | AST + community-clustered knowledge graph | [README](02-graphify/README.md) | 2 (`skill.md`, `skill-agents.md`) |
| 03 | [`03-code-review-graph/`](03-code-review-graph/) | **tirth8205/code-review-graph** | Blast-radius PR review graph MCP | [README](03-code-review-graph/README.md) | 6 (`build-graph`, `explore-codebase`, `refactor-safely`, `review-pr`, `debug-issue`, main) |
| 04 | [`04-understand-anything/`](04-understand-anything/) | **Lum1104/Understand-Anything** | Codebase onboarding & diff graph plugin | [README](04-understand-anything/README.md) | 4 (`understand`, `explain`, `diff`, `onboard`) |
| 05 | [`05-codegraph/`](05-codegraph/) | **colbymchenry/codegraph** | Local semantic code graph | [README](05-codegraph/README.md) | 1 (`agent-eval/SKILL.md`) |
| 06 | [`06-gitnexus/`](06-gitnexus/) | **abhigyanpatwari/GitNexus** *(★49K)* | Zero-server code knowledge graph + CLI + MCP | [README](06-gitnexus/README.md) | 6 (`cli`, `debugging`, `exploring`, `guide`, `impact-analysis`, `lfg`) |
| 07 | [`07-serena/`](07-serena/) | **oraios/serena** *(★31.9K)* | LSP-backed "IDE for your agent" MCP | [README](07-serena/README.md) | 2 (`AGENTS.md`, `CLAUDE.md`) |
| 08 | [`08-codegraphcontext/`](08-codegraphcontext/) | **CodeGraphContext/CodeGraphContext** *(★4.5K)* | Graph DB + CLI + MCP | [README](08-codegraphcontext/README.md) | 1 (`.cursor/skills/codegraphcontext/SKILL.md`) |
| 09 | [`09-code-graph-rag/`](09-code-graph-rag/) | **vitali87/code-graph-rag** | Tree-sitter + Memgraph RAG + MCP | [README](09-code-graph-rag/README.md) | 3 (`code-review/SKILL.md`, `AGENTS.md`, `CLAUDE.md`) |
| 10 | [`10-codanna/`](10-codanna/) | **bartolli/codanna** | Rust-native semantic code intelligence + MCP | [README](10-codanna/README.md) | — |
| 11 | [`11-ast-grep/`](11-ast-grep/) | **ast-grep/ast-grep** *(★16.9K)* | Rust structural AST search/rewrite CLI | [README](11-ast-grep/README.md) | — |
| 12 | [`12-mcp-language-server/`](12-mcp-language-server/) | **isaacphi/mcp-language-server** | Direct LSP-to-MCP bridge | [README](12-mcp-language-server/README.md) | — |
| 13 | [`13-sourcegraph-scip/`](13-sourcegraph-scip/) | **sourcegraph/scip** | Compiler-accurate SCIP index protocol & CLI | [README](13-sourcegraph-scip/README.md) | — |
| 14 | [`14-claude-context/`](14-claude-context/) | **zilliztech/claude-context** *(★12.8K)* | Hybrid AST + vector search MCP | [README](14-claude-context/README.md) | 2 (`AGENTS.md`, `CLAUDE.md`) |
| 15 | [`15-probe/`](15-probe/) | **probelabs/probe** | Rust tree-sitter code search CLI/MCP | [README](15-probe/README.md) | — |
| 16 | [`16-chunkhound/`](16-chunkhound/) | **chunkhound/chunkhound** | Local-first semantic + regex MCP | [README](16-chunkhound/README.md) | 2 (`AGENTS.md`, `CLAUDE.md`) |
| 17 | [`17-cased-kit/`](17-cased-kit/) | **cased/kit** | Codebase mapping & symbol graph toolkit | [README](17-cased-kit/README.md) | — |
| 18 | [`18-repomix/`](18-repomix/) | **yamadashy/repomix** *(★29.7K)* | Tree-sitter compressed codebase packer CLI/MCP | [README](18-repomix/README.md) | 6 (`clawhub`, `agent-carnet`, `contextual-commit`, `AGENTS.md`) |
| 19 | [`19-code-index-mcp/`](19-code-index-mcp/) | **johnhuang316/code-index-mcp** | Lightweight code indexing MCP | [README](19-code-index-mcp/README.md) | — |
| 20 | [`20-aider/`](20-aider/) | **Aider-AI/aider** *(★50.4K)* | Tree-sitter PageRank repo-map pioneer | [README](20-aider/README.md) | — |

---

## 2. Pick-and-Choose CLI Command Menu for Parseltongue Phase 2

Comparing **old Parseltongue `v1.7.2`** (26 endpoints), the **Top 20 consensus**, and **Parseltongue `v1.9.0`** today:

| Command Family | Old Parseltongue `v1.7.2` | Top-20 Consensus (GitNexus / CBM / Serena / CGC) | Parseltongue `v1.9.0` Today | Candidate for Phase 2? |
|---|---|---|---|---|
| **1. Orient / Stats / Coverage** | `statistics-overview`, `folder-structure-tree`, `ingestion-coverage` | `index_status`, `get_architecture`, `get_graph_schema` | *(printed only on `index`)* | **HIGH:** `parseltongue stats` / `coverage` (crate/target coverage + `evidence_source` breakdown) |
| **2. Search / Symbol Read** | `search-fuzzy`, `entities-list-all`, `entity-detail-view` | `search_graph`, `find_symbol`, `get_code_snippet` | `search` | **HIGH:** `parseltongue show --entity <KEY>` (exact source slice via stored byte range!) |
| **3. Call Graph / Path Trace** | `forward-callees`, `reverse-callers` | `trace_path`, `callees`, `callers`, `trace(A -> B)` | `callees`, `callers` | **MEDIUM:** `parseltongue trace --from <A> --to <B>` (shortest compiler-proven call path) |
| **4. Blast Radius / Impact** | `blast-radius-impact-analysis?hops=N` | `impact` (GitNexus), `context` | `impact` *(1-hop)* | **HIGH:** Upgrade `impact` with `--hops N` + grouped L1/L2 summary + clean suffix lookup |
| **5. Diff / PR Review** | *(none)* | `detect_changes` (GitNexus / CBM), `review-pr` | *(none)* | **VERY HIGH:** `parseltongue pr-diff --base <DB1> --head <DB2>` (new live guards, unwinds, `?`, callers broken) |
| **6. Graph Analytics** | `cycles`, `hotspots`, `scc`, `kcore`, `pagerank`, `leiden`, `sqale`, `ck-metrics` | `communities`, `god_nodes`, `cycles` (Graphify / CBM) | *(none)* | **SELECTIVE:** Keep only high-signal ones on compiler graph (`hotspots`, `cycles`) — skip noisy vanity metrics (`sqale`, `entropy`) |
| **7. Token-Budget Context** | `smart-context-token-budget?focus=K&tokens=N` | `get_context` / `repomix` | *(none)* | **MEDIUM:** `parseltongue context --entity <K> --tokens N` (compiler-exact callers + callees + L2 risks within budget) |
| **8. Level 2 Rust Control Flow *(OUR UNIQUE MOAT)*** | *(none)* | **0 of 20 tools have this** | `implicit-try`, `live-guards`, `unwind-cleanup`, `vtable-unsize` | **KEEP & DEEPEN:** Add `--entity` / `--file` filters + `.await` guard distinction + `broken-overlay` |

---

## 3. Key Skill-Design Patterns Observed Across the Top 20

1. **Task-scoped Skills beat one giant reference wall** (`GitNexus` & `code-review-graph`): Instead of dumping 26 commands into one prompt, split into 3–4 tight workflow skills triggered by user intent — e.g. `parseltongue-impact` (*"Is it safe to change X?"*), `parseltongue-review` (*"Review this Rust PR for hidden `?`, `Drop`, unwind, and lock-guard bugs"*), and `parseltongue-explore` (*"Trace how X reaches Y across crates"*).
2. **Explicit "Gate before Edit" rule** (`GitNexus impact-analysis`): Instruct the agent that impact analysis is a required gate before non-trivial edits, and teach it to inspect `evidence_source` / freshness before trusting any edge.
3. **CLI + thin MCP dual surface** (`CodeGraphContext`, `GitNexus`, `codebase-memory-mcp`): Every breakout tool offers both a zero-server CLI (for scripts/CI/bash agents) and a thin stdio MCP mode over the exact same indexed DB (for Claude Code / Cursor / Codex auto-discovery).
