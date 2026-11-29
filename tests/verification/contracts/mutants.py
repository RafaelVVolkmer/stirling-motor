"""Apply one physical perturbation at a time to a disposable source copy."""
from pathlib import Path
import shutil
import subprocess
import tempfile


def physical_mutants(cases, passed, contracts):
    results = {}
    # Copy maintained inputs only. Neither Cargo nor a mutant touches the checkout.
    with tempfile.TemporaryDirectory(prefix="stirling-mutants-") as temp:
        root = Path(temp)
        for item in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo",
                     "crates", "apps", "tests/fixtures"]:
            src, dest = Path(item), root / item
            if src.is_dir():
                shutil.copytree(src, dest)
            elif src.is_file():
                shutil.copyfile(src, dest)
        for case in cases:
            key, test = case["id"], case["test"]
            if key in results or case["contract"] not in contracts or test not in passed:
                raise ValueError(f"{key}: unknown contract, duplicate mutant or missing baseline test {test}")
            entry = results[key] = dict(contract=case["contract"], test=test, file=case["file"],
                                        before=case["before"], after=case["after"], status="not_run")
            file = root / case["file"]
            clean = file.read_text()
            if clean.count(case["before"]) != 1:
                entry["status"] = "unapplied"
                continue
            package = "stirling-engine" if test.startswith("tests::") else "stirling-experiment"
            try:
                file.write_text(clean.replace(case["before"], case["after"]))
                cmd = ["cargo", "test", "--locked", "--release", "-p", package, "--lib",
                       "--", "--exact", test, "--format", "pretty"]
                run = subprocess.run(cmd, cwd=root, text=True, capture_output=True, timeout=180)
                if run.returncode == 0 and f"test {test} ... ok" in run.stdout:
                    status = "survived"
                elif (f"test {test} ... FAILED" in run.stdout
                      and "test result: FAILED. 0 passed; 1 failed;" in run.stdout):
                    status = "detected"
                else:
                    status = "inconclusive" if "error: could not compile" not in run.stderr else "uncompilable"
                entry.update(status=status, diagnostic=(run.stdout + run.stderr)[-3000:])
            except subprocess.TimeoutExpired:
                entry["status"] = "timeout"
            finally:
                file.write_text(clean)
    return results
