# How to make the Parseltongue evaluation worth trusting

**First research note · decision: rehearse the measurement; do not start scoring.** The question is not whether we can produce a demo that beats grep. It is whether giving the same agent Parseltongue, *in addition to* Codebase Memory, changes how often it produces a patch that the official grader accepts, at a cost a user would pay. A null result, a loss, and a benefit limited to one repository must all be publishable outcomes. This is a proposed method, not a registration or a results report.

[Published SWE-bench precedents: papers, Rust results and public artifacts](publication-precedents.md) · [Experimental draft, task manifest and image locks](../eval01/README.md) · [Operational preflight](../eval01/preflight.md). This directory explains why those controls are necessary and which claims they can support.

## 1. What the existing research changes for us

| Source finding | Decision for our study |
|---|---|
| SWE-bench Multilingual is a curated patch benchmark. Its published table identifies the seven Rust repositories; they are not a random sample of Rust maintenance work.[1] | Use all 43 Rust issues. Name the product task precisely: fixing these issues under a budget. Do not present a Rust-only result as a score on all 300 tasks or as proof maintainers would adopt us. |
| Preregistration distinguishes choices made before observations from explanations suggested by the observations.[2] Agent benchmarking research warns that inadequate holdouts and ignoring cost can lead to misleading conclusions.[3] | Timestamp the manifest and claim before the pilot. Publish pilot changes as amendments, then freeze the final protocol before any holdout outcome is seen. Do not publish only if we win. A local branch name or editable README is not a public timestamp. |
| SWE-agent's authors experimentally found that the interface through which the model uses its tools affects performance.[4] | The intervention is **tool plus usage instructions**, not just the executable. Give grep a competent usage card too. Freeze, diff and disclose the actual prompts sent. Do not quietly give the Parseltongue arm an extra debugging strategy. |
| Wang, Pradel and Liu found plausible but incorrect patches in **SWE-bench Verified**. That study did not measure the Rust Multilingual subset.[7] | Call the outcome **grader-resolved**, not **developer-correct**. Keep the official score, then report blinded engineering review separately. Do not transfer their error rate to Rust. |
| SWE-rebench used fresh Python tasks to study possible contamination of public benchmarks.[10] | No network and no gold patch in the solver reduce leakage *during the run*. Neither proves the model never saw the issue during training. Disclose that unknown; replicate on independently collected, fresh Rust issues before claiming the result holds on unseen work. |

## 2. Define the comparison so our product can lose

Pair attempts by **issue**, not by comparing our percentage with someone else's leaderboard entry. Use the same model deployment, runner, task text, source commit, Rust toolchain, visible tests, edit/build rights, machine allocation and time/token caps. Keep the normal compiler available in every arm. The baseline must be allowed to win by inspecting the code or running Cargo.

| Arm | What the solver can use | What differs |
|---|---|---|
| A | Source, grep/ripgrep, edit, build, test | Common workflow and search card |
| B | Everything in A, plus Codebase Memory | Source-graph commands and their card |
| C | Everything in B, plus Parseltongue | Compiler-evidence commands and their card |

**Primary comparison: C minus B.** If B and C solve the same issues and both beat A, the study does not show incremental repair value for Parseltongue. A positive C–B result is about the shipped bundle on this setup. To attribute it to compiler facts rather than instructions or workflow, run a separately registered ablation or replication; a tool call observed before a fix is not proof it caused the fix.

**How to prepare skills fairly:** one identical common repair/search card for A/B/C; one identical CBM card for B/C; one incremental Parseltongue card for C. Show syntax, a small unrelated example, when the tool is unhelpful, and how to recognize a failed or stale answer. Do not include benchmark repo names, paths, issue-specific feature flags, prior solutions, hidden tests, or personal agent memory. Have a CBM user and a Rust maintainer review the cards for baseline competence. Archive card hashes, byte/token lengths and the rendered prompts. Distinguish "offered", "used", "worked" and "changed the result"; non-use is not grounds to exclude a task. Interface choice is material to the measured system.[4]

