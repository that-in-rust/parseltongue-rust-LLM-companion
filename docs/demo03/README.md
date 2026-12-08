# demo03 · Ring a bell twice

One Rust file, two functions, no libraries to install for the example. The question: **we wrote `ring()` inside a loop, but who asks for the next item?**

## The whole program

```rust
fn ring() {
    println!("ding");
}

fn main() {
    for _ in [1, 2] {
        ring();
    }
}
```

Read it starting at `main`: **for each of the two items, ring the bell**. `fn` names a function. `ring()` runs it. `_` means we don’t need the item’s value. `println!("ding")` prints one line.

**To follow along:** In a terminal, create a disposable project. These commands assume Cargo, `codebase-memory-mcp`, and `jq` are installed. `jq` just makes the JSON output readable.

```sh
work=$(mktemp -d)
cargo new --quiet --bin --edition 2021 --vcs none "$work/two-bells"
cd "$work/two-bells"
```

Replace `src/main.rs` with the nine lines above. Run `cargo run --quiet --offline`. It prints:

```text
ding
ding
```

## 1. Codebase Memory MCP: “Which function does `main` call?”

First map the project, then follow the calls going **out of** `main` by one step:

```sh
codebase-memory-mcp cli index_repository --repo-path "$PWD" --mode full | jq -r .status
```
```text
indexed
```

```sh
codebase-memory-mcp cli trace_path --project "$PWD" \
  --function-name main --direction outbound --depth 1 --format json \
  | jq -r '.callees.groups[].rows[][0]'
```
```text
ring
```

That is the right answer if you want to change what the bell prints: **open `ring`**. You can stop here. The one-hop trace lists function names, not how many times the bell rang.

## 2. Parseltongue: “What does Rust do for the `for` line?”

Index the same program. `PT` points to the released executable on the demo machine; change that path if yours is elsewhere.

```sh
PT="$HOME/Downloads/parseltongue-v1.9.0-macos-arm64"
DB="$work/bells.duckdb"
"$PT" index --workspace . --output "$DB" --target-dir "$work/build" \
  | jq '{targets_succeeded, targets_failed}'
```
```json
{
  "targets_succeeded": 1,
  "targets_failed": []
}
```

Find `main` in that build. Save the name in `MAIN` rather than typing its compiler-generated identifier by hand:

```sh
MAIN=$("$PT" search --dataset-file-path "$DB" --query '::main' | jq -er '.matches | select(length == 1) | .[0]')
printf '%s\n' "$MAIN"
```
```text
two_bells[4c15]::main
```

The bracketed part can differ on your machine. Now ask for **the calls made by `main`**. The display keeps just the source line and short function name:

```sh
"$PT" callees --dataset-file-path "$DB" --entity "$MAIN" \
  | jq -r '.rows[] | "\(.file):\(.line_columns[0])  \(.target | split("::") | last)"'
```
```text
src/main.rs:6  into_iter
src/main.rs:6  next
src/main.rs:7  ring
```

**Line 7 is the call we wrote. Line 6 contains two calls we didn’t write.** `into_iter` gets the list ready to go through; `next` asks for another item. That’s how Rust implements this [`for` loop](https://doc.rust-lang.org/reference/expressions/loop-expr.html#iterator-loops). These are call *sites* in the build, not a count of executions.

**A quick check:** I replaced the loop with two separate `ring();` lines and indexed again. The program still printed `ding` twice. This time Parseltongue returned `ring` at line 6 and `ring` at line 7, with no `into_iter` or `next` in `main`. Same sound, different code underneath.

Tested with Codebase Memory MCP 0.12.1, Parseltongue 1.9.0 and rustc 1.90.0. The comparison is between these two commands on this program, not a claim about everything either tool can find.
