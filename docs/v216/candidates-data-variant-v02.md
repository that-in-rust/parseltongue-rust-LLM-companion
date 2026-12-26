# Parseltongue end to end, for Rust systems programming (v02)

[v01](candidates-data-variant-v01.md) listed 16 visions as if they were 16 products. They are steps in one job: **changing a Rust system without breaking a promise it already makes.** This version walks through that job once, then rates each vision at the step where it helps.

**What is real:** "Today" means v2.1.5. Every screen marked *mockup* is a proposal. The scores are our judgment in the style of Shreyas Doshi. He did not rate them, and they are not measurements.

## The whole job on one page

```mermaid
flowchart LR
    M["1 Map<br/>What is here?"] --> P["2 Promise<br/>What must stay true?"]
    P --> E["3 Edit<br/>What does this touch?"]
    E --> C["4 Check<br/>Which path breaks it?"]
    C -->|"a path breaks it"| E
    C --> R["5 Review<br/>Can someone else decide?"]
    R --> O["6 Run<br/>What really happened?"]
    O --> L["7 Learn<br/>Never again"]
    L -->|"new promise"| P
```

One promise goes through all seven steps. If a step loses it, the next person has to work it out again.

Three parties share the work:

| Who | Does what |
|---|---|
| **Programmer or reviewer** | Decides which promises matter and whether to accept the change |
| **AI agent** | Edits code, runs Parseltongue and explains the answer |
| **Parseltongue** | Answers fixed questions from compiler facts, and says "unknown" when it has none |

## One change, start to finish

A broker stores orders. A customer sends order 42. The promise is: **reply "saved" only after the order is on disk.** An agent is asked to make writes faster, and adds this:

```rust
log.write_all(order)?;
if !fast {
    log.sync_all()?;
}
reply(client, "saved")
```

This is a small teaching example. In a real broker, the write and the reply may be several functions or crates apart, and that is where a tool could help.

| Step | The person asks | What Parseltongue should answer | Today |
|---|---|---|---|
| **1. Map** | Where does "saved" get sent? | The callers of `reply`, grouped by crate, module and function | Callers yes, grouped map no |
| **2. Promise** | What must stay true? | A draft rule for a person to approve: `sync_all` before `reply` | No |
| **3. Edit** | What does this change touch? | Callers and error exits of the changed function, in each build | Partly, with several queries |
| **4. Check** | Which path breaks the promise? | When `fast` is true, `reply` runs without `sync_all` | No. Both versions list the same calls |
| **5. Review** | Can I approve this without asking the author? | One card with the broken path, what is unknown and who acts next | No |
| **6. Run** | Did the disk really keep it? | Only what a recorded run showed, matched to that exact binary | No |
| **7. Learn** | How do we stop this returning? | The approved rule, checked on every later change | No |

The reviewer would get a card like this:

```text
MOCKUP
Promise      "saved" only after sync_all, for the same order
Result       BROKEN on 1 path
Path         write_all -> fast is true -> reply
Checked      1 of 2 places that send "saved"
Not checked  retry_reply: called through a trait we could not resolve
Applies to   this commit, default features, x86_64 Linux
Unknown      whether the disk keeps data after sync_all returns
Next         author: remove the fast path, or ask the owner to change the promise
```

### Three ways a simple check gets fooled

| What goes wrong | Example | What the check must do |
|---|---|---|
| **Wrong order** | `sync_all` ran for order 41, then order 42 got "saved" | Follow the same order from write to reply, or say "unknown" |
| **Another way out** | The normal path is correct, but a retry helper also sends "saved" | List every place that sends "saved", then check each one |
| **Nothing was checked** | The check timed out or skipped a crate, so it found 0 problems | Say "not checked". Never show it as a pass |

So each promise needs one of four answers: **holds in the code checked, broken, unknown or not checked.** Each answer belongs to one commit and one build. If either changes, the check runs again.

The agent may propose a promise, but only a person can approve or change it. Otherwise the agent could pass by weakening the rule.

**Some things need a real run.** Writing the order, sending the reply and the client receiving it are three separate facts, and source code proves none of them happened. A server that never replies also satisfies "never reply early". That gap is listed below as "Can it still make progress?".

## The visions, rated by step

Value is out of 100 and ignores build cost. **L** (leverage) deserves our best work, **N** (neutral) a solid job, and **O** (overhead) as little as possible.

