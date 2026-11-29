"""Check the required evidence for one GitHub Actions job before releasing its artifact."""
import argparse
from collections import Counter
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

REPORTS = Path("temp/reports/validation")
CONTRACTS = Path("tests/verification/contracts")
BROWSERS = Path("temp/reports/browser")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
    return result.hexdigest()


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def inventory(name):
    with (CONTRACTS / name).open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream, delimiter="\t"))


def same_run(report, identity):
    for field, expected in identity.items():
        require(expected and report.get(field) == expected, f"Missing or mismatched {field}")


def checkout(identity):
    result = subprocess.run(["git", "rev-parse", "--verify", "HEAD"], capture_output=True, text=True)
    require(result.returncode == 0 and result.stdout.strip() == identity["commit"],
            "Checked-out HEAD differs from the Actions revision")
    return f"Run {identity['run_id']}, attempt {identity['run_attempt']}"


def required_files():
    files = [REPORTS / name for name in (
        "cargo-test.txt", "cargo-test-list.txt", "ci-audit-tests.txt", "contracts.json", "fuzz.txt", "fuzz-calibration.txt",
        "fuzz-engine.json", "fuzz-calibration.json", "coverage.lcov", "coverage-native.txt",
        "licenses.txt", "dependencies.json", "experiment.csv", "canvas-mock.json", "lighthouse.json",
    )]
    files.append(Path("temp/reports/review/pixel-equivalence.json"))
    for browser in ("chrome", "firefox"):
        files.extend(BROWSERS / f"{browser}-{name}.json" for name in (
            "startup", "baseline-performance", "performance",
            "390-accessibility", "1280-accessibility",
        ))
    return files


def collected(identity):
    manifest = read_json(REPORTS / "validation.json")
    same_run(manifest, identity)
    require(manifest["status"] == "passed", "Native or physical audit did not complete")
    require(matrix(identity)["status"] == "passed", "Physical contract campaign did not pass")
    files = required_files()
    for path in files:
        require(path.stat().st_size > 0 and manifest["evidence"].get(str(path)) == digest(path),
                f"Missing, empty or changed evidence: {path}")
    return f"{len(files)} required files match the collected SHA-256 digests"


def native(identity):
    manifest = read_json(REPORTS / "validation.json")
    same_run(manifest, identity)
    path = REPORTS / "cargo-test.txt"
    listing = REPORTS / "cargo-test-list.txt"
    require(manifest["cargo_test_sha256"] == digest(path)
            and manifest["cargo_test_list_sha256"] == digest(listing), "Native suite or its logs changed")
    execution = path.read_text()
    failures = re.findall(r"^test (.+) \.\.\. FAILED$", execution, re.M)
    require(manifest["native_status"] == "passed" and not failures,
            "Native test run failed: " + (", ".join(failures) or "see cargo-test.txt and cargo-test-list.txt"))
    planned = Counter(re.findall(r"^(.+): test$", listing.read_text(), re.M))
    observed = Counter(re.findall(r"^test (.+) \.\.\. ok$", execution, re.M))
    require(planned == observed, f"Native test names differ: missing {list((planned - observed).elements())}, "
            f"unexpected {list((observed - planned).elements())}")
    suites = re.findall(r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; "
                        r"\d+ measured; (\d+) filtered out;", execution, re.M)
    passed = sum(int(row[0]) for row in suites)
    require(passed > 0 and passed == manifest["rust_tests_passed"] == planned.total()
            and all(int(n) == 0 for row in suites for n in row[1:]),
            "Native log has missing, failed, ignored or filtered tests")
    return f"{passed} native tests"


def matrix(identity):
    report = read_json(REPORTS / "contracts.json")
    same_run(report, identity)
    return report


def auditor_tests():
    log = (REPORTS / "ci-audit-tests.txt").read_text()
    ran = re.search(r"^Ran (\d+) tests? in ", log, re.M)
    passed = len(re.findall(r"^test_.* \.\.\. ok$", log, re.M))
    require(ran and int(ran[1]) == passed and passed > 0 and log.rstrip().endswith("\nOK"),
            "Missing or incomplete evidence-checker regression tests")
    return f"{passed} evidence-checker regression tests"


