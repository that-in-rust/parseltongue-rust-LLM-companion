# Private sweep of every Rust issue in SWE-bench Multilingual

Question: on which named issues does a candidate pass with Codebase Memory alone (B), with Codebase Memory plus optional Parseltongue (C), with both, or with neither? The population is the 43 entries in `../rust-instances.csv`, not all 300 multilingual entries. One new attempt per issue per arm: 86 candidate slots. Keep the old ripgrep demonstration separate; do not transfer its result to the new run. A toy result, environment setup, successful index or parseable patch is not a passing grade.

This is an exploratory native run on macOS arm64. No official Linux grader is available on this host. Retain the existing pilot/holdout labels in the matrix for provenance; the new two-arm workflow is not the formal three-arm protocol. The model identifier is `gpt-6.2-astra` through the existing account, not a separately verified serving snapshot. Do not interpret elapsed time on this host as a tool-speed comparison.

## Inputs and progress

`inputs.py` verifies the pinned Parquet and manifest, exports only public issue text for the solver, and fetches exactly the base commits into private mirrors. `sweep.py stage` prepares Rust dependencies outside the solving session and records missing packages; missing dependencies do not remove a task. A generated dependency lock, where needed, is identical across model conditions. Each attempt receives a clean tree with no later history. The scheduler does not expose grading outcomes to subsequent attempts. It retains distinct candidate patches and grades by issue; an ungradable case is not a loss for either tool.

For this run the local evidence directory is `~/Documents/ChatGPT/parseltongue-eval-runs/20261210-rust-01/`. The private staged inputs are in `~/.hermes/cache/scratch/sb.5d9Sgy/`. Do not publish working trees, grading material, raw provider output or credentials. From the repo root:

```sh
python3 docs/eval01/rust-sweep/sweep.py status \
  --staged "$HOME/.hermes/cache/scratch/sb.5d9Sgy" \
  --out "$HOME/Documents/ChatGPT/parseltongue-eval-runs/20261210-rust-01"
```

`first_read.py` starts each arm with a separate call to the configured model. It gets the public issue and root directory listing, selects up to three literal strings, and receives actual `git grep` matches from the pinned base. These receipts enter only that arm's solver input. Source search comes first in both arms; neither arm gets hints from another model session, previously submitted patches or grading tests. An invalid first action provides no matches and is not retried. This extra step is part of the private sweep, not the original one-issue rehearsal.

`solve.py` then gives each arm 18 actions or 300 seconds, whichever comes first. The agent can read, search and edit source, but cannot run a shell or tests during generation. B can also search and trace CBM; C can additionally query Parseltongue. Graphs are built on demand on the original source. This restricted interface differs from the free-form ripgrep rehearsal and from the proposed Docker study. `result.json` records whether each optional graph action was tried and whether it succeeded, not just which tools were offered. Both arms use the same model identifier and action budget; the source-read call is separate from this budget. No immutable model serving revision or measured dollar cost is asserted.

`grade.py` runs in a separate process. It checks the pinned issue's named fail-to-pass and pass-to-pass tests in fresh Darwin sandboxes, with no network access. The unmodified tree, an applicable wrong change and the dataset's reference patch must reproduce the expected results. `controls.json` is a worker check only; it is never counted as an agent grade. `grade.json` binds actual grades to both patch hashes. Missing dependencies, missing/ambiguous test output and invalid controls remain **ungradable**, not `neither`. After generation, the scheduled grading pass checks all sealed pairs without further inference.

`matrix.json` has a row per issue. `pending`, `source_read_started`, `source_read_complete`, `running_or_interrupted` and `not_graded` are not scores. A candidate and a passing grade are different records. A C-only pass is an observed difference; check tool-use evidence before attributing it to compiler information. Setup and model availability are independent of whether a particular fix works.

The [offline Git dependency replay](fallback/README.md) covers one specific reason a native job can stop before any tests run. On Ruff issue 15626, supplying the pinned public dependencies made the two named regressions fail on both the unchanged tree and a docs-only edit, while the reference fix passed all 36 named tests. That is evidence about the grader, not a tool win. Eligible sealed patches are replayed separately without changing the primary matrix.

**First verified repair pair in this sweep:** on `burntsushi__ripgrep-2209`, the base and docs-only change failed `regression::r2208` (Cargo exit 101); the reference and the fresh B and C patches passed it (exit 0). Neither agent invoked CBM or Parseltongue during these repair attempts. The primary receipt is `<run>/burntsushi__ripgrep-2209/grade.json`. This is one tie and says nothing yet about the remaining issues.
