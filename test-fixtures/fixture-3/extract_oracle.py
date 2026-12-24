"""Independent compiler + rust-analyzer oracle for Fixture 3 (tokio-rs/mini-redis).

Follows Fixture 2's fail-closed discipline: extracts ground-truth Level 1, Level 2,
and broken-overlay facts directly from pinned rustc 1.100.0 THIR/MIR and cross-checks
against rust-analyzer 1.100.0 (LSIF + diagnostics). Zero Parseltongue code imported.
"""

from functools import lru_cache
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
from typing import Any

HERE = Path(__file__).resolve().parent
MINI_REDIS = HERE / "mini-redis"
EXPECTED_DIR = HERE / "expected-dataset"
SOURCE_JSON = HERE / "SOURCE.json"
RUSTC_COMMIT = "0ef1bc386059596dada8fb65b50425aab2ea637a"
TARGET = "x86_64-unknown-linux-gnu"
CARGO_TARGET_DIR = Path(os.environ.get("FIXTURE3_TARGET_DIR", "/tmp/fixture3-target"))

THIR_EVENT_RE = re.compile(
    r"^DefId\(\d+:\d+ ~ ([^\n]+)\):$"
    r"|^        Expr \{\n            kind: Call \{(.*?)^        \},$",
    re.MULTILINE | re.DOTALL,
)
THIR_FNDEF_RE = re.compile(
    r"^\n                ty: FnDef\(\n                    DefId\(\d+:\d+ ~ ([^\n]+)\),"
)
THIR_FNPTR_RE = re.compile(r"^\n                ty: FnPtr\(")
THIR_SPAN_RE = re.compile(
    r"^            span: (.+):(\d+):(\d+): (\d+):(\d+) \(#(\d+)\),$",
    re.MULTILINE,
)
THIR_HIR_RE = re.compile(
    r"^                from_hir_call: (true|false),$", re.MULTILINE
)

MIR_BODY_RE = re.compile(
    r"^fn ([^\n{]+)\{(.*?)^\}$", re.MULTILINE | re.DOTALL
)
MIR_LOCAL_RE = re.compile(
    r"^[ \t]+let (?:mut )?(_\d+): (.+?);[ \t]*(?://|$)", re.MULTILINE
)
MIR_BB_RE = re.compile(
    r"^    (bb\d+)( \(cleanup\))?: \{(.*?)^    \}$", re.MULTILINE | re.DOTALL
)
MIR_SPAN_COMMENT_RE = re.compile(
    r"// scope \d+ at ([^:\s]+):(\d+):(\d+): (\d+):(\d+)"
)


def _byte_offset(lines: list[str], line: int, col: int) -> int:
    idx = line - 1
    prefix = lines[idx][: col - 1]
    return sum(len(t.encode("utf-8")) for t in lines[:idx]) + len(prefix.encode("utf-8"))


@lru_cache(maxsize=1)
def _load_source_lines() -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for p in sorted((MINI_REDIS / "src").rglob("*.rs")):
        rel = p.relative_to(MINI_REDIS).as_posix()
        out[rel] = p.read_bytes().decode("utf-8").splitlines(keepends=True)
    return out


def _normalize_span(file_path: str, line: int, col: int, end_line: int, end_col: int) -> tuple[str, list[int] | None]:
    src_lines = _load_source_lines()
    if file_path in src_lines:
        lines = src_lines[file_path]
        return file_path, [_byte_offset(lines, line, col), _byte_offset(lines, end_line, end_col)]
    for marker in ("/library/core/src/", "/library/alloc/src/", "/library/std/src/"):
        if marker in file_path:
            return marker.lstrip("/") + file_path.split(marker, 1)[1], None
    if "/registry/src/" in file_path:
        return "registry/" + file_path.split("/registry/src/", 1)[1].split("/", 1)[-1], None
    return file_path, None


