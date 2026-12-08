# Truthful dependency navigation at operating-system scale

Product critique, 4 December 2026. Assessed against Parseltongue [`338d4fc22`][revision].

Parseltongue is trying to give a systems programmer and a coding agent the same defensible answer to **“If I change this, what else do I need to read, and why?”** At 20 million lines, a useful answer might be six source locations, two paths explaining why they matter, and one callback whose target depends on the build. The value lies in how reliably the system picks those locations and explains what it could have missed.

Today there is a working Rust graph producer, a portable artifact, and three CLI commands an agent can use to interrogate it. A small real library demonstrates the evidence model. General Rust accuracy, interactive performance on a large graph, and navigation across OS build and language boundaries are open questions. The next product bet should be **change-impact navigation for one multi-crate Rust subsystem**, with one real kernel question to test whether the design generalizes.

## What we tried

### A multilingual graph service

The legacy v1.7.2 product offered Tree-sitter ingestion for 12 languages, CozoDB, 26 HTTP routes, a file watcher, and queries for callers, impact, clusters, centrality and token-budgeted context. A later branch audit found that symbolic target names and sentinel positions created phantom vertices in the implementation it examined. An accurate graph algorithm can amplify a bad binding. Carry forward the questions users could ask, then test the answers against source. [Legacy release][legacy] · [Branch audit][branch-audit]

### Search and guided reading

The retrieval experiments separated finding an entry point from explaining it. They explored fuzzy and lexical retrieval, anchoring a hit to a public interface, bounded neighborhoods, breadcrumbs, progressive disclosure, and a seven-event CPU-only retrieval protocol. Let cheap search find candidate starting points, then spend semantic work on the path the reader selects. A high search rank earns a click. A dependency edge needs evidence. [Retrieval design][retrieval]

### Public interfaces and architecture design

The research proposed workspace → crate → module → item → body views, with private implementation evidence behind public contracts. It also explored maintainer-published maps, architecture rules, before/after change maps, and separate graphs for current code and intended design whose difference an agent could work through.

Build the public projection over retained private facts. “This API returns `StorageError`” and “a private logger mentions `StorageError`” have different implications for downstream consumers. A reader should be able to expand a collapsed path and inspect the intermediate sites that justify it. [10M-line design][scale-design] · [Current, intended and delta designs][design-delta]

### Learned graph construction

The tiny-model research asked whether a small local model trained against Rust-tool-derived labels could help build the graph. In one narrow binding task on five held-out releases, the model added **zero accepted bindings at 47 sites** where stronger rules abstained. On fresh crates, 25 residual sites yielded **7 confirmed bindings, 1 unverified prediction and 17 abstentions**. The original and weight-edited models made the same acceptance decisions.

The broader training hypothesis remains open. Measure additional confirmed coverage on unseen crates at a fixed false-binding budget, against the same system with learning disabled. A model can suggest where to look even when the suggestion lacks the evidence needed for a proven edge. [Experiment record][learning]

### Span-first deterministic extraction

Earlier work measured syntax extraction, recovery on damaged source, and persistence on larger Rust projects. The current producer narrowed acceptance to one pinned crate whose output could be checked site by site. This made correctness falsifiable. The next challenge is retaining that discipline when a human can no longer enumerate an entire expected graph. [Parser experiments][parser] · [Producer acceptance procedure][sop]

## What is built and what the evidence supports

The mapper reads a pinned Rust workspace, extracts private and public items, handles supported macro expansions, and stores individual relationship sites. The vocabulary includes containment, calls, imports, type uses, implementations, re-exports, derives, reads, and macro generation and expansion. Rust handles extraction and call resolution, DuckDB supports relational analysis, and Turso publishes the snapshot. A separate loader produces a portable DuckDB file. The CLI reads it and returns JSON for fuzzy symbol search, outgoing calls and incoming callers up to ten hops. The stored graph expresses more relationships than the CLI exposes. [Producer rules][rules] · [Query implementation][query]

In `itoa`, `Buffer::format` has five recorded outgoing call sites. At byte 3322 the graph names `private::Sealed::write` and flags the missing links to its implementations. In reverse it reports zero recorded callers and marks `Buffer::format` as a public entry point. An agent investigating dead code gets a concrete reason to keep looking. An agent investigating dispatch gets the exact place where its evidence runs out. [Forward journey][callees] · [Reverse journey][callers]

