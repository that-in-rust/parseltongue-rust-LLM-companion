# How people have published SWE-bench results

A targeted review of primary sources, not a systematic survey or a new benchmark result. Read this alongside the [proposed Parseltongue study](../eval01/README.md). The closest precedent for the research question is RepoGraph; the closest precedents for the population are the Multilingual author's Rust breakdown and a public Rust-only trajectory dataset. Those are different kinds of evidence.

## 1. The closest paper: publish what changed when a tool was added

Ouyang et al., *RepoGraph*, ICLR 2025, Table 2 and Figure 3. On SWE-bench Lite with GPT-4o, Agentless resolved 82 of 300; Agentless plus the graph resolved 89. Both resolved 77, the graph system alone resolved 12, and the baseline alone resolved five. Average reported cost rose from $0.34 to $0.39 per task. The authors inspected the issues on which the systems disagreed and categorized failures. Table 2 says its accuracy figures are from the leaderboard and costs are derived from trajectories: this is a precedent for reporting overlap and cost, not evidence of a newly randomized paired trial or a Rust result.[12][16]

Yang et al., *SWE-agent*, NeurIPS 2024, reported full-benchmark performance but used the explicitly identified 300-task Lite subset for interface experiments. Table 3 compares alternative search, file-viewing and editing interfaces; the appendix separately describes parameter sweeps on development data. This is a second precedent for asking a narrow question about a tool on a named subset rather than claiming a new benchmark-wide score.[7]

## 2. The closest population: publish Rust as Rust

Kabir Khandpur's May 2025 Multilingual launch report published the task-construction method, dataset and evaluation code, the SWE-agent/Claude 3.7 Sonnet setup and its $2.50 cap. Appendix B reports 128/300 overall and 25/43 on Rust; it also breaks out individual repositories. The author discusses small patches and limits on interpreting language differences. These numbers describe that agent and run. The 25/43 is not a baseline for a different model on our 36-issue holdout.[2]

The AlienKevin Hugging Face release is a more direct precedent for a *Rust-only artifact*: the dataset server lists three model splits, each with 43 rows. A dataset release is not evidence of peer review or leaderboard acceptance. Keep published trajectories, prior agents' outcomes and solution patches out of solver prompts, usage cards and pilot-selection decisions.[9]

## 3. Engineering report and downloadable evidence

Anthropic's January 2025 write-up on Claude 3.5 Sonnet on Verified printed the actual agent prompt and tool descriptions, including how Bash and the editor worked. The reported 49% was a system result. A reader could inspect the instructions instead of having to guess what “access to tools” meant. For us the analogous appendix is the exact common Rust instructions, the common CBM instructions, and the incremental Parseltongue card.[8]

The Rusta + Devscriptor authors released the predictions, grader reports and agent action histories for three model configurations on Multilingual. I downloaded their archive, verified its published SHA-256 (`2bcb258544b6eb6ccad04b839e4ce5d50091fe2818884015655c5c9d4b040584`), and counted 300 nonempty prediction records in each model's file. I read the archive README, not the task solutions, and did not rerun the grader. The README discloses that eight tasks had been tried with an earlier prompt and that test warm-up left outputs or caches which could identify relevant tests. That is a useful example of publishing a flaw; disclosure does not remove its effect. All three configurations used Devscriptor, so comparing their scores does not isolate the tool's value.[3]

## 4. The official leaderboard is a separate publication route

The SWE-bench experiments repository documents the public entry, system description, results, and links to predictions and logs. Its checklist asks for a report, the attempt/selection policy, safeguards against solution lookup, and no use of benchmark hints or grading-test knowledge. For a real Multilingual example, the mini-SWE-agent/Claude 4.5 Haiku entry identifies the agent version and links to logs and trajectories. Older entries can point to the benchmark's storage; new ones use submitter-hosted artifacts.[4][5][6]

There is an eligibility caveat. The notice dated November 18, 2025 describes Verified/Multilingual as accepting academic or research teams, open methods and peer-reviewed publications. The detailed text asks for a preprint or technical report and at least one author from an academic institution or established research lab. The general checklist's mention of a blog post does not override the split policy. Ask maintainers if formal eligibility matters. Publishing a standalone technical report does not require or imply an official leaderboard listing.[4][5]

## What I would copy for Parseltongue

Publish a standalone technical report plus a versioned artifact: the fixed 43-issue manifest (seven pilots, 36 holdouts), model and image pins, rendered prompts, per-issue submitted patches, official grader results, costs including indexing, and instructions for regrading. Lead with CBM versus CBM + Parseltongue: issues both resolved, only CBM resolved, only the combination resolved, and neither resolved. Keep grep as a secondary baseline. Release the table even if the main finding is a tie or a loss. Report pilot tuning, exclusions and infrastructure failures separately. No paper above tells us whether Parseltongue helps; that is the still-unrun experiment.

## Sources

[2] https://kabirk.com/multilingual — Kabir Khandpur, launch report and Appendix B.
[3] https://github.com/vladimirpesic/devscriptor-web/releases/tag/swe-bench-multilingual — Rusta + Devscriptor, release and downloadable README and prediction files.
[4] https://raw.githubusercontent.com/SWE-bench/experiments/40f164d5b8f1d249bf95a6df8b74b577fd8e519d/README.md — official repository and policy, pinned revision.
[5] https://raw.githubusercontent.com/SWE-bench/experiments/40f164d5b8f1d249bf95a6df8b74b577fd8e519d/checklist.md — official submission checklist, same revision.
[6] https://raw.githubusercontent.com/SWE-bench/experiments/40f164d5b8f1d249bf95a6df8b74b577fd8e519d/evaluation/multilingual/20260213_mini-v2.0.0a0_claude-4-5-haiku/metadata.yaml — actual Multilingual entry.
[7] https://proceedings.neurips.cc/paper_files/paper/2024/file/5a7c947568c1b1328ccc5230172e1e7c-Paper-Conference.pdf — Yang et al., SWE-agent, NeurIPS 2024.
[8] https://www.anthropic.com/research/swe-bench-sonnet — Anthropic, Verified engineering report.
[9] https://huggingface.co/datasets/AlienKevin/SWE-bench-Multilingual-trajectories — Rust trajectory dataset card.
[12] https://arxiv.org/pdf/2410.14684 — RepoGraph, author paper, Table 2 and Figure 3.
[16] https://openreview.net/pdf/17b5bd3fe056a5d51164cb5aff589e38a4b34ce3.pdf — RepoGraph, published ICLR 2025 paper (Figure 3).