**Order and costs:** block by issue; randomly permute A/B/C using a published seed, not always C last. Start with fresh sessions and private writable caches; stage the same dependencies for all. Count cold indexing, failed indexing, rebuilds, inference and timeouts. Report setup/hosting separately, and publish absolute time, tokens and currency as well as solve rate. A second warm-index study may be useful for repeat users, but must not be pooled with the cold-start result.[3]

## 3. Two ways to get a convincing, invalid result

**Wrong solver image.** At the pinned mini-SWE-agent revision, `get_sb_environment` overwrites Docker's configured image with one selected from the instance. The selector recognizes `image_name` or `docker_image`, otherwise derives a `:latest` name. The Multilingual input we inspected uses an `image` column. A digest lockfile and a YAML `environment.image` value, by themselves, therefore do not enforce solver/grader separation.[5]

I exercised the pinned selection functions with a synthetic instance and a capture function in place of Docker. With `environment.image = solver-placeholder` and no recognized per-instance override, the selected name was `docker.io/swebench/sweb.eval.x86_64.demo_1776_toy-1:latest`. Adding an explicit `image_name` selected the supplied solver reference. This was a configuration check, **not** a container launch or evidence of an actual leak. **Gate:** pass a deliberately sanitized solver descriptor and inspect the image ID, mounts and accessible files from inside each real arm. The grader alone gets the immutable grading image, reference patch and hidden tests. Do not mount the dataset, later Git history, host credentials or other arms' indexes in the solver. Publish a failing negative control for the isolation check.[5]

**Right test, wrong patch.** The official guide warns that reusing a run ID for an instance can return a cached result even if its prediction changed.[6] **Gate:** give each arm, attempt, control and regrade a unique run ID. Verify the candidate-patch hash at export, at grader intake and next to the report. Before any model calls, grade a known-good patch and an applicable wrong patch on the same pilot issue in fresh environments. The wrong patch must actually run the tests and lose. A Docker launch error or failed patch application does not validate the grader.[6]

## 4. Freeze this before unblinding

| Freeze item | Required record |
|---|---|
| Population and exposure | The [43-issue manifest](../eval01/rust-instances.csv), its SHA-256, deterministic selection rule and which team members saw issue texts, prior fixes or outcomes. Seven pilot issues, one per repo; 36 untouched by our tuning. Pilot results stay separate even if favorable. Existing familiarity gets disclosed, not quietly excluded. |
| Intervention | Model snapshot, serving configuration, runner, binaries/digests, cards and rendered prompt hashes, explicit permitted tools, randomized arm order, matched budgets. Never change C after seeing a holdout loss and keep the old B score. |
| Endpoints | Primary: first-submitted patch grader-resolved, denominated by all 36 assigned issues in each arm. Secondary: cost/time across all assigned attempts, not only successes; tool availability/use; blinded review. Pick the minimum improvement worth the added cost **before** scores, or label practical significance undecided. |
| Failures and stopping | Timeout, no patch, product indexing failure or the agent ignoring its tool stays in the assigned arm. Infrastructure failure is not the same as a wrong patch. Predefine one infrastructure retry, preserve both receipts, and report unresolved infrastructure cases (including conservative all-assigned scores and best/worst bounds). Never silently drop a repo. Stop on leak, invalid grading, model drift or budget cap; report counts and deviations, not a complete-run headline. |
| Governance | We build the evaluated tool; disclose this interest. Before holdout, give a neutral reviewer the immutable protocol digest and record their acknowledgement, or register the plan with a timestamped registry. Obtain permission before publishing any private material. Archive amendments without deleting the original.[2] |

## 5. How much can 36 issues tell us?

Report the full C/B paired table: both resolved, C only, B only, neither. The primary effect is `(C only - B only) / 36`. Show absolute counts before percentages. The exact two-sided McNemar test uses the directions of the discordant pairs, not 72 independent observations.[8]

**Illustration, not results:** five C-only fixes and zero B-only fixes would be a net **+13.9 percentage points**, yet the exact two-sided p-value would be **0.0625**. Five C-only and two B-only would be **+8.3 points**, p = **0.453125**. These values were computed with a binomial tail under equal win probabilities. A p-value is neither the probability that the tool works nor a product adoption threshold.[8]

