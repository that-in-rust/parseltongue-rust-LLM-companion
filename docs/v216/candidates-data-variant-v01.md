# Parseltongue visions, rated for Rust systems programming (v01)

Each row is one possible vision for Parseltongue. Several overlap, and the last two are included as contrasts.

**These scores are our judgment in the style of Shreyas Doshi. He did not rate them, and they are not measurements.** The score answers one question: how valuable would this be to someone writing or reviewing Rust systems code, such as drivers, storage, runtimes and `no_std` firmware?

- **Value** is out of 100. It ignores build cost, so read it alongside the last column.
- **LNO** is Doshi's effort label. **L** (leverage) deserves our best work, **N** (neutral) deserves a solid job, and **O** (overhead) deserves as little as possible.
- **Today** describes v2.1.5.

| # | Vision | Two-line description | Value | LNO | Why this score | Today |
|---:|---|---|---:|:---:|---|---|
| 1 | **Order checker** | Shows what must happen before what, on every path.<br>Example: no path replies "saved" before `sync_all`. | 93 | L | Rust's types rarely enforce this order, and a mistake can lose data. | No. Branch order is not stored. |
| 2 | **Ownership after failure** | Shows who still holds a buffer, lock or request after an error, timeout or cancellation.<br>Example: a future is dropped while a device can still write to its buffer. | 91 | L | The borrow checker cannot see what a device or the kernel still holds. | Partly. Lists `?` exits and drops, but does not connect them. |
| 3 | **Why does this line run?** | Follows conditions and values back from a write or call.<br>Example: an old reply marks a new request as done. | 89 | L | [Tokio #8331](https://github.com/tokio-rs/tokio/pull/8331) and [Servo #42481](https://github.com/servo/servo/pull/42481) both fixed stale-event bugs of this kind. | No. Conditions and values are not stored. |
| 4 | **Architecture rules at every zoom** | You declare rules for crates, modules, functions and steps.<br>Parseltongue checks each build and shows the line that breaks a rule. | 87 | L | It gives rows 1, 2 and 5 one home. Crate and module rules alone would score about 60, because similar tools exist. | Partly. Direct-call rules work through hand-written SQL. |
| 5 | **Unsafe boundary map** | Shows which safe functions reach `unsafe` code, FFI or device registers.<br>Lists the promise each caller must keep. | 86 | L | Reviewers must check these promises by hand, and systems code has many of them. | No. `unsafe` blocks are not recorded. |
| 6 | **Change reviewer** | Compares the code before and after an edit.<br>Reports which promise changed, and says "unknown" when evidence is missing. | 84 | L | In our fixture, tests still passed after the audit call was deleted. | Partly. You compare two indexes yourself. |
| 7 | **Build truth map** | Shows what code exists for each feature, target and build role.<br>Example: the `simulate` build silently skips the register write. | 82 | L | `no_std` and driver code changes heavily between builds, so other answers depend on this one. | Partly. Tracks features and Cargo targets, but has no target-triple option. |
| 8 | **Lock, drop and panic map** | Shows what runs while a lock is held, plus hidden drops and panic exits.<br>Example: a slow call made while holding a mutex. | 79 | L | Hidden work causes stalls and deadlocks, and the compiler already knows where drops happen. | Mostly. `hazards` covers it one call deep. |
| 9 | **Planned versus observed** | Matches a test run or trace to the exact binary and code path.<br>Shows which possible paths have never run. | 74 | N | It covers what static analysis cannot know, but matching runs to binaries is hard. | No. |
| 10 | **Smallest useful test** | Suggests one input or event order that separates two explanations.<br>Example: hold an old event through 256 updates. | 73 | N | It turns an analysis into proof, but depends on row 3. | No. |
| 11 | **Memory and capacity map** | Shows what keeps memory alive and what happens when a queue is full.<br>Example: an 8-byte view keeps a 4 MiB frame alive. | 71 | N | It matters for bounded-memory systems, but exact sizes need runtime evidence. | No. |
| 12 | **Trait and generic resolver** | Shows which concrete code runs behind a trait, generic or macro.<br>Example: which driver a `dyn Device` call can reach. | 70 | N | It makes the other answers more complete, but rarely settles a decision alone. | Partly. Lists impls and vtable sites. |
| 13 | **Rust LSP for agents** | Gives agents fast lookups for callers, callees, types and references.<br>Each answer says which build and tool it came from. | 67 | N | Every other row needs it, but lookup alone is hard to tell apart from other tools. | Yes. This is the product now. |
| 14 | **Visual zoom map** | Opens a clickable map from workspace to crate, function and line.<br>Uses the same facts as the CLI. | 55 | N | It helps people learn a codebase, but a picture does not catch a bug. | No. |
| 15 | **Code graph for every language** | Extends Parseltongue beyond Rust.<br>Competes on search and general code maps. | 15 | O | It gives up the Rust compiler advantage, and Codebase Memory already does this. | No. |
| 16 | **New verified language** | Builds Wandlore's language and compiler inside Parseltongue.<br>Programmers rewrite code to get stronger guarantees. | 10 | O | The idea may be valuable, but it does not help existing Rust code. | No. |

## What the table suggests

Use **row 4 as the product** and **row 1 as the first rule that proves it**. Rows 7 and 13 are the foundation.

Rows 1 to 3 all need the same missing data: branch order, conditions and the values that flow through them. Collecting it once would serve all three.

## What could change these scores

- **Rows 1 to 3 fall** if agents with ordinary source access find these bugs just as reliably.
- **Row 4 falls** if maintainers will not write or approve rules, even with a generated draft.
- **Row 5 is the least researched.** It comes from general Rust systems practice, not from a trial in our reports.

Supporting evidence is in [candidates.md](candidates.md).
