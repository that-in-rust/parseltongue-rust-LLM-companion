# Three Rust repairs with tool-call tracing

We selected these Rust-SWE-Bench cases from the public issue text before inspecting the held-out patches or running any agent. We sought a macro with conditional compilation, separate trait implementations that should agree, and method forwarding through a wrapper. This is a deliberately selected sample. The earlier three randomly selected issues and their scores remain in the journal. [Pinned dataset](https://huggingface.co/datasets/user2f86/rustbench/tree/25020a91c4bba218e4a143ff315d93beb328c78b)

| Benchmark instance | Base | Question an agent could investigate |
|---|---|---|
| dtolnay__async-trait-227 | 6050c94ca7be287be1657fcefd299165e39c7ef2 | Which generated parameter binding survives a feature gate in the expanded method? |
| bincode-org__bincode-217 | 882224363716621d4c9bbbbcc4bde8b4f7e1ba68 | Which serialization and deserialization implementations inherit Serde’s human-readable default? |
| tokio-rs__tracing-1619 | 7dda7f5e90a649aee36eaa51c11b59f62470d456 | When a layer is wrapped in a filter, which implementation receives the downcast request? |

Each case receives a fresh GNU grep, Codebase Memory MCP, and Codebase Memory MCP plus Parseltongue session. The combined agent must request a successful structural lookup, a real compiler index and a nonempty build-matched compiler lookup before it can edit, write or submit. The controller stores the evidence across turns. It supplies the full skill and SOP at onboarding, shortens subsequent copies to the SOP reference and leaves the complete guide available through the CLI. The same 50-turn, 30-minute and 100,000 cumulative-token limits and conservative prompt reservation apply to all three arms. The model receives the public problem statement with no hints specific to the reference fix.

The preflight builds the project with the same tools in a disposable checkout. For tracing we pass the public issue’s crate directory to the compiler CLI. CBM searches the entire repository in both graph arms. If the actual agent index reports zero discovered compiler targets, the run ends with that reason and the current patch is graded. A zero-target run counts in the denominator and is identified separately. Only independent held-out tests determine the repair score. The unchanged and documentation-only controls must fail and the reference fix must pass. The native test targets are `test` for async-trait and bincode and `layer_filters` for tracing-subscriber.

A per-attempt JSONL trace records model call starts, each dispatched tool and its arguments, tool completion and subprocess exit codes, elapsed time, newly satisfied evidence, token usage, the first edit or test after a lookup, and the final patch hash or budget cutoff. Edit bodies remain in the submitted diffs. The first edit or test is identifiable by its event order. Timings include shared-host contention.
