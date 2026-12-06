# Objective: accurate navigation for Rust systems programmers

Help someone maintaining a Rust infrastructure product navigate a ten-million-line codebase: start from a proposed change and find the contracts, implementations, and source locations that matter for the build they ship. Ten million lines is a design target, not a measured capability.

**Who this is for:** Rust systems programmers only: people who build or maintain query engines such as [Apache DataFusion](https://datafusion.apache.org/), storage engines, networking stacks, runtimes, or operating-system components. A coding agent can act on their behalf. The distinction is the work, not the employer: changing how a database engine releases memory is in scope; writing a Rust CRUD application that uses the database is not. Ordinary business application development is out of scope.

**Engineering constraint:** do not reimplement Rust semantics that `rustc` already computes. For a supported build, capture compiler facts during indexing and serve them without recompiling per query. Keep the source location, build configuration, and basis for each answer. Answers about unbuilt edits must be labelled separately; an unknown runtime target is not a missing static fact we should invent.

**Test of success:** can a systems programmer make a more accurate cross-crate change, or reach the same verified decision faster, than with Codebase Memory MCP or rust-analyzer plus source search? Compare on unseen changes. Measure missed dependencies and confidently wrong answers alongside time; measure scale separately.