| Step | Vision | Two-line description | Value | v01 | LNO | Status |
|---|---|---|---:|---:|:---:|---|
| 1 Map | **Architecture at every zoom** | Shows the system from workspace to crate, function and single step.<br>You approve rules at any level, and each build is checked against them. | 87 | 87 | L | Partly. Direct-call rules work through hand-written SQL |
| 1 Map | **Build truth map** | Shows what code exists for each feature, target and build role.<br>Example: the `simulate` build skips the register write. | 82 | 82 | L | Partly. No target-triple option |
| 1 Map | **Trait and generic resolver** | Shows which concrete code runs behind a trait, generic or macro.<br>Example: which driver a `dyn Device` call can reach. | 70 | 70 | N | Partly |
| 1 Map | **Rust LSP for agents** | Gives agents fast lookups for callers, types and references.<br>Each answer says which build and tool it came from. | 67 | 67 | N | Yes. This is the product now |
| 1 Map | **Visual zoom map** | Opens a clickable map from workspace down to a line.<br>Uses the same facts as the CLI. | 55 | 55 | N | No |
| 2 Promise | **Unsafe boundary map** | Shows which safe code reaches `unsafe`, FFI or registers.<br>Lists the promise each caller must keep. | 86 | 86 | L | No. `unsafe` blocks are not recorded |
| 2 Promise | **Machine facts** | Records what the hardware requires of a buffer or address.<br>Example: a valid Rust slice sits in flash, which the device cannot read. | 72 | new | N | No. A person must supply the facts |
| 3 Edit | **Do two safe edits break together?** | Checks the combined result of edits that each pass alone.<br>Example: a smaller buffer pool plus a larger batch stops the worker. | 78 | new | N | No |
| 4 Check | **Ownership after failure** | Shows who still holds a buffer, lock or permit after an error or timeout.<br>Example: closing a file fails and can be retried, but the code logs the error and drops the writer. | 94 | 91 | L | Partly. Lists `?` exits and drops, but does not connect them |
| 4 Check | **Order checker** | Shows what must happen before what, on every path.<br>Example: no path replies "saved" before `sync_all` for the same order. | 90 | 93 | L | No. Branch order is not stored |
| 4 Check | **Why does this line run?** | Follows conditions and values back from a write or call.<br>Example: an old reply marks a new request as done. | 89 | 89 | L | No. Conditions and values are not stored |
| 4 Check | **Can it still make progress?** | Finds the code that frees a buffer or permit, and asks if it can run when none are left.<br>Example: "if the pool is empty, return" sits above the only code that refills it. | 85 | new | L | No |
| 4 Check | **Lock, drop and panic map** | Shows what runs while a lock is held, plus hidden drops and panic exits.<br>Example: a slow call made while holding a mutex. | 79 | 79 | L | Mostly. `hazards` looks one call deep |
| 4 Check | **Memory and capacity map** | Shows what keeps memory alive.<br>Example: an 8-byte view keeps a 4 MiB frame alive. | 68 | 71 | N | No |
| 5 Review | **Change reviewer** | Compares the code before and after an edit.<br>Shows the first broken path, and which earlier answers still hold. | 91 | 84 | L | Partly. You compare two indexes yourself |
| 5 Review | **Handoff card** | Lets a new person or agent continue without the old chat.<br>States what is known, what is missing and who acts next. | 80 | new | L | No |
| 5 Review | **Smallest useful test** | Suggests one input or event order that separates two explanations.<br>Example: hold an old event through 256 updates. | 73 | 73 | N | No |
| 6 Run | **Planned versus observed** | Matches a test run or trace to the exact binary and code path.<br>Shows which possible paths have never run. | 74 | 74 | N | No |
| 6 Run | **Hidden cost map** | Points at tracing, thread handoffs and queued data on a hot path.<br>A measurement on the real machine decides whether they matter. | 62 | new | N | No |
| 7 Learn | **Incident becomes a rule** | Turns a fixed bug into a promise that every later change is checked against.<br>Example: "cleanup is done" needs proof that the file was deleted. | 81 | new | L | No |
| None | **Code graph for every language** | Extends Parseltongue beyond Rust.<br>Competes on general code maps. | 15 | 15 | O | No |
| None | **New verified language** | Builds Wandlore's language inside Parseltongue.<br>Programmers rewrite code to get stronger guarantees. | 10 | 10 | O | No |

### What each vision needs