def catalog(report):
    ids = {key for row in inventory("catalog.tsv") for key in row["ids"].split()}
    rows = report["catalog"]
    require(ids and rows.keys() == ids and all(r["status"] == "tested" and r["samples"] > 0
                                       and r["mutant_status"] == "detected" for r in rows.values()),
            "Incomplete catalog comparisons or surviving formula mutants")
    return f"{len(ids)} relations and {len(ids)} detected formula mutants"


def internals(report):
    specs = {r["id"]: r for r in inventory("internal.tsv")}
    rows = report["internal"]
    require(specs and len(rows) == len(specs) and {r["id"] for r in rows} == specs.keys(),
            "Internal contract inventory differs from the results")
    for row in rows:
        spec = specs[row["id"]]
        require(row["test"] == spec["test"] and row["proof"] == spec["proof"],
                f"Unexpected verification strategy for {row['id']}")
        if spec["test"] != "-":
            require(row["status"] == "tested", f"Missing Rust or numerical test for {row['id']}")
        else:
            require(spec["proof"] in report["exact_real"], f"Missing proof for {row['id']}")
    return f"{len(rows)} internal contracts"


def formal(report):
    ids = {row["proof"] for row in inventory("internal.tsv")} - {"-"}
    proofs = report["exact_real"]
    expected = {"premises": "sat", "counterexample": "unsat", "contradictory_premises": "rejected"}
    require(ids and proofs.keys() == ids and all(result == expected for result in proofs.values()),
            "Missing proof, unexpected solver answer or undetected contradictory premises")
    return f"{len(ids)} exact-real proofs and {len(ids)} negative controls"


def cooling(report):
    result = report["cooling_reference"]
    budgets = result["absolute_budgets"]
    require(result["status"] == "tested" and result["samples"] > 0 and budgets
            and result["max_abs_error"].keys() == result["max_mesh_difference"].keys() == budgets.keys(),
            "Incomplete independent cooling reference")
    for key, budget in budgets.items():
        require(0 <= result["max_abs_error"][key] <= budget
                and 0 <= result["max_mesh_difference"][key] <= budget / 10,
                f"Cooling reference exceeds the budget for {key}")
    return f"{result['samples']} observations, {result['precision_digits']} decimal digits"


def physical_mutation(report):
    ids = {row["id"] for row in inventory("mutants.tsv")}
    results = report["rust_mutants"]
    require(ids and results.keys() == ids and all(r["status"] == "detected" for r in results.values()),
            "Missing, surviving or inconclusive Rust mutant")
    return f"{len(ids)} detected Rust mutants"


def fuzz(identity, backend, target, budget):
    report = read_json(REPORTS / f"fuzz-{target}.json")
    same_run(report, identity)
    log = REPORTS / ("fuzz.txt" if target == "engine" else "fuzz-calibration.txt")
    require(report["log_sha256"] == digest(log), f"Changed {target} fuzz log")
    match = re.search(r"^Done (\d+) runs in ", log.read_text(), re.M)
    require(report["target"] == target and report["status"] == "passed" and report["exit_code"] == 0
            and report["requested_runs"] == budget and match
            and int(match[1]) == report["completed_runs"] >= budget,
            f"Missing completed {target} fuzz campaign or wrong run budget")
    version = "clang" if backend == "clang" else "cargo_fuzz"
    require(report["versions"][version] and report["versions"]["rustc"], "Missing tool versions")
    base = Path("temp/fuzz-local" if backend == "clang" else "temp/verification/fuzz")
    corpus = {str(p): digest(p) for p in (base / "corpus" / target).iterdir() if p.is_file()}
    require(corpus and corpus == report["final_corpus"], f"Missing or changed corpus for {target}")
    return f"{match[1]} runs, {len(corpus)} corpus files"


def package():
    outcome = os.environ["STIRLING_PACKAGE_RESULT"]
    require(outcome == "success", f"Clean archive rebuild: {outcome}")
    return f"Rebuilt release/stirling-sources.zip, SHA-256 {digest(Path('release/stirling-sources.zip'))}"