def verify_source_digests() -> dict[str, Any]:
    version_lines = subprocess.check_output(["rustc", "-vV"], text=True).splitlines()
    if f"commit-hash: {RUSTC_COMMIT}" not in version_lines:
        raise ValueError(f"Fixture 3 requires rustc 1.100.0 at {RUSTC_COMMIT}")

    pin = json.loads(SOURCE_JSON.read_text())
    cargo_toml_sha = hashlib.sha256((MINI_REDIS / "Cargo.toml").read_bytes()).hexdigest()
    cargo_lock_sha = hashlib.sha256((MINI_REDIS / "Cargo.lock").read_bytes()).hexdigest()
    if cargo_toml_sha != pin["cargo_toml_sha256"]:
        raise ValueError("Cargo.toml digest mismatch")

    src_files = sorted((MINI_REDIS / "src").rglob("*.rs"))
    if len(src_files) != pin["src_rust_file_count"]:
        raise ValueError(f"Expected {pin['src_rust_file_count']} src/*.rs files, found {len(src_files)}")
    h = hashlib.sha256()
    file_digests: dict[str, str] = {}
    for f in src_files:
        rel = f.relative_to(MINI_REDIS).as_posix()
        data = f.read_bytes()
        fsha = hashlib.sha256(data).hexdigest()
        file_digests[rel] = fsha
        h.update(f"{fsha}  {rel}\n".encode("utf-8"))
    tree_sha = h.hexdigest()
    if tree_sha != pin["src_tree_sha256"]:
        raise ValueError(f"src tree digest mismatch: {tree_sha} != {pin['src_tree_sha256']}")

    return {
        "fixture": "fixture-3",
        "name": pin["name"],
        "repository": pin["repository"],
        "commit_sha": pin["commit_sha"],
        "crate_version": pin["crate_version"],
        "rustc_version": version_lines,
        "target_triple": TARGET,
        "cargo_toml_sha256": cargo_toml_sha,
        "cargo_lock_sha256": cargo_lock_sha,
        "src_rust_file_count": len(src_files),
        "src_tree_sha256": tree_sha,
        "src_file_sha256": file_digests,
    }


@lru_cache(maxsize=16)
def collect_rustc_thir_and_mir(
    features_tuple: tuple[str, ...],
    target_kind: str,
    target_name: str | None = None,
) -> tuple[str, str]:
    base = [
        "cargo",
        "rustc",
        "--manifest-path",
        str(MINI_REDIS / "Cargo.toml"),
    ]
    if features_tuple:
        base.extend(["--features", ",".join(features_tuple)])
    if target_kind == "lib":
        base.append("--lib")
    elif target_kind == "bin":
        if not target_name:
            raise ValueError("target_name required for bin target")
        base.extend(["--bin", target_name])
    else:
        raise ValueError(f"Unsupported target_kind: {target_kind}")

    env = {
        **os.environ,
        "RUSTC_BOOTSTRAP": "1",
        "CARGO_TARGET_DIR": str(CARGO_TARGET_DIR),
    }
    thir = subprocess.check_output(
        base + ["--", "-Zunpretty=thir-flat"],
        text=True,
        stderr=subprocess.DEVNULL,
        env=env,
    )
    mir = subprocess.check_output(
        base + ["--", "-Zunpretty=mir", "-Zmir-include-spans"],
        text=True,
        stderr=subprocess.DEVNULL,
        env=env,
    )
    return thir, mir


def _parse_thir_calls(raw_thir: str, build_config: str) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    owner: str | None = None
    for ev in THIR_EVENT_RE.finditer(raw_thir):
        if ev[1] is not None:
            owner = ev[1]
            continue
        expr = ev[2]
        fndef = THIR_FNDEF_RE.match(expr)
        if fndef:
            callee = fndef[1]
            call_kind = "direct_fn_def"
        elif THIR_FNPTR_RE.match(expr):
            callee = "<fn_ptr>"
            call_kind = "indirect_fn_ptr"
        else:
            callee = "<closure_or_other>"
            call_kind = "other_callable"
        span = THIR_SPAN_RE.search(expr)
        hir = THIR_HIR_RE.search(expr)
        if not (owner and span and hir):
            raise ValueError(f"Malformed THIR call under {owner}: {expr[:120]}")
        file_raw, line, col, end_line, end_col, ctx = span.groups()
        norm_file, byte_range = _normalize_span(file_raw, int(line), int(col), int(end_line), int(end_col))
        rows.append(
            {
                "build_config": build_config,
                "owner": owner,
                "callee": callee,
                "call_kind": call_kind,
                "file": norm_file,
                "line_columns": [int(line), int(col), int(end_line), int(end_col)],
                "byte_range": byte_range,
                "syntax_context": int(ctx),
                "from_hir_call": hir[1] == "true",
                "evidence_source": "rustc_thir",
            }
        )
    if len(rows) != raw_thir.count("kind: Call {"):
        raise ValueError(f"THIR call count mismatch in {build_config}: {len(rows)} vs {raw_thir.count('kind: Call {')}")
    return rows


