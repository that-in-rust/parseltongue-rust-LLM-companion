# What the `itoa` target dataset could and could not tell us

**The frozen `itoa` graph is a good answer key for one Rust library. A perfect score on it was treated as stronger evidence than it was.** No frozen row is known to be mislabeled. The error was using the same crate to choose what to implement and to judge how broadly the implementation worked.

## Was the dataset wrong?

| Question | Answer |
|---|---|
| Are the `itoa` rows wrong for `itoa`? | No evidence of that. The accepted run matched 173 nodes and 686 edge sites. |
| Does it cover Rust navigation in general? | No. Of 33 impl records, the only inherent impl is plain `impl Buffer`. |
| What does it exercise near the missed case? | `Buffer::new()` on a non-generic impl, and a generic method `Buffer::format<I: Integer>`. |
| What does it lack? | A constructor declared inside a generic inherent impl such as `impl<T, F, S> ScopeGuard<T, F, S>`. |

Two more checks could have caught the miss and did not.

- **The external `scopeguard` test.** It searches `guard`, runs `callees`, and checks the response schema and entity key. It passes whether the callee is `with_strategy`, another function, or missing.
- **The earlier compiler check on `itoa`.** It compared 133 calls grouped by method name and count. Two call sites assigned to each other's targets would leave those counts unchanged.

[Frozen impl inventory](../graph-producer/itoa-target-dataset/itoa-expected-impl-blocks.json) · [External journey test](../../crates/parseltongue-graph-query-commands/tests/external-repo-pipeline-journey-checks.rs)

## The same thing in plain English

Think of a student who gets every question on a worksheet right. That tells you something real. To learn whether the student understood the rule, give a new problem that looks different and uses the same idea.

In `itoa` the question was "where is the function that makes a `Buffer`?" Parseltongue found it. In `scopeguard` the question was almost the same, "where is the function that makes a `ScopeGuard`?" The difference is that `ScopeGuard` is a recipe for a family of guards. Each can hold a different value and run a different cleanup action. Rust writes those blanks as `<T, F, S>`.

Parseltongue could see the recipe and the function. Its lookup rule stopped when it saw the blanks. Showing someone where the guard is built needs no knowledge of which cleanup action a caller will supply. Inside the destructor the situation reverses. Naming the actual cleanup action does need the caller's information. There Parseltongue showed where the action runs and left its identity open, which was the better answer.

## The pattern to build the product around

**An agent should get as far as the evidence allows on each question.**

- Stopping too early makes the agent redo work the tool could have done. The missed constructor is this failure.
- Going one step too far gives the agent a plausible story about the wrong code. Codebase Memory linking `S::should_run()` to `Always::should_run` with confidence 0.21 is this failure.

Both are product failures. A score that counts resolved targets alone rewards the second one.

## How to evolve the benchmark

1. **Start with a developer decision.** "If I change this cleanup policy, which code must I inspect?" tests a job someone has. "Did we index generics?" is too vague to show whether an agent can do that job.
2. **Give each question a close cousin with a different right answer.** One crate has a single builder and the agent names it. A second has two types with a same-name builder and the agent chooses by type. In a third the choice comes from the caller and the agent says what it must inspect next.
3. **Hold some crates back until evaluation.** A crate used to pick features cannot also measure generalization.
4. **Keep `itoa` frozen.** It answers a narrower and still valuable question, whether the graph promised for that crate has regressed.
5. **Check sites individually.** Compare enclosing item, byte range and target for each call. Deliberately remove a site, change an owner, and substitute a plausible wrong target, and confirm each change fails the test.
6. **Make Codebase Memory plus source access the baseline.** Give the same LLM the same task, time budget and checkout in both runs, and let both open files. Score the correctness of the change or answer, whether the citations support it, and how much code was read.

If both agents can solve the `scopeguard` destructor question by opening three lines, four graph rows against zero is a good illustration and has yet to demonstrate a better companion.

## The win worth pursuing first

A real change spanning several files where an agent using Codebase Memory overlooks a dependency or follows the wrong one, and an agent using Parseltongue finds it, shows the source that proves it, and makes the correct edit. Then the same on a crate neither implementation was tuned for.
