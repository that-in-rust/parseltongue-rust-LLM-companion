# tools

| File | Used by | Status |
|------|---------|--------|
| `parser-source-build-identity.rs` | the `build =` script of `parseltongue-syntax-span-extractor` | **in use** |
| `parser-const-closure-statements.patch`, `parser-source-fork-bundle.bundle` | named in `docs/phase-20261111/parser-source-pin-manifest.json`, whose bytes are part of the generation digest | **in use (pinned)** |
| `hld-current-qualification-runner.py`, `test_sop_qualification_runner.py`, `s3-prerequisite-evidence-intake.py`, `test_s3_prerequisite_evidence_intake.py` | the earlier five-repository qualification SOP | history; their tests still pass with `python3 -m unittest` from this folder |
| `corpus-*.py`, `parser-alignment-corpus-measurements.py`, `process-tree-*.py`, `adapt-macro-expansion-sources.py` | earlier corpus measurements | history |

These files stay here because the pin manifest and Cargo name their paths. The current
pipeline commands are in the root [README](../README.md).