def extract_level1_calls_and_items() -> list[dict[str, Any]]:
    configs = [
        ((), "lib", None, "default:lib"),
        ((), "bin", "mini-redis-cli", "default:bin:mini-redis-cli"),
        ((), "bin", "mini-redis-server", "default:bin:mini-redis-server"),
        (("otel",), "bin", "mini-redis-server", "otel:bin:mini-redis-server"),
    ]
    all_rows: list[dict[str, Any]] = []
    for feats, kind, name, label in configs:
        thir, _ = collect_rustc_thir_and_mir(feats, kind, name)
        all_rows.extend(_parse_thir_calls(thir, label))
    return all_rows


def _extract_try_from_mir(mir: str, build_config: str) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for body_m in MIR_BODY_RE.finditer(mir):
        owner = body_m.group(1).strip().split("(")[0].strip()
        body = body_m.group(2)
        for line in body.splitlines():
            if "from_residual(" not in line:
                continue
            sp = MIR_SPAN_COMMENT_RE.search(line)
            if not sp:
                continue
            file_raw, l1, c1, l2, c2 = sp.groups()
            norm_file, byte_range = _normalize_span(file_raw, int(l1), int(c1), int(l2), int(c2))
            if not norm_file.startswith("src/"):
                continue
            call_expr = line.split("=", 1)[-1].split("->", 1)[0].strip()
            m_fr = re.search(r"<(.+?) as (?:std::ops::|core::ops::)?FromResidual<(.+?)>>::from_residual", call_expr)
            target_ty = m_fr.group(1) if m_fr else "unknown"
            residual_ty = m_fr.group(2) if m_fr else "unknown"
            rows.append(
                {
                    "build_config": build_config,
                    "relation": "implicit_try",
                    "owner": owner,
                    "file": norm_file,
                    "line_columns": [int(l1), int(c1), int(l2), int(c2)],
                    "byte_range": byte_range,
                    "from_residual_call": call_expr,
                    "target_return_type": target_ty,
                    "residual_type": residual_ty,
                    "evidence_source": "rustc_mir",
                }
            )
    return rows


def extract_level2_implicit_try() -> list[dict[str, Any]]:
    configs = [
        ((), "lib", None, "default:lib"),
        ((), "bin", "mini-redis-cli", "default:bin:mini-redis-cli"),
        ((), "bin", "mini-redis-server", "default:bin:mini-redis-server"),
    ]
    rows: list[dict[str, Any]] = []
    for feats, kind, name, label in configs:
        _, mir = collect_rustc_thir_and_mir(feats, kind, name)
        rows.extend(_extract_try_from_mir(mir, label))
    return rows


def _mir_argument_types(header: str) -> dict[str, str]:
    """Arguments are MIR locals without a corresponding let declaration."""
    opening = header.find("(_1: ")
    if opening == -1:
        return {}

    arguments = {}
    start = opening + 1
    depth = 0
    for pos, char in enumerate(header[start:], start):
        if depth == 0 and char in ",)":
            local, ty = header[start:pos].strip().split(": ", 1)
            arguments[local] = ty
            if char == ")":
                return arguments
            start = pos + 1
        elif char in "([{<":
            depth += 1
        elif char in ")]}" or (char == ">" and header[pos - 1] != "-"):
            depth -= 1
    raise ValueError(f"Unterminated MIR argument list: {header}")


