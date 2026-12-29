"""First-turn instructions and evidence checks for the directed replication."""

import hashlib
import json
import re
from pathlib import Path

from native import CBM, run_box

SKILL = (
    Path(__file__).resolve().parents[3]
    / ".agents/skills/parseltongue-rust-navigation/SKILL.md"
)
DIRECTIVES = {
    "A": "Use only GNU grep for repository search. Before editing, find a relevant match with grep. Use the result to choose a source read or test.",
    "B": "Use only Codebase Memory MCP for repository search. Before editing, use cbm search_graph to find a relevant symbol. Use the result to choose a source read or test.",
    "C": "Use Codebase Memory MCP plus the Parseltongue compiler CLI for repository search. Before editing, find a relevant symbol with cbm search_graph, run pt index, then use pt lookup to inspect a compiler-backed call near an issue-related symbol or file. Use the result to choose a source read or test.",
}
GRAPH_EXAMPLE = 'For a structural lookup use {"tool":"cbm","op":"search_graph","args":{"name_pattern":".*YOUR_SYMBOL.*","limit":5}}.'
LOOKUP_EXAMPLE = 'Use {"tool":"pt","op":"index"} then {"tool":"pt","op":"lookup","symbol":"YOUR_SYMBOL_OR_FILE_FRAGMENT"}. lookup executes read-only SQL against v2_edges and returns the build, caller, callee and source line. Choose a related caller or source file if the exact name yields no rows. You may also use schema and sql directly.'
SHARED = (
    "Normal source reads, edits, builds and visible tests are available in all setups."
)


class AssignedNavigation:
    def __init__(self, session):
        self.s = session
        self.arm = session.a.arm
        self.evidence = {}
        self.configs = set()
        self.guide = ""

    def instructions(self):
        cue = DIRECTIVES[self.arm] + " " + SHARED
        if self.arm in "BC":
            cue += "\n" + GRAPH_EXAMPLE
        if self.arm == "C":
            cue += "\n" + LOOKUP_EXAMPLE
        return cue

    def first_turn(self):
        if self.arm in "BC":
            rc, _, err, _ = run_box(
                [CBM, "cli", "--quiet", "list_projects"], self.s.src, self.s.state
            )
            if rc:
                raise RuntimeError(
                    f"CBM startup check failed. Use a short absolute --work path. {err.strip()}"
                )
        if self.arm != "C":
            return "", {}
        skill = SKILL.read_text()
        rc, self.guide, _, seconds = run_box(
            [self.s.a.pt, "sop"], self.s.src, self.s.state, product=self.s.a.pt
        )
        if rc or not self.guide.strip():
            raise RuntimeError("Could not load the embedded Parseltongue SOP")
        receipt = {
            "skill_sha256": hashlib.sha256(skill.encode()).hexdigest(),
            "sop_sha256": hashlib.sha256(self.guide.encode()).hexdigest(),
            "sop_bytes": len(self.guide.encode()),
            "sop_seconds": round(seconds, 3),
            "delivery": "controller included skill and full SOP in first request",
        }
        return f"{skill}\n\n{self.guide}", receipt

    def missing(self):
        required = {"A": ("grep",), "B": ("symbol",), "C": ("symbol", "compiler")}[
            self.arm
        ]
        return [name for name in required if name not in self.evidence]

    def action(self, obj):
        tool = obj.get("tool")
        op = obj.get("op")
        if tool in ("edit", "write", "finish") and self.missing():
            raise ValueError(
                "Before editing or submitting, obtain: "
                + ", ".join(self.missing())
                + ". "
                + DIRECTIVES[self.arm]
            )
        if self.arm in "BC" and tool == "cbm" and op == "search_graph":
            obj = dict(obj, args=dict(obj.get("args", {}), format="json"))
            result = self.s.action(obj)
            if result.startswith("exit 0\n"):
                # stdout can be clipped for long queries; require a complete, nonempty result.
                try:
                    payload = json.loads(result.splitlines()[1])
                except (ValueError, IndexError):
                    return (
                        result
                        + "\nUse a smaller limit to inspect a complete symbol result."
                    )
                for group in payload.get("groups", []):
                    if group.get("rows") and group.get("file"):
                        self.evidence.setdefault(
                            "symbol",
                            {
                                "file": group["file"],
                                "row": group["rows"][0],
                                "query": obj["args"],
                            },
                        )
                        break
            return result
        if self.arm == "C" and tool == "pt" and op == "index":
            result = self.s.action(obj)
            if result.startswith("exit 0\n"):
                report = json.loads(self.s.last_stdout)
                if report.get("targets_succeeded", 0) > 0:
                    self.configs.update(
                        row["build_config"]
                        for row in report.get("build_coverage", [])
                        if row.get("evidence_source", "").startswith("rustc")
                    )
            return result
        if self.arm == "C" and tool == "pt" and op == "lookup":
            if not self.configs:
                raise ValueError("Run pt index for this checkout first.")
            symbol = obj.get("symbol", "")
            if not isinstance(symbol, str) or not re.fullmatch(
                r"[\w.:/-]{2,160}", symbol
            ):
                raise ValueError(
                    "Supply a symbol or a relative file fragment (at least two characters)."
                )
            sql = (
                "SELECT build_config,owner_short,target_short,file_path,line_start,evidence_source FROM v2_edges "
                "WHERE evidence_source IN ('rustc_thir','rustc_mir') AND file_path IS NOT NULL "
                "AND line_start > 0 AND ("
                + " OR ".join(
                    f"contains(lower({col}), lower('{symbol}'))"
                    for col in ("owner_short", "target_short", "file_path")
                )
                + ") ORDER BY build_config, file_path, line_start LIMIT 5"
            )
            result = self.s.action({"tool": "pt", "op": "sql", "query": sql})
            if result.startswith("exit 0\n"):
                rows = json.loads(self.s.last_stdout).get("rows", [])
                for row in rows:
                    if row["build_config"] in self.configs:
                        self.evidence.setdefault(
                            "compiler", {"query": symbol, "row": row}
                        )
                        break
            return result
        result = self.s.action(obj)
        if (
            self.arm == "A"
            and tool == "grep"
            and self.s.subcalls[-1]["exit"] == 0
            and result.strip()
            and result != "(no matches)"
        ):
            self.evidence.setdefault(
                "grep",
                {"pattern": obj["pattern"], "match": result.splitlines()[0][:350]},
            )
        return result