| Needs | Visions |
|---|---|
| **Mostly facts we store today** | Rust LSP for agents, architecture rules for direct calls, visual zoom map, lock map, a first change report |
| **New facts from the compiler** | Order checker, ownership after failure, why does this line run, can it still make progress, unsafe boundary map |
| **Facts a person must supply** | The promises themselves, machine facts, the shared limit in "Do two safe edits break together?" |
| **Evidence from a real run** | Planned versus observed, hidden cost map |

### Why some scores moved

- **Change reviewer, 84 to 91.** Wandlore's own plan starts with a read-only report on real Rust changes (LR-0008). It is also the one screen where the other checks become a decision.
- **Ownership after failure, 91 to 94.** It applies widely. The Wandlore census found types named like guards, permits and tickets in 90 of 103 Rust code graphs (LR-0015).
- **Order checker, 93 to 90.** The same census found `sync_all` or `fsync` calls in only 13 of 103. The disk example is serious but narrow, so the checker must handle any "A before B" rule.
- **Memory and capacity map, 71 to 68.** Its "what if the queue is full?" half moved to "Can it still make progress?".

The census matched names, not resolved types, so treat those counts as rough.

## What to build, in order

| Order | Build | What it proves | Needs |
|---:|---|---|---|
| 1 | **A before-and-after report** for one Rust change | Whether a reviewer decides better with it | Mostly facts we already store |
| 2 | **One rule, "A before B"**, inside that report | That we can find the broken path | Branch order from the compiler |
| 3 | **Who still holds it, and can it be freed?** | The same method works for buffers, locks and permits | Build 2, plus drops and releases joined to paths |
| 4 | **Saved rules** that run on every change | The promise survives after its author leaves | Builds 1 and 2 |
| 5 | **Matching test runs** to the exact binary | Which paths have really run | A recorder and a build identity |

Start with the report because it is useful without new compiler work, and every later check needs somewhere to show its answer.

**A real case to try first:** [Apache Iggy #5382](https://github.com/apache/iggy/issues/5382). The issue shows cleanup counting a file as removed while it is still on disk, and never retrying. We read the issue but did not reproduce it. The question for our report is: *can this code say "cleaned up" while the file is still there?*

**A small test set for build 3.** Take one writer whose close can fail and be retried. The check should accept a retry. It should flag code that drops the writer after a failed close, and code that writes again after a successful one.

**Stop rule.** Give the same agent the same changes in three setups:

1. Its normal tools
2. The same tools plus the report
3. The report plus the exact broken path

Include correct changes, to catch false alarms, and changes where the right answer is "unknown". Count wrong approvals, false alarms and time to a decision. If setup 2 is no better than setup 1, do not build the "A before B" rule. Nobody has run this trial yet.

## Where Parseltongue ends and Wandlore begins

| Parseltongue | Wandlore |
|---|---|
| Works on existing Rust | Asks people to write in a new language |
| Reads facts from the Rust compiler | Makes the program itself a graph |
| Drafts promises, and a person approves them | Requires promises before code |
| Says what the code can do | Also aims to control the build, the machine and recovery |

The Wandlore documents disagree on which should come first. One critique prefers a tiny language because Rust code often does not say what was promised (Critique 21). It also says to choose the Rust checker if the language does not make reviewers faster. **We choose the Rust checker**, and accept that weakness: every check depends on people approving the promises.

## What would change this plan

- **The Check scores fall** if agents find the same bugs by reading the source.
- **The "A before B" rule fails** if people will not approve or maintain promises, even from a draft.
- **"Can it still make progress?" falls** if real cases are rare. Its example comes from a small model, where the early return stalled 83 of 128 setups and collecting first stalled none (Critique 16). That is not a failure rate for real software.

## Sources

The labels below refer to the Wandlore archive, which is not in this repository.

- **LR-0008:** first users and the review workflow, section 6
- **LR-0015:** Rust pattern census, rows D1.07 and D6.03
- **Critique 16:** the page-pool model
- **Critique 21:** the three possible products
- **Critiques 02, 03 and 04:** the wrong order, the retry helper and the check that never ran
- **Critique 10 and LR-0021:** the failed close and its test cases
- **Critique 11:** the three-setup trial
- The handoff card comes from Critique 20, machine facts from Critique 22, hidden costs from Critique 23, and combined edits from Critique 17 and the simulations
- Earlier Parseltongue evidence is in [candidates.md](candidates.md)
