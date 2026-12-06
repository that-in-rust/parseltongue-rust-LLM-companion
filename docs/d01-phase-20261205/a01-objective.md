# Objective: accurate navigation for Rust infrastructure engineers

Help someone maintaining a Rust infrastructure product navigate a ten-million-line codebase: start from a proposed change and find the contracts, implementations, and source locations that matter for the build they ship. Ten million lines is a design target, not a measured capability.

**Who this is for:** people who build infrastructure in Rust: query engines such as [Apache DataFusion](https://datafusion.apache.org/), storage engines, networking stacks, runtimes, and operating-system components. A coding agent can act on their behalf. The defining criterion is what they build, not their title, employer, or team size. CRUD and ordinary business applications are out of scope.

**Engineering constraint:** do not reimplement Rust semantics that `rustc` already computes. For a supported build, capture compiler facts during indexing and serve them without recompiling per query. Keep the source location, build configuration, and basis for each answer. Answers about unbuilt edits must be labelled separately; an unknown runtime target is not a missing static fact we should invent.

**Test of success:** can a systems programmer make a more accurate cross-crate change, or reach the same verified decision faster, than with Codebase Memory MCP or rust-analyzer plus source search? Compare on unseen changes. Measure missed dependencies and confidently wrong answers alongside time; measure scale separately.