def generic_mutation():
    directory = Path("temp/mutation/mutants.out")
    selected = read_json(directory / "mutants.json")
    result = read_json(directory / "outcomes.json")
    categories = {"caught": "CaughtMutant", "missed": "MissedMutant", "unviable": "Unviable",
                  "timeout": "Timeout", "success": "Success"}
    total = result["total_mutants"]
    detail = ", ".join(f"{result[key]} {key}" for key in categories)
    require(total > 0 and len(selected) == total == sum(result[key] for key in categories)
            and len(result["outcomes"]) == total + 1,
            f"Incomplete campaign: {total} of {len(selected)} mutants, {detail}")
    outcomes = result["outcomes"]
    baseline = [o for o in outcomes if o["scenario"] == "Baseline"]
    require(len(baseline) == 1 and baseline[0]["summary"] == "Success", "Missing successful baseline")
    observed = Counter(json.dumps(o["scenario"]["Mutant"], sort_keys=True)
                       for o in outcomes if o["scenario"] != "Baseline")
    require(observed == Counter(json.dumps(m, sort_keys=True) for m in selected),
            "Mutant identities differ from the selected inventory")
    summaries = Counter(o["summary"] for o in outcomes if o["scenario"] != "Baseline")
    require(all(result[key] == summaries[value] for key, value in categories.items()),
            "Mutation totals differ from individual outcomes")
    outcome = os.environ["STIRLING_MUTATION_RESULT"]
    require(outcome == "success" and result["caught"] > 0 and result["missed"] == result["timeout"] == 0,
            f"cargo-mutants {outcome}: {detail}")
    return f"{total} mutants: {detail}. Outcomes SHA-256 {digest(directory / 'outcomes.json')}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("job", choices=["clang", "validation", "mutation"])
    job = parser.parse_args().job
    identity = {k: os.environ[v] for k, v in (("commit", "GITHUB_SHA"), ("run_id", "GITHUB_RUN_ID"),
                                               ("run_attempt", "GITHUB_RUN_ATTEMPT"))}
    checks = {"Checked-out revision": lambda: checkout(identity)}
    if job == "validation":
        checks.update({"Collected evidence": lambda: collected(identity), "Evidence checker": auditor_tests,
                       "Native workspace": lambda: native(identity)})
        for name, check in (("Catalog and formula mutants", catalog), ("Internal contracts", internals),
                            ("Z3 and vacuity controls", formal), ("Independent RK4", cooling),
                            ("Physical Rust mutants", physical_mutation)):
            checks[name] = lambda check=check: check(matrix(identity))
        checks["Clean archive rebuild"] = package
    if job == "mutation":
        checks["Generic Rust mutants"] = generic_mutation
    else:
        budget = int(os.getenv("STIRLING_FUZZ_RUNS", "20000"))
        for target in ("engine", "calibration"):
            checks[f"Fuzz {target}"] = lambda target=target: fuzz(identity, job, target, budget)

    results = {}
    for name, check in checks.items():
        try:
            results[name] = {"status": "passed", "detail": check()}
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as err:
            results[name] = {"status": "missing" if isinstance(err, FileNotFoundError) else "failed",
                             "detail": str(err)}
    passed = all(r["status"] == "passed" for r in results.values())
    report = {**identity, "job": job, "status": "passed" if passed else "failed", "checks": results}
    if job == "mutation":
        report["shard"] = os.environ.get("STIRLING_MUTATION_SHARD", "all")
    if job == "validation" and os.environ.get("GITHUB_EVENT_NAME") == "pull_request":
        report["not_scheduled"] = ["Extended nightly fuzz", "Generic Rust mutation campaign"]
    REPORTS.mkdir(parents=True, exist_ok=True)
    (REPORTS / "ci-audit.json").write_text(json.dumps(report, indent=2) + "\n")
    label = f"mutation shard {report['shard']}" if job == "mutation" else job
    lines = [f"### {label} audit for `{identity['commit']}`", "", "| Suite | Status | Evidence |",
             "|---|---|---|"]
    for name, result in results.items():
        detail = result["detail"].replace("|", "\\|").replace("\n", " ")
        lines.append(f"| {name} | {result['status']} | {detail} |")
    for name in report.get("not_scheduled", []):
        lines.append(f"| {name} | not scheduled | Runs for publication, weekly and on manual dispatch |")
    summary = "\n".join(lines) + "\n"
    print(summary)
    if os.getenv("GITHUB_STEP_SUMMARY"):
        with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a", encoding="utf-8") as stream:
            stream.write(summary)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
