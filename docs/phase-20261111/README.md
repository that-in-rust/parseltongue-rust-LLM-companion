# phase-20261111 — the earlier HLD phase, and two pins still in use

**This folder is history, except for two pin files that current code reads.** It cannot be
moved or renamed without a new freeze, because the frozen expected-graph builders in
[`graph-producer/itoa-target-dataset/`](../graph-producer/itoa-target-dataset/) name
`docs/phase-20261111/phase-one-benchmark-pin.json` in their own frozen bytes.

| File | Read by | Status |
|------|---------|--------|
| `parser-source-pin-manifest.json` | the mapper `main.rs` (`include_bytes!`, part of the generation digest), the `parseltongue-syntax-span-extractor` build script, a workspace dependency test | **in use** |
| `phase-one-benchmark-pin.json` | the itoa acceptance tests, the frozen expected-graph builders | **in use** |
| `corpus-source-pin-manifest.json`, `oracle-source-build-manifest.json`, `SPEC-phase-20261111-executable-requirements.md` | only the older five-repository scripts in [`tools/`](../../tools/) | history |
| everything else | nothing | history: the HLD-phase PRD, SOP, drafts, audit and benchmark |

The current producer documents are in [graph-producer](../graph-producer/).
