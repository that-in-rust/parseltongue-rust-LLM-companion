# eval01: does Parseltongue help the same agent fix more Rust issues?

**Private native runs:** the [single-issue rehearsal](ripgrep-smoke/README.md) is complete; the [43-issue Rust sweep](rust-sweep/README.md) uses fresh B/C attempts and records per-issue grades and tool use. Neither is an official Linux score or a run of the three-arm protocol below. Both agents repaired the ripgrep rehearsal issue; the agent offered Parseltongue did not invoke it. The unit is a real issue fixed by a patch, not a graph edge found. The main comparison is C versus B; a C versus A win alone is not evidence that Parseltongue adds value beyond CBM.

**Before the pilot:** [Phase-zero preparation and go/no-go gates](preflight.md) distinguishes verified inputs from worker, product, solver, grading and cost checks still to run. The [seven pilot grader image digests](pilot-grader-images.csv) are pinned at the registry; the containers have not yet been exercised.

## 1. Freeze the population before seeing outcomes

Use the `test` split of [SWE-bench Multilingual](https://www.swebench.com/multilingual.html), [dataset revision `846e647b`](https://huggingface.co/datasets/SWE-bench/SWE-bench_Multilingual/tree/846e647b9f33c0b51b739d005d13d85493c9af09). The downloaded Parquet SHA-256 is `92abca7cb527b41a9f66d03a26ce441ff7319e3a49f985998fd56be4bb9b08b2`. Reading only `repo`, `instance_id`, and `base_commit` yielded 43 Rust issues among 300 rows: Tokio 9, bat 8, axum 7, Ruff 7, Nushell 5, coreutils 5, ripgrep 2. Include them all, even issues where the best tool is grep or the code fails to index. Do not expose the dataset file to the solving agent.

[Manifest](rust-instances.csv): for each repo, sort IDs by SHA-256 of UTF-8 `eval01-v1:<instance_id>` (no newline). First ID = pilot; remaining IDs = holdout. This gives 7 pilot issues and 36 held-out issues. The pilot IDs and base commits are in the manifest; do not hand-replace one. Pilot is exploratory, even if it goes perfectly. The primary score is on the untouched 36, not the best-looking subjects or the full multilingual leaderboard.

## 2. Change exactly one capability at each step

| Arm | Tools for locating and understanding code | Common capabilities |
|---|---|---|
| A | grep/ripgrep and normal file reads | edit, Cargo/rustc, visible repository tests, build, diff |
| B | A plus Codebase Memory MCP (CBM 0.12.1) | same |
| C | B plus Parseltongue 2.0.1 at `8419edc9db8617b2460e896899f139b436265115`: index, schema, SQL and build receipts | same |

Keep ordinary Cargo/rustc access in A and B. Manual inspection of compiler output is legal; the claim is that our tool makes evidence usable, not that nobody else is allowed to obtain it. Same CBM binary/options in B and C. C uses integrated `index` rather than paying for two identical CBM initial indexes. No competing prebuilt graph in A, no Parseltongue binaries or DuckDB dataset in A/B. No auto-carried model memories, shell histories or shared writable index caches.

Proposed default: one mini-SWE-agent runner at `04d809ceab9df28f9adaed044884180159172930`, one immutable model deployment for every arm. Reproducible model candidate: `Qwen/Qwen3-Coder-Next` weights at `a7fbcb5c0e12d62a448eaa0e260346bf5dcc0feb`; choose the accessible endpoint, pin the served revision, inference engine, quantization and chat template before spending. Do not silently substitute a rolling alias. Fix temperature 0 and seed where supported. Exact same issue text, base prompt, steps and output limits; append only accurate short usage cards for the extra tools available in B/C. Record complete prompts and model settings. This tests the model + tool setup, not all models.

Per attempt: **30 minutes** from clean worktree availability to final patch (tool indexing and rebuilds included), **50 model calls**, **100,000 cumulative input + output tokens**; stop at the first limit. These are proposed experimental limits, not SWE-bench defaults. Same CPU, RAM and isolation; run matched attempts in a seeded, shuffled arm order with identical resource reservations. Record input/output tokens separately, cache hits, model charges, host time, index wall time, agent time, total time and any timeouts. Stage dependencies and immutable images identically for all arms; log one-time staging cost separately. No free warmed indexes in the primary result. Any warm-index study gets a separate label.

## 3. Keep the solver and grader apart

Use a Linux x86-64 Docker worker (not provisioned in this checkout). Pin the [official harness](https://github.com/SWE-bench/SWE-bench/tree/02e7a74ffd0b707aab73d203fe87bdc7c76afc8e), each task's image digest, tool binaries, Rust toolchain and per-repo dependencies. Keep benchmark-compatible Rust toolchains; never edit the issue to make Parseltongue index it. If a companion, dependency or required compiler dump isn't compatible, record it and allow the agent to continue using the remaining tools.

The solver gets only the issue text, clean base source, visible tests and its assigned tools. Use a sanitized base checkout with no remotes, later Git objects, benchmark grading scripts, task labels, answer keys or hidden tests accessible. Prestage offline dependencies and disable outbound network in the task sandbox; access the model via the agent controller outside it. A separate runner keeps the official image, test patch, evaluation script and gold patch. The agent never sees these or another arm's trace. Snapshot a source-only candidate diff; exclude index/build/cache artifacts. Grade the patch in a new evaluation container. No retries after model failures; one logged retry only for independently verified infrastructure failure under a predeclared rule applying to every arm. Report unresolved infrastructure separately plus conservative all-task results; no silent exclusions.

**Preflight before any paid agent runs:** confirm dataset/file hashes and image digests; use the grading side alone to check a known-good reference fix resolves and an irrelevant, applicable patch does not; verify no grader artifacts are visible from the solver; verify A cannot reach either graph and B cannot reach Parseltongue. Check a fresh healthy Rust fixture produces compiler rows in C, then break it and confirm the recorder distinguishes an old row from this run's successful build. Record actual target/feature, index receipt, exit status and whether the agent queried the tool. A cold-start tool failure is evidence about the intervention, not grounds to drop an issue.

## 4. Pilot, freeze, then run blind

1. Run 7 issues x 3 arms = **21 attempts**, one patch per issue/arm. Inspect operational failures, cap usage, model/host cost and trace capture. Do not optimize prompts or tools using holdout issues. If conditions change during pilot, version the protocol; never count those runs toward confirmation.
2. Price the 108 remaining attempts from pilot usage. Authorize a spend ceiling and record worker hardware, model and full config before running the holdout. Launch no paid runs implicitly. Stop before the holdout if grading, isolation, provenance, tool access or budget is not credible. Do not use a favorable pilot score as the go/no-go gate.
3. Run **36 issues x 3 arms = 108 held-out attempts** under frozen conditions. Same base commit, same issue, fresh agent each time. One predeclared attempt, no best-of-N or cherry-picked retries. Have the controller retain per-attempt receipts, redacted trajectories, candidate patches, usage, grader reports, and configuration hashes. Delayed batch grading: no holdout outcome is used to tune later runs. Total planned: **129 attempts** including pilot, not 129 distinct issues.

## 5. Grade patches and state exactly what the evidence supports

Use the [official evaluation procedure](https://www.swebench.com/SWE-bench/guides/evaluation/). Write one JSONL prediction per issue with `instance_id`, `model_name_or_path`, `model_patch`. Pass only the phase/arm instances to each run. Example for arm C, from a harness worker with the pinned dataset available (pin/cache the dataset revision, not a moving download):

```sh
python -m swebench.harness.run_evaluation \
  --dataset_name SWE-bench/SWE-bench_Multilingual --split test \
  --predictions_path predictions/holdout-C.jsonl \
  --instance_ids $(python -c "import csv; print(' '.join(r['instance_id'] for r in csv.DictReader(open('docs/eval01/rust-instances.csv')) if r['phase']=='holdout'))") \
  --max_workers 1 --run_id eval01-holdout-C
```

Repeat with distinct run IDs for A and B. Grader `resolved` is the primary outcome: use the official per-issue fail-to-pass and pass-to-pass checks, not the agent's own test output or patch similarity. Publish the issue-by-issue A/B/C matrix. For C versus B publish both solved, only C solved, only B solved, neither solved, net resolved difference out of 36, and a paired uncertainty estimate (exact two-sided McNemar test on discordant pairs; also report a paired issue-bootstrap 95% interval for the percentage-point difference with its small-sample caveat). A versus B and A versus C are secondary. Report per-repo results and sensitivity to dropping each repo; these public issues are not random draws from all Rust work. Flag potential model-training contamination.

**Interpretation rule:** If C beats A but ties B, there is no demonstrated incremental fix-rate benefit from Parseltongue. If fixes tie and C is faster/cheaper end-to-end, claim efficiency only; compare matched issues, not just each arm's successful subset. If C wins or loses unique issues, inspect trajectories *after* grading for whether compiler evidence helped, the model guessed or stale evidence misled it. Trace anecdotes explain results; they do not replace them. Treat a small/noisy difference as inconclusive, not proof of equality or superiority. Do not describe this as a 300-task leaderboard score or proof of adoption.
