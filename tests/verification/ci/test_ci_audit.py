"""Exercise the release gate with missing, stale and contradictory evidence."""
from contextlib import redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "scripts"))
import ci_audit as audit


class EvidenceTests(unittest.TestCase):
    identity = {"commit": "a" * 40, "run_id": "17", "run_attempt": "2"}

    def setUp(self):
        workspace = tempfile.TemporaryDirectory()
        self.addCleanup(workspace.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(workspace.name)
        audit.REPORTS.mkdir(parents=True)

    def write(self, path, value):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(value))

    def test_commit_run_and_attempt_are_checked(self):
        audit.same_run(self.identity, self.identity)
        for key in self.identity:
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, key):
                audit.same_run({**self.identity, key: "old"}, self.identity)
        with patch.object(audit.subprocess, "run") as git:
            git.return_value.returncode = 0
            git.return_value.stdout = "b" * 40
            with self.assertRaisesRegex(ValueError, "HEAD"):
                audit.checkout(self.identity)

    def test_native_selection_is_compared_by_name(self):
        listing = audit.REPORTS / "cargo-test-list.txt"
        execution = audit.REPORTS / "cargo-test.txt"
        listing.write_text("gas: test\n")
        execution.write_text("test gas ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; "
                             "0 measured; 0 filtered out; finished in 0.01s\n")
        manifest = {**self.identity, "native_status": "passed", "rust_tests_passed": 1,
                    "cargo_test_sha256": audit.digest(execution), "cargo_test_list_sha256": audit.digest(listing)}
        self.write(audit.REPORTS / "validation.json", manifest)
        self.assertIn("1 native", audit.native(self.identity))
        listing.write_text("other: test\n")
        with self.assertRaisesRegex(ValueError, "logs changed"):
            audit.native(self.identity)
        self.write(audit.REPORTS / "validation.json", {**manifest, "cargo_test_list_sha256": audit.digest(listing)})
        with self.assertRaisesRegex(ValueError, "other"):
            audit.native(self.identity)

    def test_collected_files_must_exist_and_match_the_record(self):
        report = audit.REPORTS / "contracts.json"
        for path in audit.required_files():
            self.write(path, {**self.identity, "status": "passed"} if path == report else {})
        manifest = {**self.identity, "status": "passed",
                    "evidence": {str(path): audit.digest(path) for path in audit.required_files()}}
        self.write(audit.REPORTS / "validation.json", manifest)
        self.assertIn("required files", audit.collected(self.identity))
        coverage = audit.REPORTS / "coverage.lcov"
        coverage.write_text("changed")
        with self.assertRaisesRegex(ValueError, "coverage.lcov"):
            audit.collected(self.identity)
        coverage.unlink()
        with self.assertRaises(FileNotFoundError):
            audit.collected(self.identity)

    def test_missing_relation_or_vacuous_proof_is_rejected(self):
        proof = {"premises": "sat", "counterexample": "unsat", "contradictory_premises": "rejected"}
        with patch.object(audit, "inventory", return_value=[{"proof": "gas"}]):
            self.assertIn("1 exact-real", audit.formal({"exact_real": {"gas": proof}}))
            with self.assertRaisesRegex(ValueError, "solver"):
                audit.formal({"exact_real": {"gas": {**proof, "premises": "unsat"}}})
        with patch.object(audit, "inventory", return_value=[{"ids": "gas.volume gas.pressure"}]):
            with self.assertRaisesRegex(ValueError, "catalog"):
                audit.catalog({"catalog": {}})
        with patch.object(audit, "inventory", return_value=[{"id": "force"}]):
            with self.assertRaisesRegex(ValueError, "mutant"):
                audit.physical_mutation({"rust_mutants": {"force": {"status": "timeout"}}})

    def test_skipped_internal_test_and_excessive_mesh_error_fail(self):
        spec = {"id": "water", "proof": "-", "test": "water_balance"}
        with patch.object(audit, "inventory", return_value=[spec]):
            with self.assertRaisesRegex(ValueError, "water"):
                audit.internals({"internal": [{**spec, "status": "not_run"}]})
        reference = {"status": "tested", "samples": 2, "absolute_budgets": {"T": 0.01},
                     "max_abs_error": {"T": 0.005}, "max_mesh_difference": {"T": 0.002}}
        with self.assertRaisesRegex(ValueError, "budget for T"):
            audit.cooling({"cooling_reference": reference})

    def test_rebuild_requires_both_a_successful_step_and_the_archive(self):
        with patch.dict(os.environ, {"STIRLING_PACKAGE_RESULT": "skipped"}):
            with self.assertRaisesRegex(ValueError, "skipped"):
                audit.package()
        with patch.dict(os.environ, {"STIRLING_PACKAGE_RESULT": "success"}):
            with self.assertRaises(FileNotFoundError):
                audit.package()
            archive = Path("release/stirling-sources.zip")
            archive.parent.mkdir()
            archive.write_bytes(b"rebuilt artifact")
            self.assertIn(audit.digest(archive), audit.package())

    def seed_fuzz(self, target):
        seed = Path("temp/fuzz-local/corpus") / target / "seed"
        seed.parent.mkdir(parents=True)
        seed.write_bytes(b"abc")
        report = {**self.identity, "target": target, "status": "passed", "exit_code": 0,
                  "requested_runs": 20000, "completed_runs": 20000, "versions": {"rustc": "x", "clang": "y"},
                  "final_corpus": {str(seed): audit.digest(seed)}}
        log = audit.REPORTS / ("fuzz.txt" if target == "engine" else "fuzz-calibration.txt")
        log.write_text("Done 20000 runs in 1 second(s)\n")
        self.write(audit.REPORTS / f"fuzz-{target}.json", {**report, "log_sha256": audit.digest(log)})
        return seed, log

    def test_fuzz_requires_completed_budget_and_original_corpus(self):
        seed, log = self.seed_fuzz("engine")
        self.assertIn("20000 runs", audit.fuzz(self.identity, "clang", "engine", 20000))
        with self.assertRaisesRegex(ValueError, "budget"):
            audit.fuzz(self.identity, "clang", "engine", 200000)
        seed.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "corpus"):
            audit.fuzz(self.identity, "clang", "engine", 20000)
        log.write_text("Done 400 runs in 1 second(s)\n")
        with self.assertRaisesRegex(ValueError, "fuzz log"):
            audit.fuzz(self.identity, "clang", "engine", 20000)
        report = audit.REPORTS / "fuzz-engine.json"
        self.write(report, {**audit.read_json(report), "log_sha256": audit.digest(log)})
        with self.assertRaisesRegex(ValueError, "budget"):
            audit.fuzz(self.identity, "clang", "engine", 20000)

    def test_missing_second_target_fails_and_remains_visible(self):
        self.seed_fuzz("engine")
        env = {"GITHUB_SHA": self.identity["commit"], "GITHUB_RUN_ID": "17", "GITHUB_RUN_ATTEMPT": "2",
               "GITHUB_STEP_SUMMARY": "summary.md", "STIRLING_FUZZ_RUNS": "20000"}
        with (patch.dict(os.environ, env), patch.object(sys, "argv", ["ci_audit.py", "clang"]),
              patch.object(audit, "checkout", return_value="Run 17, attempt 2"), redirect_stdout(StringIO())):
            self.assertEqual(audit.main(), 1)
            result = audit.read_json(audit.REPORTS / "ci-audit.json")
            self.assertEqual(result["checks"]["Fuzz calibration"]["status"], "missing")
            self.assertEqual(result["checks"]["Fuzz engine"]["status"], "passed")
            self.assertIn("| Fuzz calibration | missing |", Path("summary.md").read_text())
            self.seed_fuzz("calibration")
            self.assertEqual(audit.main(), 0)

    def test_generic_mutants_count_only_completed_campaigns(self):
        directory = Path("temp/mutation/mutants.out")
        selected = [{"name": "a"}, {"name": "b"}]
        self.write(directory / "mutants.json", selected)
        result = {"total_mutants": 2, "caught": 1, "unviable": 1, "success": 0, "missed": 0,
                  "timeout": 0, "outcomes": [{"scenario": "Baseline", "summary": "Success"},
                                             {"scenario": {"Mutant": selected[0]}, "summary": "CaughtMutant"},
                                             {"scenario": {"Mutant": selected[1]}, "summary": "Unviable"}]}
        self.write(directory / "outcomes.json", result)
        with patch.dict(os.environ, {"STIRLING_MUTATION_RESULT": "success"}):
            self.assertIn("1 unviable", audit.generic_mutation())
            timed_out = [*result["outcomes"][:2], {**result["outcomes"][2], "summary": "Timeout"}]
            self.write(directory / "outcomes.json", {**result, "unviable": 0, "timeout": 1, "outcomes": timed_out})
            with self.assertRaisesRegex(ValueError, "1 timeout"):
                audit.generic_mutation()
            self.write(directory / "outcomes.json", {**result, "total_mutants": 1})
            with self.assertRaisesRegex(ValueError, "Incomplete"):
                audit.generic_mutation()
            self.write(directory / "outcomes.json", result)
            self.write(directory / "mutants.json", [selected[1], selected[1]])
            with self.assertRaisesRegex(ValueError, "identities"):
                audit.generic_mutation()


if __name__ == "__main__":
    unittest.main()
