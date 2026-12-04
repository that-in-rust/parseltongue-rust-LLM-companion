#!/usr/bin/env bash
# Compile two downstream callers against the same unchanged itoa source.
set -euo pipefail
cd "$(dirname "$0")/../fixture-1/itoa"
build_dir=$(mktemp -d)
trap 'rm -rf "$build_dir"' EXIT
flags=(--edition=2021 --crate-type=rlib --target=x86_64-unknown-linux-gnu -Copt-level=0)
rustc "${flags[@]}" --crate-name=itoa -o "$build_dir/libitoa.rlib" src/lib.rs

for integer in u64 i16; do
    printf '#![no_std]\npub fn decimal(b: &mut itoa::Buffer, n: %s) -> &str { b.format(n) }\n' "$integer" |
        RUSTC_BOOTSTRAP=1 rustc "${flags[@]}" --crate-name=probe --extern "itoa=$build_dir/libitoa.rlib" \
            -Zprint-mono-items=yes --out-dir "$build_dir" - > "$build_dir/items"
    for item in "itoa::Buffer::format::<$integer>" "itoa::<impl itoa::private::Sealed for $integer>::write"; do
        grep -F "MONO_ITEM fn $item @@" "$build_dir/items" | cut -d@ -f1
    done
done
