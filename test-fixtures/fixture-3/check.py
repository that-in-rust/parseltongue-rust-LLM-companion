"""Verification suite for Fixture 3 (tokio-rs/mini-redis).

Every test uses Four-Word Naming Convention (test_verb_constraint_target_qualifier)
and fails closed on any digest, site-level, negative-assertion, or RA cross-check drift.
"""

import json
from pathlib import Path
import sys
import unittest

HERE = Path(__file__).resolve().parent
EXPECTED_DIR = HERE / "expected-dataset"
sys.path.insert(0, str(HERE))

import extract_oracle as oracle


class Fixture3DatasetTests(unittest.TestCase):
    def test_verify_pinned_source_digests(self) -> None:
        manifest = oracle.verify_source_digests()
        self.assertEqual(manifest["commit_sha"], "3d93b42bc363220f85af4fc9e1bebd35b588a4a3")
        self.assertEqual(manifest["src_rust_file_count"], 20)
        self.assertEqual(
            manifest["src_tree_sha256"],
            "ccc6091c3de11aae431857ad844847f0823a8e1d7ecd72ecaf69c452ad94b5fd",
        )
        self.assertTrue((EXPECTED_DIR / "manifest.json").exists())

    def test_extract_compiler_level1_calls(self) -> None:
        rows = oracle.extract_level1_calls_and_items()
        self.assertGreater(len(rows), 500)
        # Anchor: DbDropGuard::drop calls Db::shutdown_purge_task
        drop_calls = [
            r for r in rows
            if r["file"] == "src/db.rs"
            and "shutdown_purge_task" in r["callee"]
            and "drop" in r["owner"]
        ]
        self.assertTrue(drop_calls, "Missing compiler-resolved DbDropGuard::drop -> Db::shutdown_purge_task")
        frozen = [json.loads(line) for line in (EXPECTED_DIR / "l1-calls-and-items.jsonl").read_text().splitlines() if line.strip()]
        self.assertEqual(rows, frozen)

    def test_verify_otel_feature_delta(self) -> None:
        rows = oracle.extract_level1_calls_and_items()
        default_server = {
            (r["owner"], r["callee"], r["file"], tuple(r["line_columns"]))
            for r in rows if r["build_config"] == "default:bin:mini-redis-server"
        }
        otel_server = {
            (r["owner"], r["callee"], r["file"], tuple(r["line_columns"]))
            for r in rows if r["build_config"] == "otel:bin:mini-redis-server"
        }
        otel_only = otel_server - default_server
        self.assertTrue(
            any("opentelemetry" in c[1] or "tracing_opentelemetry" in c[1] for c in otel_only),
            "Expected otel-only calls in mini-redis-server under --features otel",
        )

    def test_extract_implicit_try_chains(self) -> None:
        rows = oracle.extract_level2_implicit_try()
        self.assertGreater(len(rows), 50)
        # Anchor: src/parse.rs has ? sites producing ParseError conversions
        parse_try = [r for r in rows if r["file"] == "src/parse.rs"]
        self.assertTrue(parse_try, "Missing implicit ? rows in src/parse.rs")
        # Anchor: src/connection.rs has ? sites converting io::Error -> Box<dyn Error + Send + Sync>
        conn_try = [r for r in rows if r["file"] == "src/connection.rs"]
        self.assertTrue(conn_try, "Missing implicit ? rows in src/connection.rs")
        frozen = [json.loads(line) for line in (EXPECTED_DIR / "l2-implicit-try.jsonl").read_text().splitlines() if line.strip()]
        self.assertEqual(rows, frozen)

    def test_extract_drop_unwind_edges(self) -> None:
        rows = oracle.extract_level2_drop_guards_vtables()
        drops = [r for r in rows if r["relation"] == "implicit_drop"]
        unwinds = [r for r in rows if r["relation"] == "unwind_cleanup"]
        self.assertGreater(len(drops), 50)
        self.assertGreater(len(unwinds), 50)
        # Anchor: shutdown_purge_task has unwind drop of MutexGuard while holding lock
        shutdown_unwind = [
            r for r in unwinds
            if "shutdown_purge_task" in r["owner"] and "MutexGuard" in r["target_type"]
        ]
        self.assertTrue(shutdown_unwind, "Missing MutexGuard unwind_cleanup in Db::shutdown_purge_task")
        frozen = [json.loads(line) for line in (EXPECTED_DIR / "l2-drop-guards-vtables.jsonl").read_text().splitlines() if line.strip()]
        self.assertEqual(rows, frozen)

    def test_verify_moved_guard_exclusion(self) -> None:
        rows = oracle.extract_level2_drop_guards_vtables()
        # Negative assertion: Notify::notify_one in Db::shutdown_purge_task (src/db.rs:283)
        # runs AFTER explicit drop(state) at line 282, so MutexGuard MUST NOT be live across it!
        live_at_notify = [
            r for r in rows
            if r["relation"] == "live_guard_at_call"
            and "shutdown_purge_task" in r["owner"]
            and "notify_one" in r["callee"]
        ]
        self.assertEqual(live_at_notify, [], "False positive: MutexGuard reported live across notify_one after drop(state)")
        # Positive assertion: MutexGuard IS live across deref_mut at src/db.rs:277 before drop(state)
        live_at_deref = [
            r for r in rows
            if r["relation"] == "live_guard_at_call"
            and "shutdown_purge_task" in r["owner"]
            and "deref_mut" in r["callee"]
        ]
        self.assertTrue(live_at_deref, "Missing live_guard_at_call for deref_mut while holding MutexGuard")
        # Explicit negative assertion row must be recorded in the dataset
        neg_rows = [
            r for r in rows
            if r["relation"] == "negative_guard_released_before_call"
            and "shutdown_purge_task" in r["owner"]
            and "notify_one" in r["callee"]
        ]
        self.assertTrue(neg_rows, "Missing explicit negative assertion row for drop(state) before notify_one")

    def test_extract_vtable_unsize_sites(self) -> None:
        rows = oracle.extract_level2_drop_guards_vtables()
        unsizes = [r for r in rows if r["relation"] == "vtable_unsize"]
        self.assertGreater(len(unsizes), 10)
        # Anchor: dyn Stream or dyn Error unsizing present in mini-redis
        self.assertTrue(
            any("dyn std::error::Error" in r["target_type"] or "dyn " in r["target_type"] for r in unsizes),
            "Missing dyn trait PointerCoercion(Unsize) rows",
        )

    def test_crosscheck_analyzer_diagnostic_alignment(self) -> None:
        ra = oracle.collect_ra_crosscheck()
        self.assertIn("1.100.0", ra["rust_analyzer_version"])
        self.assertGreater(ra["lsif_vertex_count"], 1000)
        # RA must confirm otel inactive_code regions in src/bin/server.rs under default features
        self.assertGreaterEqual(len(ra["otel_inactive_regions"]), 3)

    def test_verify_broken_overlay_cases(self) -> None:
        cases = oracle.build_broken_overlay_cases()
        self.assertEqual(len(cases["cases"]), 3)
        kinds = {c["fault_kind"] for c in cases["cases"]}
        self.assertEqual(kinds, {"syntax_error", "type_error", "borrowck_error"})
        for case in cases["cases"]:
            self.assertGreater(case["rustc_exit_code"], 0)
            if case["fault_kind"] in {"syntax_error", "type_error"}:
                self.assertGreater(case["ra_diagnostic_count"], 0)
            else:
                # Empirical proof: rustc catches borrowck E0382 while rust-analyzer emits 0 diagnostics
                self.assertIn("E0382", case["rustc_error_codes"])
                self.assertEqual(case["ra_diagnostic_count"], 0)
        frozen = json.loads((EXPECTED_DIR / "broken-overlay-cases.json").read_text())
        self.assertEqual(cases, frozen)


if __name__ == "__main__":
    unittest.main(verbosity=2)
