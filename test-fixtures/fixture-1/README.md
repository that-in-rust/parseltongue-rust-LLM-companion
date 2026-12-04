# Fixture 1 · The frozen itoa graph

Use Fixture 1 to check whether Parseltongue reproduces the accepted graph for `itoa` 1.0.18 at commit `af77385d0daf4d0e949e81f2588be2e44f69f086`. The `itoa/` and `expected-graph/` entries are relative links to the source and answer key used by the existing acceptance tests. [Pinned source](../../crates/parseltongue-cli-dispatcher-binary/tests/pinned-itoa-source-tree/src/) · [Expected graph and freeze records](../../docs/graph-producer/itoa-target-dataset/README.md)

For example, the `Default` and `Clone` implementations both call `Buffer::new()`. They appear as two sites with different owners and byte ranges. The answer key preserves that distinction even though both calls reach the same function. [Source](https://github.com/dtolnay/itoa/blob/af77385d0daf4d0e949e81f2588be2e44f69f086/src/lib.rs#L76-L91)

| Scope of Rust's `core` library | Frozen nodes | Relationship sites | Effect on call targets |
| --- | ---: | ---: | --- |
| `excluded` | 153 | 686 | 133 method calls into `core` retain their sites with unnamed targets. |
| `declarations` | 173 | 686 | The same 133 sites gain named targets from `core` declarations. |

## Check the answer key

From the repository root, run the five Python tests for the declarations dataset. They rebuild it from its frozen inputs, verify its digests and check that each expected external call target maps to its site.

```sh
python3 -m unittest discover -s test-fixtures/fixture-1/expected-graph \
  -p 'test_itoa_expected_declarations_graph.py' -v
```

To check the **producer** against this answer key, follow the two real-source graph equality tests in the [acceptance procedure](../../docs/graph-producer/SOP-itoa-full-item-graph-acceptance.md). For an independent compiler reading of the same Rust source, continue to [Fixture 2](../fixture-2/README.md).