Predeclare the confidence-interval method, level, seed and treatment of zero discordances. With little or no discordance, do not interpret a degenerate resampling interval as certainty. Show per-repo wins/losses and how the headline changes when each repo is left out; related issues are not independent replications. One attempt per arm measures this particular execution, not model run-to-run variance. If affordable, preselect repeated attempts with new seeds on a subset **before seeing scores**; report them separately, never as best-of-N. Modest differences may remain inconclusive. Regrade saved patches to test measurement reproducibility; rerun agents separately to test stability.[3][8][9]

## 6. What an outsider should receive

1. **Before scoring:** dated protocol, versioned materials and hashes, permissions/skill matrix, randomized schedule, analysis and retry rules, and conflict-of-interest disclosure. A person other than the tool author checks the fairness of B versus C.
2. **After scoring, whether or not C wins:** one record for every assigned issue and arm. Include attempt status, tool availability and use, source/build configuration and index receipt, full elapsed time and usage, final patch hash, grader run ID, official report and log hashes. Redact secrets and follow data/model redistribution terms; document redactions. Do not publish private model reasoning. The result must be reconstructible without it.[6][9]
3. **Two independent checks:** first, give another engineer only the candidate patches, digests and replay instructions; ask them to reproduce the score table without trusting our spreadsheet. Second, have reviewers assess all C-only **and** B-only fixes blind to arm, against the public issue and visible behavior; record disagreement and any checks that distinguish plausible from correct. Do not overwrite the official grade with reviewer opinion. Include audit limits if reviewers or compute are unavailable.[7][9]
4. **A headline we would sign:** "For [model/version], under [budget], C resolved X/36 and B resolved Y/36 on a predeclared Rust subset; C alone resolved W, B alone L, with [uncertainty and cost]." A trace may explain a particular win or loss. A capability demo, an aggregate win over grep or a test pass does not by itself establish that compiler evidence generally improves repairs.

**Current status:** I rechecked the issue split and obtained manifest SHA-256 `feb45782c0aa0f79b1cac57f2441fa4fd1cee066169803922c85b7acb7daa812`. The launcher selection and statistics examples above were exercised locally. No official grading container, paid agent, independent review or public registration was run. The first milestone is one independently replayable good/bad grading pair and proof of solver isolation, not a leaderboard number.

## Sources

[1] https://www.swebench.com/multilingual.html — Khandpur et al., official benchmark construction and language/repository table.
[2] https://www.cos.io/initiatives/prereg — Center for Open Science, preregistration versus exploratory analysis.
[3] https://arxiv.org/abs/2407.01502 — Kapoor et al., *AI Agents That Matter* (cost, holdouts and reproducibility).
[4] https://arxiv.org/abs/2405.15793 — Yang et al., *SWE-agent: Agent-Computer Interfaces Enable Automated Software Engineering*.
[5] https://raw.githubusercontent.com/SWE-agent/mini-swe-agent/04d809ceab9df28f9adaed044884180159172930/src/minisweagent/run/benchmarks/swebench.py — pinned launcher; `get_swebench_docker_image_name` and `get_sb_environment`.
[6] https://www.swebench.com/SWE-bench/guides/evaluation — official grading guide, result caching, reports and logs.
[7] https://arxiv.org/abs/2503.15223 — Wang, Pradel and Liu, *Are “Solved Issues” in SWE-bench Really Solved Correctly?* (Verified, not Rust Multilingual).
[8] https://www.statsmodels.org/stable/generated/statsmodels.stats.contingency_tables.mcnemar.html — statsmodels, exact paired test implementation reference.
[9] https://reproducibility.sigmodconf.hosting.acm.org — ACM SIGMOD Availability & Reproducibility Initiative; independent artifact review.
[10] https://proceedings.neurips.cc/paper_files/paper/2025/hash/21bec6ace947b1b58967b945c8ac0f10-Abstract-Datasets_and_Benchmarks_Track.html — Badertdinov et al., *SWE-rebench* (evidence on public-benchmark contamination, not a Rust estimate).
