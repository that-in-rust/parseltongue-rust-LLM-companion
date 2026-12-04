# docs — reading order

Start with the root [README](../README.md). Then read by purpose:

```mermaid
flowchart LR
    ROOT[Root README.md] --> GP[docs/graph-producer/<br/>itoa producer + frozen oracle]
    ROOT --> QC[docs/query-cli/<br/>3 CLI commands + SOP + LOG]
    ROOT --> TF[test-fixtures/<br/>5 external Rust repos]
    ROOT --> RM[roadmap-2026/<br/>next-phase proposals]
    GP -.exports DuckDB read by.-> QC
    QC -.verified on.-> TF
```

| Folder | What it is | Start at |
|--------|------------|----------|
| [graph-producer/](graph-producer/) | **Current.** How the full item graph of pinned itoa is built and accepted: PRD, ARCH, SOP, SPEC, LOG, BACKLOG, MAP, and the frozen expected graph | [LOG — Where we are](graph-producer/LOG-itoa-full-item-graph-progress.md) |
| [query-cli/](query-cli/) | **Current.** The three read-only query commands for coding agents: PRD, ARCH, SOP, LOG, SPEC parts 1 to 5, frozen JSON Schema v1 | [ReadMe](query-cli/ReadMe.md) |
| [phase-20261111/](phase-20261111/) | **History, but two pin files are still read by code.** The earlier HLD phase | [README](phase-20261111/README.md) |
| [history/](history/) | **History.** Research notes and one-time audits that no code reads | [README](history/README.md) |

The 5-repo external fixture harness is in [test-fixtures/](../test-fixtures/README.md).
The plan for what comes next is in [roadmap-2026/](../roadmap-2026/).

The former repository-wide agent instructions are [archived under history](history/agent-instructions/AGENTS.md).
