# demo01 · One slot, two jobs

[Watch the three-minute film](demo01.mp4) · [Captions](demo01.vtt) · [Three-file example](one-slot/) · [Captured commands and stdout](receipt.json)

A service has room for one job. The first job gets in, then is rejected. Does the next job get the slot? No Rust knowledge is required: think of a lock as a key that only one person can hold. The second job tries the lock instead of waiting, so its answer is observable.

| Time | What to look for |
|---|---|
| 0:00 | The question, all three files, and the early return with no handwritten unlock. |
| 0:51 | Codebase Memory MCP traces the worker back to `main`. Its one-hop trace recorded no outgoing calls here; that is not proof nothing runs on return. |
| 1:11 | Parseltongue indexes the same source; one target succeeds. Its offline `callees` query for the MIR owner `run_job` records `implicit_drop` on `MutexGuard` at the closing brace. |
| 1:50 | Run the original: first job rejected, next job accepted. |
| 2:06 | In an experimental copy, add `std::mem::forget(_ticket)` on the rejection path. Run again: first job rejected, next job busy. |
| 2:43 | The handoff: find the code, check the compiler evidence, test the consequence. |

The displayed terminal commands and stdout come from a real run; their reveal is paced for narration rather than presented as a speed benchmark. `tee` saves the tools’ full JSON. The `jq` filters print the caller and deduplicate identical displayed cleanup spans; they do not compute the underlying Rust relations. Two MIR rows can share the closing-brace span, so the film does **not** attribute one row to a particular branch. The paired executions check the ordinary early return, not panic, async cancellation, scheduling, or throughput. `_ticket` is a named binding holding the guard, not Rust’s discard pattern `_`.

## Run it

Rust’s standard library documents both parts of the test: dropping a [MutexGuard](https://doc.rust-lang.org/std/sync/struct.MutexGuard.html) unlocks its mutex; [mem::forget](https://doc.rust-lang.org/std/mem/fn.forget.html) prevents that value’s destructor from running.

Requirements: Codebase Memory MCP (filmed: 0.12.1), Parseltongue (1.9.0), Cargo/rustc (1.90.0 for the recording), Python 3, Bash, `jq`, and standard Unix utilities. No external Rust crates. From the checkout:

```sh
python3 docs/history/demo01/replay.py --pt /absolute/path/to/parseltongue
```

The published example is exactly `Cargo.toml`, `src/main.rs`, `src/worker.rs`. Builds and the deliberately broken copy are made in scratch, not there. The script prints its run directory; raw tool JSON, filters, generated `Cargo.lock`, build outputs and the control copy stay there. For Unix socket path limits, use `--parent /short/writable/directory`. Version changes can alter compiler owner names and spans; the replay fails if the expected evidence is missing. An empty answer is never counted as proof of a release.

## Re-render (optional)

On macOS with Pillow, `ffmpeg` (H.264/AAC) and the Samantha `say` voice installed:

```sh
python3 docs/history/demo01/render.py docs/history/demo01/receipt.json /short/writable/render-cache --out ./demo01.mp4
```

Rendering reads `story.json` and the actual replay receipt. The MP4 has ten chapters, narration and burned-in captions. A WebVTT file is also emitted alongside it. The existing mini-redis [59-second technical cut](../demo/README.md) is a separate, more detailed example.
