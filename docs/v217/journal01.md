# v2.1.7 journal 01

A running record of what we discuss and decide for v2.1.7. New entries go at the bottom.
Earlier context is in [v217_previous_context.md](v217_previous_context.md).

## Where things stand

| Item | Status |
|---|---|
| Product direction for v2.1.7 | Not decided |
| Leading proposal: a path checker | Proposed by Devin, not approved |
| Test on five real bugs, agent with and without path answers | Proposed, not approved, not started |
| Walk through the CLI one command at a time | In progress |

## 2026-12-27: What should Parseltongue become?

### What the user said

- v2.1.7 is where we need to think clearly about what to build. Deciding what to build is harder than building it.
- The CLI is hard to understand and needs to change a little.
- Parseltongue may lack depth, some "dimensions", and a real feel for what a Rust programmer looks for.
- Go through the CLI one command at a time.
- Keep this journal so the discussion isn't lost.

### What we found in the CLI

The CLI is organised by what the tools produce, not by what a programmer wants to know.

| Dimension | Question | Commands | Today |
|---|---|---|---|
| Structure | What is connected to what? | `def` `refs` `callers` `callees` `impls` `outline` | Good, but other tools do much of this |
| Build | Is this code in my build? | `cfg` `diag` | Useful, with gaps |
| Inside a function | What is held, dropped or able to panic? | `hazards` | Distinctive, but hard to read |
| Order and failure | What happens first, and what is left if it fails? | None | Missing |

Example: mini-redis `Db::set` must release its lock before it wakes a background task.
`hazards Db::set` returned 4,738 bytes and 16 entries without saying this rule holds.
The database already has the fact, as `negative_guard_released_before_call` on line 217. The command leaves it out.

### What we found in the architecture

The adapter reads rustc's MIR, which contains every path through a function. `guard_flow.rs` follows those
paths to work out which locks are held. Only the resulting facts are saved. The links between steps are not.

```text
rustc -> every path through a function -> separate facts -> DuckDB
                    ^
        we read this, then throw it away
```

### Proposal: a path checker

It would answer one question: **can this happen without that happening first?**
Its answers would be "found a path", "no path in the code checked" or "can't tell".

A throwaway script tried this on the same kind of compiler output:

| Code | Result |
|---|---|
| Skips the sync when `fast` is on | Correct: found the path |
| Always syncs before replying | Correct: no bad path |
| mini-redis wakes a task after releasing the lock (two functions) | Correct: no bad path |
| Syncs inside a helper function | Wrong: false alarm |
| Syncs but ignores the error | Wrong: missed it |

All but the mini-redis row are tiny examples written for this test. Async code was not tested.

**Biggest risk:** a good AI agent may already find these bugs by reading the code.
**Proposed test:** take five real Rust ordering bugs and compare an agent with and without path answers.
If the answers don't help, drop the idea.

## 2026-12-27: The CLI from scratch

Real v2.1.5 output on a 39-line program. Indexing took 8.5 seconds.

```rust
use std::sync::Mutex;

trait Notify {
    fn send(&self, text: &str);
}

struct Email;

impl Notify for Email {
    fn send(&self, text: &str) {
        println!("email: {text}");
    }
}

struct Shop {
    orders: Mutex<Vec<String>>,
}

impl Shop {
    fn save(&self, item: &str) {
        let mut orders = self.orders.lock().unwrap();
        orders.push(item.to_string());
    }

    fn buy(&self, item: &str, notify: &Email) {
        self.save(item);
        notify.send("saved");
    }
}

#[cfg(feature = "loud")]
fn cheer() {
    println!("hooray");
}

fn main() {
    let shop = Shop { orders: Mutex::new(Vec::new()) };
    shop.buy("book", &Email);
}
```

| Question | Command | Answer |
|---|---|---|
| Read my code | `index .` | Creates `.parseltongue/graph.duckdb` |
| What is in this file? | `outline src/main.rs` | Its symbols, with line numbers |
| Where is `save`? | `def Shop::save` | Line 20 |
| Who calls `save`? | `callers Shop::save` | `buy`, line 26 |
| What does `buy` call? | `callees Shop::buy` | `save` on line 26, `send` on line 27 |
| Where is `save` mentioned? | `refs Shop::save` | Lines 20 and 26 |
| Who implements `Notify`? | `impls Notify` | `Email`, lines 9 to 13 |
| What is hidden inside `save`? | `hazards Shop::save` | Can panic on 21, holds a lock on 22, releases it on 23 |
| Is the `loud` code in my build? | `cfg --feature loud` | No: `cheer` on line 31 is off |
| Any compiler complaints? | `diag` | None |
| Tell me about `save` in one go | `inspect Shop::save` | A summary of the answers above, 4,864 bytes |
| Anything else | `sql "..."`, with `schema` for the tables | Rows from the database |

Setup and helper commands: `reindex`, `config`, `sop`, `cbm`. `lookup` is an old name for `def`.

**What this shows:** `callees Shop::buy` lists `save` and `send`, but never says that `save` always finishes first.
That is the missing order.