| Evidence | What it establishes |
| --- | --- |
| Pinned `itoa` 1.0.18, declarations scope | **173 nodes and 686 edge rows** matched the frozen expected graph. Runs at 1, 4 and 16 workers produced identical rows. The portable copy preserved every row. One author checked the reference, and the workspace gate still skips a sysroot test. [Acceptance log][acceptance] |
| Five additional real Rust repositories | All five completed map → export → load → query. Resolved/recorded calls were `fnv` **4/7**, `scopeguard` **9/17**, `hex` **30/65** and `heck` **25/70**. `cfg-if` had **0/0**. These demonstrate portability and variation in resolution coverage. Measuring accuracy also requires checking chosen targets and finding sites the extractor missed. [Fixture measurements][fixtures] |
| Historical scale experiments | A syntax-only run parsed **1,008,899 Rust lines in 1.28 s** on one thread. An earlier persistence stage on rust-analyzer took **228 s**. The accepted full `itoa` run took **23.70 s** and peaked at **368 MB**, including reading 288 `core` source files. Each run measures different work. None supplies an end-to-end throughput estimate for a 20M-line semantic graph. [Parser benchmark][parser-bench] · [Persistence measurements][persistence] · [Full run][acceptance] |

## What a 10–20M-line OS demands

1. **Meaning across boundaries.** A mixed-language OS adds build-selected translation units, C, assembly, generated headers and bindings, linker-selected symbols, loadable modules and callback tables. Even within Rust, a trait declaration, a possible implementation and the implementation used in a particular execution are three distinct facts. Existing gaps already interrupt walks at trait members, plain field accesses and external definitions. The dataset's completeness marker is a constant `incomplete`. [Producer backlog][backlog]
2. **A bounded cost for a small question.** The current read-only adapter validates the dataset, reads **all nodes and all edges**, and sorts them before answering even a single-symbol query. Keep DuckDB and the response contract while trying storage-side lookups, access by source and target for traversal, and explicit bounds on high-fan-out queries. Use those measurements to decide whether a database change would help. [Query reader][reader]
3. **Freshness and believable omissions.** Changing a re-export can invalidate edges in files whose bytes are unchanged. A reader needs to know which snapshot a result describes, which build inputs were available, whether recomputation finished, and which relationships could escape the query. Publication provides a foundation. Incremental remapping, equivalence with a clean rebuild after real edits, and cancellation during a real run remain to be demonstrated. [Deferred work][backlog]

## Recommended milestones

| Order | Deliverable | Evidence for proceeding |
| --- | --- | --- |
| **1. Prove one maintainer job** | Pin a mid-size, multi-crate Rust workspace and pick a historical change to a public type or trait. Ask which contracts expose it, which implementations use it internally, and what to read first. Freeze independently checked relevant sites before tuning. Include a re-export, private helper, trait impl and plausible same-name false match. | Compare the same tasks using `rg` and rust-analyzer, then with Parseltongue available. Score correct decisions, wrong confident answers, missed sites, time to first verified location, and files opened. Keep `itoa` as the exact small regression suite. |
| **2. Make the useful view cheap** | Ship one command from checkout to queryable snapshot. Expose incoming type and trait relationships, a public-contract view, and expansion through private witness sites. Give responses a result budget, an omitted count or frontier, and a way to continue. | On successively larger real corpora, publish cold-build time, peak RAM, disk usage, and cold/warm p95 for search, one-hop lookup and bounded impact. Verify that a local lookup touches a bounded part of the index. Measure synthetic scale separately from semantic correctness. |
| **3. Make it trustworthy during edits** | Track which inputs justify each binding. Exercise a rename, a deleted re-export, a feature toggle, a generated-input change, and an interrupted rebuild while a reader is active. | After each edit, compare incremental output with a clean build. During interruption, a reader should get a coherent generation and be able to identify its age. Run the same corpus on the proposed Mac and Linux machines. |
| **4. Earn the OS claim one subsystem at a time** | Pick one pinned OS tree, architecture, configuration and subsystem. Import the observed build inputs. Trace across a dispatch or language boundary, repeat under a second configuration, and explain the difference. Then grow to the full 10–20M-line checkout. | Publish checkout size **and** active build coverage, per-language and per-relation accuracy samples, unresolved boundaries, query latency and update cost. A whole checkout indexed with one subsystem understood is a valuable, precisely scoped result. |

Of the existing roadmap proposals, pull **two-machine reproducibility** forward, use **codebase-memory for other-language discovery** with explicit provenance, and invest in **GPUI** when a human can inspect a concrete witness path faster visually. Graphify and the other reference tools already offer broad discovery and visualization. Parseltongue's strongest advantage would be helping someone decide whether a relationship is safe to rely on. [Roadmap under discussion][roadmap]

## Underexplored experiments

### A kernel callback as a design test