def _extract_l2_mir_facts(mir: str, build_config: str) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for body_m in MIR_BODY_RE.finditer(mir):
        owner = body_m.group(1).strip().split("(")[0].strip()
        body = body_m.group(2)
        # The owner capture ends at the first brace, including a closure's {closure#N}.
        header = body_m.group(0).partition("\n")[0]
        locals_map = _mir_argument_types(header)
        for lm in MIR_LOCAL_RE.finditer(body):
            locals_map[lm.group(1)] = lm.group(2).strip()

        guard_locals = {loc for loc, ty in locals_map.items() if "MutexGuard" in ty}
        guard_live = False
        guard_released = False

        for bb_m in MIR_BB_RE.finditer(body):
            bb_name = bb_m.group(1)
            is_cleanup = bb_m.group(2) is not None
            bb_body = bb_m.group(3)

            for raw_line in bb_body.splitlines():
                line = raw_line.strip()
                sp = MIR_SPAN_COMMENT_RE.search(line)

                dm = re.match(r"^drop\((_\d+)\)", line)
                if dm and sp:
                    loc = dm.group(1)
                    file_raw, l1, c1, l2, c2 = sp.groups()
                    norm_file, byte_range = _normalize_span(file_raw, int(l1), int(c1), int(l2), int(c2))
                    if norm_file.startswith("src/"):
                        rows.append(
                            {
                                "build_config": build_config,
                                "relation": "unwind_cleanup" if is_cleanup else "implicit_drop",
                                "owner": owner,
                                "bb": bb_name,
                                "local": loc,
                                "target_type": locals_map.get(loc, "unknown"),
                                "file": norm_file,
                                "line_columns": [int(l1), int(c1), int(l2), int(c2)],
                                "byte_range": byte_range,
                                "evidence_source": "rustc_mir",
                            }
                        )

                if "PointerCoercion(Unsize" in line and sp:
                    file_raw, l1, c1, l2, c2 = sp.groups()
                    norm_file, byte_range = _normalize_span(file_raw, int(l1), int(c1), int(l2), int(c2))
                    if norm_file.startswith("src/"):
                        um = re.search(r" as (.+?) \(PointerCoercion\(Unsize", line)
                        target_ty = um.group(1).strip() if um else "unknown"
                        # A dyn inside a slice element does not supply the outer metadata.
                        is_trait_object = re.search(r"\bdyn\b", target_ty.partition("[")[0])
                        rows.append(
                            {
                                "build_config": build_config,
                                "relation": "vtable_unsize" if is_trait_object else "slice_unsize",
                                "owner": owner,
                                "bb": bb_name,
                                "target_type": target_ty,
                                "file": norm_file,
                                "line_columns": [int(l1), int(c1), int(l2), int(c2)],
                                "byte_range": byte_range,
                                "evidence_source": "rustc_mir",
                            }
                        )

                if guard_locals and not is_cleanup:
                    cm = re.match(r"^(_\d+) = (.+?) -> \[return:", line)
                    if cm:
                        lhs, rhs = cm.group(1), cm.group(2)
                        callee = rhs.split("(")[0].strip()
                        if lhs in guard_locals:
                            guard_live = True
                            continue
                        if "std::mem::drop" in callee and "MutexGuard" in callee:
                            guard_live = False
                            guard_released = True
                            continue
                        if sp:
                            file_raw, l1, c1, l2, c2 = sp.groups()
                            norm_file, byte_range = _normalize_span(file_raw, int(l1), int(c1), int(l2), int(c2))
                            if norm_file.startswith("src/"):
                                if guard_live:
                                    rows.append(
                                        {
                                            "build_config": build_config,
                                            "relation": "live_guard_at_call",
                                            "owner": owner,
                                            "bb": bb_name,
                                            "callee": callee,
                                            "guard_types": sorted({locals_map[g] for g in guard_locals}),
                                            "file": norm_file,
                                            "line_columns": [int(l1), int(c1), int(l2), int(c2)],
                                            "byte_range": byte_range,
                                            "evidence_source": "rustc_mir",
                                        }
                                    )
                                elif guard_released:
                                    rows.append(
                                        {
                                            "build_config": build_config,
                                            "relation": "negative_guard_released_before_call",
                                            "owner": owner,
                                            "bb": bb_name,
                                            "callee": callee,
                                            "file": norm_file,
                                            "line_columns": [int(l1), int(c1), int(l2), int(c2)],
                                            "byte_range": byte_range,
                                            "evidence_source": "rustc_mir",
                                        }
                                    )
    return rows


