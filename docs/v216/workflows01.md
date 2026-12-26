# Fifteen days in the life of a Rust systems programmer (workflows 01)

## The use case we would pick

**When this Rust code fails halfway, what is left behind?**

Is a buffer still held? Is a file half written? May the order have gone through already? Can we safely try again?

Rust checks that memory is used safely. It does not check that a failed step is cleaned up correctly, or that a retry is safe. Tests often cover the path where everything works.

```mermaid
flowchart LR
A["Something starts:<br/>take, write or send"] --> B{"Did it work?"}
B -->|"yes"| C["Usually tested"]
B -->|"no, or don't know"| D["What is left behind?"]:::help
D --> E["Who still holds it?"]:::help
D --> F["What may be half done?"]:::help
D --> G["Is it safe to retry?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**How to read the diagrams:** yellow boxes are questions Parseltongue should help with. White boxes are the programmer's own work, or a job for another tool.

**None of these answers is a finished feature.** Today (v2.1.5) stores calls, `?` exits, drops and held locks. It does not store the order of steps or how error values change, and most yellow boxes need one of those. All 15 situations are made-up examples.

## All fifteen at a glance

**Fit** means how well the situation matches this one use case. It is our judgment, not a measurement.

| # | Kind of work | Situation | Fit |
|---:|---|---|---|
| 1 | System design | [Drawing a new storage service](#1-drawing-a-new-storage-service) | Low |
| 2 | System design | [Choosing what happens when the queue is full](#2-choosing-what-happens-when-the-queue-is-full) | Medium |
| 3 | Writing new code | [Writing a function that can fail halfway](#3-writing-a-function-that-can-fail-halfway) | **High** |
| 4 | Writing new code | [Adding a timeout](#4-adding-a-timeout) | **High** |
| 5 | Bug fixing | [An order was charged twice](#5-an-order-was-charged-twice) | **High** |
| 6 | Bug fixing | [The server slowly runs out of connections](#6-the-server-slowly-runs-out-of-connections) | **High** |
| 7 | Bug fixing | [The program is stuck](#7-the-program-is-stuck) | Medium |
| 8 | Bug fixing | [A crash in unsafe code](#8-a-crash-in-unsafe-code) | Low |
| 9 | Changing old code | [Making writes faster](#9-making-writes-faster) | **High** |
| 10 | Changing old code | [Moving slow work out of a lock](#10-moving-slow-work-out-of-a-lock) | Medium |
| 11 | Changing old code | [Upgrading a library](#11-upgrading-a-library) | Medium |
| 12 | Reviewing | [Approving a change you did not write](#12-approving-a-change-you-did-not-write) | **High** |
| 13 | Running it | [Something broke at 3 am](#13-something-broke-at-3-am) | Medium |
| 14 | Running it | [Shutting down cleanly](#14-shutting-down-cleanly) | **High** |
| 15 | Learning a codebase | [First week on a big project](#15-first-week-on-a-big-project) | Medium |

**The pattern:** 7 are a high fit, 6 medium and 2 low. The high ones come from writing, fixing, changing, reviewing and running code. So the use case is not one kind of work. It is one question that keeps returning in most of them.

## 1. Drawing a new storage service

*System design.* You are deciding what "saved" means before any code exists.

```mermaid
flowchart TD
A["Sketch the parts:<br/>network, queue, disk"] --> B{"What does 'saved' mean?"}
B -->|"in memory"| C["Fast, but a crash loses it"]
B -->|"on disk"| D["Slower, but survives a crash"]
C --> E["Write the promise down"]
D --> E
E --> F["Write the first Rust code"]
F --> G["Does the code keep the promise?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Little until code exists. After that, it checks the code against the promise.

## 2. Choosing what happens when the queue is full

*System design.* Every queue fills up one day. Someone has to decide what happens then.

```mermaid
flowchart TD
A["Work arrives faster<br/>than the disk can write"] --> B["The queue is full"]
B --> C{"What now?"}
C -->|"wait"| D["Callers slow down"]
C -->|"refuse"| E["Caller gets an error"]
C -->|"drop it"| F["Work disappears"]
E --> G["Does every caller<br/>handle that error?"]:::help
F --> G
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Lists the callers that ignore or hide the "full" error.

## 3. Writing a function that can fail halfway

*Writing new code.* The happy path is easy. The exits in the middle are not.

```mermaid
flowchart TD
A["Take a buffer"] --> B["Write to disk"]
B -->|"works"| C["Tell the caller"]
C --> D["Give the buffer back"]
B -->|"fails: ? returns early"| E["Function ends here"]
E --> F["Was the buffer given back?<br/>Was half the data written?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows what is still held or half done at each early exit.

## 4. Adding a timeout

*Writing new code.* A timeout stops the waiting. It may not stop the work.

```mermaid
flowchart TD
A["Send order 42"] --> B["Wait 5 seconds"]
B -->|"reply arrives"| C["Done"]
B -->|"time is up"| D["We stop waiting"]
D --> E["The other side<br/>may still finish"]
D --> F["Can we send again?<br/>Can we reuse the buffer?"]:::help
E --> F
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows what the code does next with the order and buffer, and says the remote result is unknown.

## 5. An order was charged twice

*Bug fixing.* Two different failures were turned into the same error.

```mermaid
flowchart TD
A["Customer charged twice"] --> B["Find the retry"]
B --> C["Why did it retry?<br/>The error said 'Busy'"]
C --> D{"What did 'Busy' mean?"}
D -->|"refused"| E["Safe to retry"]
D -->|"timed out"| F["May already be charged"]
E --> G["Find the line that made<br/>both look the same"]:::help
F --> G
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Points at the line that threw away the difference.

## 6. The server slowly runs out of connections

*Bug fixing.* Something is taken and not given back, but only sometimes.

```mermaid
flowchart TD
A["Works for days"] --> B["No connections left"]
B --> C["Restart fixes it"]
C --> A
B --> D["List every place that<br/>takes a connection"]
D --> E["For each one: which exit<br/>does not give it back?"]:::help
E --> F["Fix that exit"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Follows each exit from "taken" to "given back", and lists the ones it could not follow.

## 7. The program is stuck

*Bug fixing.* Nothing crashed. Everyone is waiting for someone else.

```mermaid
flowchart TD
A["All buffers are in use"] --> B["New work waits<br/>for a free buffer"]
B --> C["The cleanup step would<br/>free one"]
C --> D["But cleanup also<br/>needs a buffer"]
D --> B
D --> E["Show the circle"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows the waiting circle, if every step in it is visible in the code. A stack dump may be quicker.

## 8. A crash in unsafe code

*Bug fixing.* The crash is in one place. The mistake is often somewhere else.

```mermaid
flowchart TD
A["Crash with a bad pointer"] --> B["Run Miri or a sanitizer"]
B --> C["Find the bad memory use"]
C --> D["Which safe code<br/>can reach it?"]:::help
D --> E["What did that code<br/>promise to keep true?"]
E --> F["Fix the caller<br/>or the unsafe block"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Finds the callers. Miri and sanitizers are better at finding the bad memory use.

## 9. Making writes faster

*Changing old code.* A small speed-up can quietly break an old promise.

```mermaid
flowchart TD
A["Writes are slow"] --> B["Skip the disk sync<br/>in fast mode"]
B --> C["Tests pass, twice as fast"]
C --> D["Power cut"]
D --> E["Lost an order we<br/>said was saved"]
B --> F["Which path says 'saved'<br/>without the sync?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Shows the one path that skips the sync before replying.

## 10. Moving slow work out of a lock

*Changing old code.* The goal is to hold the lock for less time, without losing the work.

```mermaid
flowchart TD
A["Everyone waits<br/>for one lock"] --> B["Find slow work<br/>done while holding it"]:::help
B --> C["Move it after the unlock"]
C --> D["Is the call still there?<br/>Is the lock free now?"]:::help
D --> E{"Does the order<br/>still matter?"}
E -->|"yes"| F["A person decides"]
E -->|"no"| G["Merge"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Checks that the call is still there and the lock is released. It cannot say whether order matters.

## 11. Upgrading a library

*Changing old code.* The code still compiles, but the library behaves differently when it fails.

```mermaid
flowchart TD
A["Bump the version"] --> B["It compiles"]
B --> C["Read the changelog"]
C --> D["Which of our functions<br/>use the changed parts?"]:::help
D --> E["Do we handle<br/>the new failure?"]:::help
E --> F["Test those places"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Finds the calls and how each error is handled. The library's new behaviour must come from its docs.

## 12. Approving a change you did not write

*Reviewing.* The diff shows what changed. It does not show what the change can leave behind.

```mermaid
flowchart TD
A["An agent sends 300 lines"] --> B["Tests are green"]
B --> C{"Can I approve this?"}
C --> D["What is left behind<br/>if each step fails?"]:::help
D --> E["Clear: approve"]
D --> F["Broken: send back<br/>with the exact path"]
D --> G["Unknown: ask one question"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Gives the reviewer the failure paths the change touches, including the unknown ones.

## 13. Something broke at 3 am

*Running it.* You need to know if it is safe to press the button.

```mermaid
flowchart TD
A["Alert: a job is stuck"] --> B["Read logs and metrics"]
B --> C{"Safe to restart<br/>or retry?"}
C --> D["What could be half done<br/>at this line?"]:::help
D --> E["Check the disk or<br/>the remote service"]
E --> F["Restart, retry or wait"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Lists what may be half done at that line. Only logs and the real system can say what happened.

## 14. Shutting down cleanly

*Running it.* Stopping is also a workflow, and it is rarely tested.

```mermaid
flowchart TD
A["Stop signal"] --> B["Refuse new work"]
B --> C["Finish work<br/>already accepted"]
C --> D["Save and close files"]
D --> E["Exit"]
C --> F["Does any task end early<br/>and lose its work?"]:::help
D --> G["What if closing<br/>the file fails?"]:::help
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Finds work that is dropped and close errors that are ignored.

## 15. First week on a big project

*Learning a codebase.* You want the big picture before you touch anything.

```mermaid
flowchart TD
A["Clone the project"] --> B["Which parts exist,<br/>and who calls whom?"]
B --> C["Pick one request"]
C --> D["Follow it from<br/>network to disk"]
D --> E["Where can it fail,<br/>and who cleans up?"]:::help
E --> F["Make a first small change"]
classDef help fill:#ffe08a,stroke:#8a6100,color:#222
```

**Parseltongue's part:** Other tools already draw the map. Parseltongue would add the failure points.

## Where to start: reviewing a change (number 12)

The question returns in many places, but **review is the best place to answer it first**:

- The code already exists, so there is something to check.
- The change is small, so the answer can be short.
- Someone must decide now: approve, send back or ask.
- AI agents write more of the code, so reviewers see more code they did not write.

Numbers 3, 4, 5, 6, 9 and 14 are the kinds of mistake that review should catch.

```text
MOCKUP
This change adds a timeout to send_order.

If the timeout fires
  order 42      may already be sent         the caller only sees "Busy"
  buffer        given back                  line 88
  retry         happens in place_order      line 41, can send it twice

Not checked     what the payment service did
Ask the author  should a timeout have its own error?
```

## When we should not use Parseltongue

- **The function is short.** Read it.
- **You need the bad memory access.** Use Miri or a sanitizer.
- **You need to know what really happened.** Use logs and check the real system.
- **You only want a map of the modules.** Several tools already draw one.

## How we would know we are wrong

Take a few real Rust bugs from this list and write the "left behind" answer by hand. Give the same change to a good AI agent with and without that answer. If it finds the same problems by reading the code, this is not our use case.

## Sources

- [candidates.md](candidates.md): retries after a partial write, dropped work and stuck systems
- [v01](candidates-data-variant-v01.md) and [v02](candidates-data-variant-v02.md): "ownership after failure", "the line that forgets", "order checker" and "can it still make progress?"
- [Architecture tools survey](agent-3-architecture-graphs.md): tools that already draw Rust maps
