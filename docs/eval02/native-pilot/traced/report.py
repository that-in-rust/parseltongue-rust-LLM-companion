"""Print one TSV row per archived or live repair trace."""

import argparse
import csv
import json
import sys
from collections import Counter
from pathlib import Path


def summarize(path):
    name = path.parent.name if path.name == "trace.jsonl" else path.stem
    counts = Counter()
    location = ""
    after_lookup = ""
    first_edit = ""
    step = 0
    status = "starting"
    tokens = 0
    for line in path.read_bytes().splitlines(keepends=True):
        if not line.endswith(b"\n"):
            break  # A live writer has not finished this event yet.
        event = json.loads(line)
        kind = event["event"]
        step = event.get("step", step)
        if kind == "model_start":
            status = "requesting model"
        elif kind == "tool_start":
            action = event["action"]
            status = " ".join(
                str(action[key]) for key in ("tool", "op") if key in action
            )
            if location and not after_lookup:
                after_lookup = f"{step} {status}"
        elif kind == "tool_end":
            tokens += event["total"]
            counts["tool_errors"] += int(not event["ok"])
            counts["nonzero_exits"] += sum(
                call["exit"] != 0 for call in event["subcalls"]
            )
            if compiler := event.get("evidence", {}).get("compiler"):
                row = compiler["row"]
                location = f"{step} {row['file_path']}:{row['line_start']}"
            if event["ok"] and event["tool"] in ("edit", "write") and not first_edit:
                first_edit = str(step)
        elif kind == "end":
            status = event["finish"]
            tokens = event["tokens"]
    return [
        name,
        step,
        location,
        after_lookup,
        first_edit,
        counts["tool_errors"],
        counts["nonzero_exits"],
        tokens,
        status,
    ]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("traces", type=Path, nargs="+")
    args = cli.parse_args()
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(
        [
            "run",
            "last_step",
            "compiler_row",
            "next_action",
            "first_edit",
            "rejected_actions",
            "nonzero_exits",
            "tokens",
            "status",
        ]
    )
    for trace in args.traces:
        writer.writerow(summarize(trace))