Ask “Under what conditions can directory iteration reach `ext4_readdir`?” In Linux v6.12, directory iteration invokes `file->f_op->iterate_shared`. Opening a file copies the operations from its inode. An ext4 directory inode selects `ext4_dir_operations`, whose `iterate_shared` member is `ext4_readdir`. The build includes the ext4 directory under `CONFIG_EXT4_FS`. A useful answer shows the call site, assignments, table entry and build condition. Reducing the answer to a direct call discards what the maintainer needs to understand. This one question tests build selection, field assignment, registration, indirect dispatch and source witnesses. [Invocation][linux-invocation] · [Open][linux-open] · [Inode][linux-inode] · [Operations table][linux-ops] · [Build selection][linux-build]

### Query-specific negative answers

For “who can call this?”, return the callers found and which mechanisms could hide another caller for this symbol. For “which public signatures expose this type?”, a different set of omissions matters. A maintainer may be able to finish the second investigation while the first remains open. This makes completeness useful before an entire graph is complete.

### The cheapest next piece of evidence

Have each gap identify an input that would settle it, such as generated bindings for a named build, a feature selection, or the declaration of a callback table. The agent can then decide whether obtaining it is worth the cost. Repeated requests also reveal which resolver work would unlock real tasks.

### Source, build and execution as separate observations

For one edge, show what source permits, what a particular linked image contains, and what a specific test or trace exercised. Preserve each observation's scope. Start with FFI, module registration or interrupt handlers. Later, apply the same approach to narrowly defined questions about allocation, panic paths, unsafe boundaries and lock acquisition.

### Deliberately plausible wrong answers

Change one condition in a known path. Redirect a feature-gated alias, replace a callback table, move an impl, or remove a generated input. Ask which answers must change, which must remain stable, and where the tool must now abstain. This catches a failure that graph-size dashboards miss entirely: a convincing path that still points to yesterday's implementation.

**First milestone.** Pick one public-interface change in a real Rust workspace where Parseltongue finds a dependent contract that a competent search-based investigation missed, shows the private or re-export path that explains it, and correctly declines a second plausible path. That would demonstrate why someone should reach for the tool before editing. The kernel callback then tests whether the same promise survives contact with an OS.

**Assessment method.** Graphify and codebase-memory were used for navigation. The implementation and historical records were checked at the assessed revision, and the Linux example was checked against tagged source. Performance and acceptance figures are recorded runs. No new acceptance run or OS benchmark was performed for this critique.

[revision]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/338d4fc22
[legacy]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/tree/v1.7.2
[branch-audit]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/157139939/docs/pre302/A-20260322082326-RECOMMENDATION-v301.md
[retrieval]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/history/research/devin-research/1793879701-parseltongue-as-grep-replacement-cpu-only-seven-event-retrieval-protocol-over-the-rust-graph.md
[scale-design]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/history/research/devin-research/1793853341-rust-interface-graph-for-10-million-loc-systems-programming-and-aggregation-level.md
[design-delta]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/history/research/devin-research/Deep-Insight-08.md
[learning]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/history/research/devin-research/backlog-ideas-01.md
[parser]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/history/research/devin-research/Deep-Insight-07.md
[sop]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/graph-producer/SOP-itoa-full-item-graph-acceptance.md
[rules]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/AGENTS.md
[query]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/crates/parseltongue-graph-query-commands/src/lib.rs
[callees]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/crates/parseltongue-graph-query-commands/tests/itoa-callees-journey-checks.rs#L274-L306
[callers]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/crates/parseltongue-graph-query-commands/tests/itoa-callers-journey-checks.rs#L372-L392
[acceptance]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/graph-producer/LOG-itoa-full-item-graph-progress.md#L1805-L1829
[fixtures]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/test-fixtures/README.md#L8-L22
[parser-bench]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/history/research/devin-research/Deep-Insight-07.md#L662-L675
[persistence]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/phase-20261111/TDD-phase-20261111-progress-checkpoints.md#L421-L439
[backlog]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/docs/graph-producer/BACKLOG-deferred-work-open-decisions.md
[reader]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/crates/parseltongue-graph-query-commands/src/duckdb-dataset-row-reader.rs#L57-L81
[roadmap]: https://github.com/that-in-rust/parseltongue-rust-LLM-companion/blob/338d4fc22/roadmap-2026/roadmap-20261203.md
[linux-invocation]: https://github.com/torvalds/linux/blob/v6.12/fs/readdir.c#L88-L109
[linux-open]: https://github.com/torvalds/linux/blob/v6.12/fs/open.c#L939
[linux-inode]: https://github.com/torvalds/linux/blob/v6.12/fs/ext4/inode.c#L4964
[linux-ops]: https://github.com/torvalds/linux/blob/v6.12/fs/ext4/dir.c#L680-L686
[linux-build]: https://github.com/torvalds/linux/blob/v6.12/fs/Makefile#L65