def extract_level2_drop_guards_vtables() -> list[dict[str, Any]]:
    configs = [
        ((), "lib", None, "default:lib"),
        ((), "bin", "mini-redis-server", "default:bin:mini-redis-server"),
    ]
    rows: list[dict[str, Any]] = []
    for feats, kind, name, label in configs:
        _, mir = collect_rustc_thir_and_mir(feats, kind, name)
        rows.extend(_extract_l2_mir_facts(mir, label))
    return rows


@lru_cache(maxsize=1)
def collect_ra_crosscheck() -> dict[str, Any]:
    ra_ver = subprocess.check_output(["rust-analyzer", "--version"], text=True).strip()
    lsif_out = subprocess.check_output(
        ["rust-analyzer", "lsif", str(MINI_REDIS), "--exclude-vendored-libraries"],
        text=True,
        stderr=subprocess.DEVNULL,
    )
    vertex_count = 0
    edge_count = 0
    doc_count = 0
    for line in lsif_out.splitlines():
        if not line.strip():
            continue
        obj = json.loads(line)
        if obj.get("type") == "vertex":
            vertex_count += 1
            if obj.get("label") == "document":
                doc_count += 1
        elif obj.get("type") == "edge":
            edge_count += 1

    diag_proc = subprocess.run(
        ["rust-analyzer", "diagnostics", str(MINI_REDIS)],
        text=True,
        capture_output=True,
        check=False,
    )
    diag_text = diag_proc.stdout + "\n" + diag_proc.stderr
    mini_prefix = str(MINI_REDIS) + "/"
    otel_regions = [
        line.strip().replace(mini_prefix, "")
        for line in diag_text.splitlines()
        if "src/bin/server.rs" in line and 'feature = "otel" is disabled' in line
    ]
    return {
        "rust_analyzer_version": ra_ver,
        "lsif_vertex_count": vertex_count,
        "lsif_edge_count": edge_count,
        "lsif_document_count": doc_count,
        "otel_inactive_regions": otel_regions,
    }


