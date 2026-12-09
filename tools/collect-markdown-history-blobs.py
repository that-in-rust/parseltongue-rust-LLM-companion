#!/usr/bin/env python3
"""Collect distinct historical Markdown blobs reachable from remote branches, tags, and PR heads."""

import argparse
import json
import os
import re
import subprocess
import sys
import time
from collections import OrderedDict
from datetime import datetime, timezone
from pathlib import Path

SCAN_REF_PREFIX = "refs/markdown-history-scan"
DEFAULT_OUTPUT_DIR = ".markdown-history-blobs"
HEX40 = re.compile(r"^[0-9a-f]{40}$")


class CollectionError(RuntimeError):
    """The collection cannot continue without violating its coverage claims."""


def utc_now():
    return datetime.now(timezone.utc).isoformat()


def run_git(repo, args, check=True):
    completed = subprocess.run(
        ["git", "-C", str(repo), *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if check and completed.returncode != 0:
        stderr = completed.stderr.decode("utf-8", errors="replace").strip()
        raise CollectionError(f"git {' '.join(args)} failed with exit {completed.returncode}: {stderr}")
    return completed


def git_text(repo, args):
    return run_git(repo, args).stdout.decode("utf-8", errors="replace").strip()


def atomic_write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    os.replace(temporary, path)


def append_jsonl(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as stream:
        stream.write(json.dumps(value, sort_keys=True) + "\n")


def resolve_repository(path_value):
    supplied = Path(path_value).resolve()
    completed = subprocess.run(
        ["git", "-C", str(supplied), "rev-parse", "--show-toplevel"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if completed.returncode != 0:
        raise CollectionError(f"{supplied} is not inside a Git worktree")
    return Path(completed.stdout.decode("utf-8", errors="replace").strip()).resolve()


def resolve_output_directory(repo, output_value):
    output = Path(output_value)
    if not output.is_absolute():
        output = repo / output
    return output.resolve()


def ensure_output_is_git_ignored(repo, output):
    try:
        relative = output.relative_to(repo)
    except ValueError:
        return False
    common_dir_text = git_text(repo, ["rev-parse", "--git-common-dir"])
    common_dir = Path(common_dir_text)
    if not common_dir.is_absolute():
        common_dir = repo / common_dir
    info_dir = common_dir / "info"
    info_dir.mkdir(parents=True, exist_ok=True)
    exclude_path = info_dir / "exclude"
    pattern = "/" + relative.as_posix().rstrip("/") + "/"
    existing = exclude_path.read_text(encoding="utf-8", errors="replace") if exclude_path.exists() else ""
    lines = existing.splitlines()
    if pattern not in lines:
        with exclude_path.open("a", encoding="utf-8") as stream:
            if existing and not existing.endswith("\n"):
                stream.write("\n")
            stream.write(pattern + "\n")
    return True


def require_remote(repo, remote):
    remotes = git_text(repo, ["remote"]).splitlines()
    if remote not in remotes:
        raise CollectionError(f"remote {remote!r} does not exist; configured remotes: {remotes!r}")


def ensure_full_history(repo, remote, skip_fetch):
    if git_text(repo, ["rev-parse", "--is-shallow-repository"]) != "true":
        return False
    if skip_fetch:
        raise CollectionError("repository is shallow and --skip-fetch was supplied")
    print("repository is shallow; fetching full history first", flush=True)
    run_git(repo, ["fetch", "--unshallow", remote])
    return True


def ls_remote_refs(repo, remote, pattern, kind):
    completed = run_git(repo, ["ls-remote", remote, pattern])
    records = []
    for raw_line in completed.stdout.decode("utf-8", errors="replace").splitlines():
        if not raw_line.strip():
            continue
        try:
            object_id, refname = raw_line.split("\t", 1)
        except ValueError as error:
            raise CollectionError(f"malformed ls-remote line for {pattern}: {raw_line!r}") from error
        if refname.endswith("^{}"):
            continue
        if not HEX40.match(object_id):
            raise CollectionError(f"malformed object id in ls-remote line for {pattern}: {raw_line!r}")
        records.append({
            "kind": kind,
            "remote": remote,
            "remote_ref": refname,
            "tip_object_id": object_id,
        })
    return records


def discover_input_refs(repo, remote):
    refs = []
    refs.extend(ls_remote_refs(repo, remote, "refs/heads/*", "remote-branch"))
    refs.extend(ls_remote_refs(repo, remote, "refs/tags/*", "tag"))
    refs.extend(ls_remote_refs(repo, remote, "refs/pull/*/head", "pull-request-head"))
    if not refs:
        raise CollectionError(f"no branch, tag, or pull-request refs were visible on remote {remote!r}")
    for index, record in enumerate(refs):
        record["scan_ref"] = f"{SCAN_REF_PREFIX}/input-{index:06d}"
    return refs


def fetch_input_refs(repo, remote, refs, batch_size):
    for batch_start in range(0, len(refs), batch_size):
        batch = refs[batch_start:batch_start + batch_size]
        refspecs = [f"+{item['remote_ref']}:{item['scan_ref']}" for item in batch]
        print(f"fetching input refs {batch_start + 1}-{batch_start + len(batch)} of {len(refs)}", flush=True)
        run_git(repo, ["fetch", "--no-tags", remote, *refspecs])


def object_types(repo, object_ids):
    if not object_ids:
        return {}
    input_text = "\n".join(object_ids) + "\n"
    completed = subprocess.run(
        ["git", "-C", str(repo), "cat-file", "--batch-check"],
        input=input_text.encode("utf-8"),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if completed.returncode != 0:
        stderr = completed.stderr.decode("utf-8", errors="replace").strip()
        raise CollectionError(f"git cat-file --batch-check failed: {stderr}")
    result = {}
    for line in completed.stdout.decode("utf-8", errors="replace").splitlines():
        parts = line.split()
        if len(parts) >= 2 and HEX40.match(parts[0]):
            result[parts[0]] = parts[1]
    return result


def resolve_committish_tips(repo, refs):
    types_by_id = object_types(repo, [item["tip_object_id"] for item in refs])
    gaps = []
    for item in refs:
        object_id = item["tip_object_id"]
        item["tip_object_type"] = types_by_id.get(object_id, "missing")
        completed = run_git(repo, ["rev-parse", "--verify", f"{object_id}^{{commit}}"], check=False)
        if completed.returncode == 0:
            item["commit_id"] = completed.stdout.decode("ascii", errors="replace").strip()
        else:
            item["commit_id"] = None
            gaps.append({
                "kind": "unreadable-or-noncommittish-ref",
                "remote_ref": item["remote_ref"],
                "tip_object_id": object_id,
                "tip_object_type": item["tip_object_type"],
            })
    return gaps


def reachable_commit_trees(repo, commit_ids):
    unique_commit_ids = list(OrderedDict((commit_id, None) for commit_id in commit_ids).keys())
    completed = run_git(repo, [
        "rev-list",
        "--no-commit-header",
        "--format=%H%x00%T",
        *unique_commit_ids,
    ])
    commits = []
    trees = OrderedDict()
    for line in completed.stdout.splitlines():
        if not line:
            continue
        try:
            commit_raw, tree_raw = line.split(b"\x00", 1)
        except ValueError as error:
            raise CollectionError(f"malformed rev-list output line: {line!r}") from error
        commit_id = commit_raw.decode("ascii")
        tree_id = tree_raw.decode("ascii")
        if not HEX40.match(commit_id) or not HEX40.match(tree_id):
            raise CollectionError(f"malformed commit/tree ids in rev-list output: {line!r}")
        commits.append({"commit_id": commit_id, "tree_id": tree_id})
        if tree_id not in trees:
            trees[tree_id] = {"tree_id": tree_id, "first_commit_id": commit_id}
    return commits, list(trees.values())


def path_text(path_bytes):
    return path_bytes.decode("utf-8", errors="backslashreplace")


def enumerate_markdown_blobs(repo, trees, errors_path, progress_path):
    inventory = OrderedDict()
    occurrence_count = 0
    tree_count = 0
    for tree_index, tree_record in enumerate(trees, start=1):
        tree_id = tree_record["tree_id"]
        commit_id = tree_record["first_commit_id"]
        completed = run_git(repo, ["ls-tree", "-r", "-l", "-z", tree_id], check=False)
        if completed.returncode != 0:
            append_jsonl(errors_path, {
                "kind": "unreadable-tree",
                "tree_id": tree_id,
                "first_commit_id": commit_id,
                "stderr": completed.stderr.decode("utf-8", errors="replace").strip(),
            })
            continue
        tree_count += 1
        for entry in completed.stdout.split(b"\x00"):
            if not entry:
                continue
            try:
                header, path_bytes = entry.split(b"\t", 1)
            except ValueError:
                append_jsonl(errors_path, {
                    "kind": "malformed-ls-tree-entry",
                    "tree_id": tree_id,
                    "first_commit_id": commit_id,
                    "entry_hex": entry.hex(),
                })
                continue
            fields = header.split()
            if len(fields) != 4:
                continue
            mode = fields[0].decode("ascii", errors="replace")
            object_type = fields[1].decode("ascii", errors="replace")
            blob_id = fields[2].decode("ascii", errors="replace")
            size_text = fields[3].decode("ascii", errors="replace")
            if object_type != "blob" or mode not in {"100644", "100755"}:
                continue
            filename = path_bytes.rsplit(b"/", 1)[-1]
            if not filename.lower().endswith(b".md"):
                continue
            try:
                size_bytes = int(size_text)
            except ValueError:
                append_jsonl(errors_path, {
                    "kind": "malformed-blob-size",
                    "tree_id": tree_id,
                    "first_commit_id": commit_id,
                    "blob_id": blob_id,
                    "size_text": size_text,
                })
                continue
            occurrence_count += 1
            record = inventory.get(blob_id)
            if record is None:
                inventory[blob_id] = {
                    "blob_id": blob_id,
                    "size_bytes": size_bytes,
                    "first_commit_id": commit_id,
                    "first_tree_id": tree_id,
                    "first_path": path_text(path_bytes),
                    "first_path_hex": path_bytes.hex(),
                    "first_mode": mode,
                    "occurrences": 1,
                }
            else:
                record["occurrences"] += 1
        if tree_index % 50 == 0 or tree_index == len(trees):
            atomic_write_json(progress_path, {
                "phase": "enumerate-markdown-blobs",
                "updated_at": utc_now(),
                "trees_processed": tree_index,
                "trees_total": len(trees),
                "markdown_blobs_discovered": len(inventory),
                "markdown_occurrences_discovered": occurrence_count,
            })
    return list(inventory.values()), occurrence_count, tree_count


def blob_output_path(output_dir, blob_id):
    return output_dir / "blobs" / blob_id[:2] / f"{blob_id}.md"


def read_exact(stream, byte_count):
    chunks = []
    remaining = byte_count
    while remaining:
        chunk = stream.read(remaining)
        if not chunk:
            raise CollectionError(f"unexpected end of cat-file output with {remaining} bytes remaining")
        chunks.append(chunk)
        remaining -= len(chunk)
    return b"".join(chunks)


def export_blobs(repo, output_dir, inventory, batch_size, max_blobs, errors_path, progress_path):
    selected = inventory if max_blobs is None else inventory[:max_blobs]
    exported = 0
    reused = 0
    failed = 0
    process = subprocess.Popen(
        ["git", "-C", str(repo), "cat-file", "--batch"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        for index, record in enumerate(selected, start=1):
            blob_id = record["blob_id"]
            destination = blob_output_path(output_dir, blob_id)
            record["exported_path"] = str(destination.relative_to(output_dir))
            if destination.exists() and destination.stat().st_size == record["size_bytes"]:
                reused += 1
            else:
                try:
                    assert process.stdin is not None
                    assert process.stdout is not None
                    process.stdin.write((blob_id + "\n").encode("ascii"))
                    process.stdin.flush()
                    header = process.stdout.readline().decode("ascii", errors="replace").strip()
                    fields = header.split()
                    if len(fields) != 3 or fields[0] != blob_id or fields[1] != "blob":
                        raise CollectionError(f"unexpected cat-file header for {blob_id}: {header!r}")
                    size_bytes = int(fields[2])
                    if size_bytes != record["size_bytes"]:
                        raise CollectionError(
                            f"size mismatch for {blob_id}: inventory {record['size_bytes']}, object {size_bytes}"
                        )
                    data = read_exact(process.stdout, size_bytes)
                    terminator = process.stdout.read(1)
                    if terminator != b"\n":
                        raise CollectionError(f"missing cat-file terminator for {blob_id}")
                    destination.parent.mkdir(parents=True, exist_ok=True)
                    temporary = destination.with_name(destination.name + ".tmp")
                    temporary.write_bytes(data)
                    os.replace(temporary, destination)
                    exported += 1
                except Exception as error:
                    failed += 1
                    append_jsonl(errors_path, {
                        "kind": "blob-export-failed",
                        "blob_id": blob_id,
                        "error": str(error),
                    })
                    raise
            if index % batch_size == 0 or index == len(selected):
                atomic_write_json(progress_path, {
                    "phase": "export-blobs",
                    "updated_at": utc_now(),
                    "blobs_processed": index,
                    "blobs_total": len(selected),
                    "blobs_exported": exported,
                    "blobs_reused": reused,
                    "blob_failures": failed,
                })
    finally:
        if process.stdin is not None:
            try:
                process.stdin.close()
            except BrokenPipeError:
                pass
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
    return exported, reused, failed


def parse_args():
    parser = argparse.ArgumentParser(
        description="Collect every distinct Markdown blob reachable from remote branches, tags, and GitHub PR heads."
    )
    parser.add_argument("--repo", default=".", help="path inside the target repository (default: current directory)")
    parser.add_argument("--remote", default="origin", help="remote to scan (default: origin)")
    parser.add_argument("--output", default=DEFAULT_OUTPUT_DIR, help=f"output directory (default: {DEFAULT_OUTPUT_DIR})")
    parser.add_argument("--skip-fetch", action="store_true", help="use existing objects without fetching or unshallowing")
    parser.add_argument("--inventory-only", action="store_true", help="write metadata without exporting blob contents")
    parser.add_argument("--max-blobs", type=int, default=None, help="export at most this many blobs, for smoke tests")
    parser.add_argument("--fetch-batch-size", type=int, default=100, help="number of refs per git fetch invocation")
    parser.add_argument("--export-batch-size", type=int, default=250, help="number of blobs between progress checkpoints")
    return parser.parse_args()


def main():
    args = parse_args()
    started_at = utc_now()
    started_clock = time.monotonic()
    repo = resolve_repository(args.repo)
    output_dir = resolve_output_directory(repo, args.output)
    output_dir.mkdir(parents=True, exist_ok=True)
    ignored_locally = ensure_output_is_git_ignored(repo, output_dir)
    metadata_dir = output_dir / "metadata"
    metadata_dir.mkdir(parents=True, exist_ok=True)
    errors_path = metadata_dir / "errors.jsonl"
    progress_path = metadata_dir / "progress.json"
    if errors_path.exists():
        errors_path.unlink()

    require_remote(repo, remote := args.remote)
    unshallowed = False
    if not args.skip_fetch:
        unshallowed = ensure_full_history(repo, remote, args.skip_fetch)

    print(f"discovering refs on {remote}", flush=True)
    refs = discover_input_refs(repo, remote)
    if not args.skip_fetch:
        fetch_input_refs(repo, remote, refs, args.fetch_batch_size)
    ref_gaps = resolve_committish_tips(repo, refs)
    for gap in ref_gaps:
        append_jsonl(errors_path, gap)

    commit_ids = [item["commit_id"] for item in refs if item.get("commit_id")]
    print(f"walking commits reachable from {len(commit_ids)} committish refs", flush=True)
    commits, trees = reachable_commit_trees(repo, commit_ids)
    print(f"found {len(commits)} reachable commits and {len(trees)} distinct trees", flush=True)

    inventory, occurrence_count, readable_tree_count = enumerate_markdown_blobs(
        repo, trees, errors_path, progress_path
    )
    total_bytes = sum(item["size_bytes"] for item in inventory)
    print(f"found {len(inventory)} distinct Markdown versions across {occurrence_count} occurrences", flush=True)

    exported = reused = failed = 0
    if not args.inventory_only:
        print(f"exporting blobs under {output_dir / 'blobs'}", flush=True)
        exported, reused, failed = export_blobs(
            repo, output_dir, inventory, args.export_batch_size, args.max_blobs, errors_path, progress_path
        )

    for index, item in enumerate(refs):
        item["input_index"] = index
    atomic_write_json(metadata_dir / "refs.json", {
        "generated_at": utc_now(),
        "remote": remote,
        "refs": refs,
    })
    atomic_write_json(metadata_dir / "commits.json", {
        "generated_at": utc_now(),
        "commit_count": len(commits),
        "commits": commits,
    })
    atomic_write_json(metadata_dir / "trees.json", {
        "generated_at": utc_now(),
        "tree_count": len(trees),
        "trees": trees,
    })
    inventory_path = metadata_dir / "inventory.jsonl"
    temporary_inventory = inventory_path.with_name(inventory_path.name + ".tmp")
    with temporary_inventory.open("w", encoding="utf-8") as stream:
        for item in inventory:
            stream.write(json.dumps(item, sort_keys=True) + "\n")
    os.replace(temporary_inventory, inventory_path)

    finished_at = utc_now()
    ref_counts = {}
    for item in refs:
        ref_counts[item["kind"]] = ref_counts.get(item["kind"], 0) + 1
    summary = {
        "started_at": started_at,
        "finished_at": finished_at,
        "elapsed_seconds": round(time.monotonic() - started_clock, 3),
        "repository": str(repo),
        "remote": remote,
        "output_directory": str(output_dir),
        "output_git_ignored_locally": ignored_locally,
        "unshallowed_repository": unshallowed,
        "input_ref_count": len(refs),
        "input_ref_counts_by_kind": ref_counts,
        "committish_ref_count": len(commit_ids),
        "reachable_commit_count": len(commits),
        "distinct_tree_count": len(trees),
        "readable_tree_count": readable_tree_count,
        "distinct_markdown_blob_count": len(inventory),
        "markdown_occurrence_count": occurrence_count,
        "distinct_markdown_bytes": total_bytes,
        "inventory_only": args.inventory_only,
        "max_blobs": args.max_blobs,
        "blobs_exported": exported,
        "blobs_reused": reused,
        "blob_failures": failed,
        "gap_count": len(ref_gaps) + (len(trees) - readable_tree_count) + failed,
        "metadata": {
            "refs": "metadata/refs.json",
            "commits": "metadata/commits.json",
            "trees": "metadata/trees.json",
            "inventory": "metadata/inventory.jsonl",
            "errors": "metadata/errors.jsonl",
            "progress": "metadata/progress.json",
        },
    }
    atomic_write_json(metadata_dir / "summary.json", summary)
    print(json.dumps(summary, indent=2, sort_keys=True), flush=True)
    return 0 if summary["gap_count"] == 0 else 2


if __name__ == "__main__":
    try:
        sys.exit(main())
    except CollectionError as error:
        print(f"error: {error}", file=sys.stderr)
        sys.exit(1)