@lru_cache(maxsize=1)
def build_broken_overlay_cases() -> dict[str, Any]:
    fault_specs = [
        {
            "case_id": "B1-syntax-error-server",
            "fault_kind": "syntax_error",
            "target_file": "src/server.rs",
            "needle": "pub async fn run(listener: TcpListener, shutdown: impl Future) {",
            "replacement": "pub async fn run(listener: TcpListener, shutdown: impl Future) { let broken = (;",
            "expected_broken_file_evidence": "ra-hir",
            "expected_untouched_module_evidence": "prior-build",
            "expected_l2_status_in_broken_file": "unavailable",
        },
        {
            "case_id": "B2-type-error-cmd-get",
            "fault_kind": "type_error",
            "target_file": "src/cmd/get.rs",
            "needle": "pub fn key(&self) -> &str {",
            "replacement": "pub fn key(&self) -> &str { let _bad: usize = self.key.as_str();",
            "expected_broken_file_evidence": "ra-hir",
            "expected_untouched_module_evidence": "prior-build",
            "expected_l2_status_in_broken_file": "unavailable",
        },
        {
            "case_id": "B3-borrowck-error-db",
            "fault_kind": "borrowck_error",
            "target_file": "src/db.rs",
            "needle": "drop(state);",
            "replacement": "drop(state); let _use_after_move = state.shutdown;",
            "expected_broken_file_evidence": "ra-hir",
            "expected_untouched_module_evidence": "prior-build",
            "expected_l2_status_in_broken_file": "partial_or_unavailable",
        },
    ]

    results = []
    with tempfile.TemporaryDirectory(prefix="fixture3-broken-") as tmp:
        for spec in fault_specs:
            work = Path(tmp) / spec["case_id"]
            shutil.copytree(MINI_REDIS, work)
            tf = work / spec["target_file"]
            orig = tf.read_text()
            if spec["needle"] not in orig:
                raise ValueError(f"Needle not found in {spec['target_file']}")
            tf.write_text(orig.replace(spec["needle"], spec["replacement"], 1))

            env = {**os.environ, "CARGO_TARGET_DIR": str(CARGO_TARGET_DIR)}
            rc = subprocess.run(
                ["cargo", "check", "--manifest-path", str(work / "Cargo.toml"), "--lib"],
                text=True,
                capture_output=True,
                env=env,
                check=False,
            )
            err_codes = sorted(set(re.findall(r"error\[(E\d{4})\]", rc.stderr)))
            ra = subprocess.run(
                ["rust-analyzer", "diagnostics", str(work)],
                text=True,
                capture_output=True,
                check=False,
            )
            ra_out = ra.stdout + "\n" + ra.stderr
            ra_target_diags = [
                ln.strip()
                for ln in ra_out.splitlines()
                if spec["target_file"] in ln and ("Error" in ln or "Severity::Error" in ln or "error" in ln.lower())
            ]
            results.append(
                {
                    "case_id": spec["case_id"],
                    "fault_kind": spec["fault_kind"],
                    "target_file": spec["target_file"],
                    "rustc_exit_code": rc.returncode,
                    "rustc_error_codes": err_codes,
                    "ra_diagnostic_count": len(ra_target_diags),
                    "expected_broken_file_evidence": spec["expected_broken_file_evidence"],
                    "expected_untouched_module_evidence": spec["expected_untouched_module_evidence"],
                    "expected_l2_status_in_broken_file": spec["expected_l2_status_in_broken_file"],
                    "untouched_modules_must_retain_rustc_facts": True,
                }
            )
    return {"fixture": "fixture-3", "cases": results}


def _write_jsonl(path: Path, rows: list[dict[str, Any]]) -> str:
    content = "".join(json.dumps(r, sort_keys=True) + "\n" for r in rows)
    path.write_text(content)
    return hashlib.sha256(content.encode("utf-8")).hexdigest()


def freeze_all_datasets() -> dict[str, Any]:
    EXPECTED_DIR.mkdir(parents=True, exist_ok=True)
    manifest = verify_source_digests()
    l1 = extract_level1_calls_and_items()
    l2_try = extract_level2_implicit_try()
    l2_mir = extract_level2_drop_guards_vtables()
    ra = collect_ra_crosscheck()
    broken = build_broken_overlay_cases()

    l1_sha = _write_jsonl(EXPECTED_DIR / "l1-calls-and-items.jsonl", l1)
    l2_try_sha = _write_jsonl(EXPECTED_DIR / "l2-implicit-try.jsonl", l2_try)
    l2_mir_sha = _write_jsonl(EXPECTED_DIR / "l2-drop-guards-vtables.jsonl", l2_mir)
    broken_text = json.dumps(broken, indent=2, sort_keys=True) + "\n"
    (EXPECTED_DIR / "broken-overlay-cases.json").write_text(broken_text)
    broken_sha = hashlib.sha256(broken_text.encode("utf-8")).hexdigest()

    manifest["rust_analyzer_crosscheck"] = ra
    manifest["datasets"] = {
        "l1-calls-and-items.jsonl": {"rows": len(l1), "sha256": l1_sha},
        "l2-implicit-try.jsonl": {"rows": len(l2_try), "sha256": l2_try_sha},
        "l2-drop-guards-vtables.jsonl": {"rows": len(l2_mir), "sha256": l2_mir_sha},
        "broken-overlay-cases.json": {"cases": len(broken["cases"]), "sha256": broken_sha},
    }
    (EXPECTED_DIR / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    return manifest


if __name__ == "__main__":
    m = freeze_all_datasets()
    print(json.dumps(m["datasets"], indent=2))
