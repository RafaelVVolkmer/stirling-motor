"""Run from the repository root. Python standard library, Cargo and Z3 only."""
import csv
import hashlib
import io
import json
import math
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile

from cooling import cooling_reference
from expressions import check_dimensions, expression, notation, sides
from traces import read_traces
from mutants import physical_mutants

HERE = Path(__file__).resolve().parent
CATALOG = Path("crates/lesson/content/equations.json")
SMT = HERE.parent / "formal/engine.smt2"
REPORT = Path("temp/reports/validation/contracts.json")
DOMAINS = {
    "geometry": "Rigid rods, positive crank and rod length, lower slider branch, shaft angle in radians.",
    "mechanism": "Validated planar linkage, positive translating mass and inertia, both shaft directions.",
    "nylon": "Nonnegative spring and damper, slack at zero extension, taut and clipped tensile branches.",
    "gas": "Sealed ideal gas, common absolute pressure in Pa, positive cell volumes, charges and absolute temperatures.",
    "thermal": "Lumped bodies at positive absolute temperature, constant capacities, signed heat into each body.",
    "film": "Positive conductance and exchange area, absolute temperatures in K and signed wall-to-gas heat.",
    "brake": "Viscous brake coefficient in [0, 0.0015] N m s/rad and signed shaft speed.",
    "fuel": "Wax candle with calibrated density and bounded inlet fraction, oxygen and wick limited combustion.",
    "trajectory": "Fixed midpoint steps of 1/2400 s since sealing, continuous command-free segment, zero initial work counters.",
    "smooth": "First four solver intervals after release in each trace, before contact or change of nylon branch.",
    "fuel_ratio": "Brake/fuel energy in percent, available for |fuel energy| >= 1e-12 J.",
    "lap": "Two successive crossings one turn apart; work and energy refer to that same completed interval.",
    "heat_engine_lap": "Completed turn with strictly positive signed hot-wall heat.",
    "reservoirs": "Hot wall >= cold wall > 0 K. Ideal two-reservoir comparison using instantaneous wall temperatures.",
    "water": "Water-filled jacket, single-phase lumped bath, with positive combined heat capacity.",
    "water_zero": "Water-filled jacket, sensible energy relative to ambient. The empty jacket contributes zero water heat or water flux.",
    "cos_ratio": "Shaft angle in radians with |cos(theta)| >= 1e-12.",
    "sin_ratio": "Shaft angle in radians with |sin(theta)| >= 1e-12.",
}


def command(args, **kwargs):
    return subprocess.run(args, check=True, text=True, stdout=subprocess.PIPE, **kwargs).stdout


def table(name):
    with (HERE / name).open(encoding="utf-8", newline="") as file:
        rows = list(csv.DictReader(file, delimiter="\t"))
    if not rows or any(not all(row.values()) or None in row for row in rows):
        raise ValueError(f"Incomplete record in {name}")
    return rows


def check_formal(required):
    source = SMT.read_text()
    # Split only top-level commands. Z3 remains responsible for parsing terms.
    # Positions are in this comment-free stream, so negative controls also work
    # after indentation changes and comments between a label and its push.
    source = re.sub(r";[^\n]*", "", source)
    forms = []
    depth = 0
    for token in re.finditer(r'"[^"]*"|[()]', source):
        if token[0] == "(":
            if depth == 0:
                start = token.start()
            depth += 1
        elif token[0] == ")":
            depth -= 1
            if depth == 0:
                forms.append((source[start:token.end()].strip(), token.end()))
    labels, positions = [], []
    for i, (form, _) in enumerate(forms):
        label = re.fullmatch(r'\(\s*echo\s+"([\w.]+)"\s*\)', form)
        if label is None:
            continue
        name = label[1]
        scope = []
        for term, end in forms[i+1:]:
            op = re.match(r"\(\s*([\w-]+)", term)[1]
            scope.append(op)
            if op == "pop":
                break
        # No extra hypothesis can be inserted between the premise check and
        # the negated conclusion, even if that hypothesis is contradictory.
        if (len(scope) < 5 or scope[0] != "push" or set(scope[1:-4]) - {"assert"}
                or scope[-4:] != ["check-sat", "assert", "check-sat", "pop"]):
            raise ValueError(f"{name}: malformed proof scope")
        labels.append(name)
        positions.append(forms[i+1][1])
    if not labels or len(set(labels)) != len(labels) or set(labels) != required:
        raise ValueError("SMT properties differ from the internal contracts")

    def solve(program):
        return command(["z3", "-T:15", "-in"], input=program, timeout=30).splitlines()

    def validate(lines):
        for i, label in enumerate(labels):
            if lines[3*i:3*i+3] != [label, "sat", "unsat"]:
                raise ValueError(f"{label}: expected SAT premises and UNSAT counterexample, got {lines[3*i:3*i+3]}")
        if len(lines) != 3*len(labels):
            raise ValueError("Unexpected extra Z3 output")

    baseline = solve(source)
    validate(baseline)
    for i, (label, pos) in enumerate(zip(labels, positions, strict=True)):
        mutated = solve(source[:pos] + "\n(assert false)\n" + source[pos:])
        expected = baseline.copy()
        expected[3*i+1] = "unsat"
        if mutated != expected:
            raise ValueError(f"{label}: contradiction did not invalidate just its own premises")
        try:
            validate(mutated)
        except ValueError:
            continue
        raise ValueError(f"{label}: vacuous proof escaped the checker")
    return {label: {"premises": "sat", "counterexample": "unsat",
                    "contradictory_premises": "rejected"} for label in labels}


def applicability(domain, r):
    if domain == "smooth" and r["step"] > 4:
        return "outside_window"
    available = {
        "fuel_ratio": abs(r["fuel_energy"]) >= 1e-12,
        "lap": r["pv_lap"] is not None,
        "heat_engine_lap": r["hot_lap"] is not None and r["hot_lap"] > 0,
        "reservoirs": r["hot_wall"] >= r["cold_wall"] > 0,
        "cos_ratio": abs(math.cos(r["angle"])) >= 1e-12,
        "sin_ratio": abs(math.sin(r["angle"])) >= 1e-12,
        "water": bool(r["filled"]), "water_zero": bool(r["filled"]),
    }.get(domain, True)
    if available:
        return "available"
    return "zero" if domain == "water_zero" else "unavailable"


def catalog_rows():
    catalog = json.loads(CATALOG.read_text())
    if "angles" in catalog["parts"]:
        raise ValueError("Reserved section name angles")
    parts = {**catalog["parts"], "angles": catalog["angle_relations"]}
    relations = {}
    for part, data in parts.items():
        for rel in data["relations"]:
            key = part + "." + rel["result"]
            if key in relations:
                raise ValueError(f"Duplicate catalog relation {key}")
            relations[key] = rel
    contracts = {}
    integrals = {("pressure", "volume"), ("hot_heat", "time")}
    for row in table("catalog.tsv"):
        for key in row["ids"].split():
            if key in contracts:
                raise ValueError(f"Duplicate contract {key}")
            rel = relations[key]
            result, source = rel["result"], rel["expression"]
            needle, change = row["mutant"].split("=>")
            if needle not in source:
                raise ValueError(f"{key}: mutant does not apply")
            mutated = source.replace(needle, change, 1)
            for text in [source, mutated, row["oracle"]]:
                integrals.update(re.findall(r"integral\((\w+),\s*(\w+)\)", notation(text)))
            contracts[key] = dict(result=result, expression=source, mutated=mutated,
                                  implementation=f"crates/experiment/src/quantities.rs#{result}",
                                  unit=row["unit"], domain=DOMAINS[row["domain"]], domain_key=row["domain"],
                                  kind=row["kind"], reference=row["oracle"],
                                  absolute=float(row["absolute"]), relative=float(row["relative"]),
                                  status="not_run")
    if relations.keys() != contracts.keys():
        raise ValueError(f"Catalog coverage differs: {relations.keys() ^ contracts.keys()}")
    return contracts, integrals


def check_catalog(key, c, samples, units):
    result = c["result"]
    if units[result] != c["unit"]:
        raise ValueError(f"{key}: expected {c['unit']}, Rust reports {units[result]}")
    abs_tol, rel_tol = c["absolute"], c["relative"]
    if not all(math.isfinite(v) and v >= 0 for v in [abs_tol, rel_tol]):
        raise ValueError(f"{key}: invalid tolerance")
    check_dimensions(c["expression"], key, units, c["unit"])
    oracle = expression(c["reference"])
    left, right = sides(c["expression"])
    mutant_left, mutant_right = sides(c["mutated"])
    c.update(samples=0, outside_domain=0, max_abs_error=0., mutant_status="survived")
    for r in samples:
        where = f"{r['series']} step {r['step']}"
        mode = applicability(c["domain_key"], r)
        actual = r[result]
        if mode == "outside_window":
            continue
        if mode != "available":
            if actual != (0. if mode == "zero" else None):
                raise ValueError(f"{key} at {where}: expected {mode}, got {actual}")
            c["outside_domain"] += 1
            continue
        if actual is None:
            raise ValueError(f"{key} at {where}: unexpectedly unavailable")
        reference = oracle(r)
        budget = abs_tol + rel_tol * abs(reference)
        for name, value in (("Rust", actual), ("display lhs", left(r)), ("display rhs", right(r))):
            error = abs(value-reference)
            if not math.isfinite(error) or error > budget:
                raise ValueError(f"{key} at {where}: {name} {value:g}, reference {reference:g}, error {error:.6g} > {budget:.6g} {c['unit']}")
            c["max_abs_error"] = max(c["max_abs_error"], error)
        c["samples"] += 1
        if c["mutant_status"] == "survived":
            try:
                detected = any(abs(f(r)-reference) > budget for f in (mutant_left, mutant_right))
            except (ZeroDivisionError, ValueError):
                detected = True
            if detected:
                c.update(mutant_status="detected", mutant_witness=where)
    if not c["samples"] or c["mutant_status"] == "survived":
        raise ValueError(f"{key}: {c['samples']} comparisons, mutant {c['mutant_status']}")
    if c["domain_key"] in ("fuel_ratio", "lap", "heat_engine_lap", "reservoirs", "water",
                           "water_zero", "cos_ratio", "sin_ratio") and not c["outside_domain"]:
        raise ValueError(f"{key}: unavailable branch was never exercised")
    c["status"] = "tested"


def checkout_id():
    head = subprocess.run(["git", "rev-parse", "--verify", "HEAD"], text=True, capture_output=True)
    commit = head.stdout.strip() if head.returncode == 0 else None
    if os.getenv("GITHUB_SHA") and os.environ["GITHUB_SHA"] != commit:
        raise ValueError("Checkout differs from the requested CI revision")
    return commit


def run_matrix(report):
    internal = table("internal.tsv")
    for row in internal:
        row["status"] = "not_run"
    # Bind standalone local evidence even when the checkout has unpublished edits.
    inputs = [CATALOG, SMT, Path("Cargo.toml"), Path("Cargo.lock"), Path("rust-toolchain.toml")]
    for tree in [HERE, Path("crates/engine"), Path("crates/experiment")]:
        inputs.extend(p for p in tree.rglob("*") if p.suffix in {".py", ".rs", ".tsv", ".toml"})
    hashes = {str(p.relative_to(HERE.parents[2]) if p.is_absolute() else p):
              hashlib.sha256(p.read_bytes()).hexdigest() for p in inputs}
    report["input_sha256"] = hashes
    report.update(internal=internal, commit=checkout_id(), rustc=command(["rustc", "-V"]).strip(),
                  z3=command(["z3", "-version"]).strip(), exact_real="not_run")
    proofs = check_formal({r["proof"] for r in internal} - {"-"})
    report["exact_real"] = proofs
    contracts, integrals = catalog_rows()
    report.update(catalog=contracts, catalog_sha256=hashlib.sha256(CATALOG.read_bytes()).hexdigest())
    trace_command = ["cargo", "run", "--locked", "--release", "-p", "stirling-experiment",
                     "--example", "contract_samples"]
    trace = command(trace_command)
    units, samples = read_traces(io.StringIO(trace), integrals)
    report.update(trace_command=trace_command, trace_sha256=hashlib.sha256(trace.encode()).hexdigest(),
                  step_s="1/2400", solver_timeout_s=15, rust_mutant_timeout_s=180,
                  trace_steps={s: max(r["step"] for r in samples if r["series"] == s)
                               for s in sorted({r["series"] for r in samples})})
    errors = []
    for key, c in contracts.items():
        try:
            check_catalog(key, c, samples, units)
        except (ValueError, ArithmeticError, KeyError, TypeError) as err:
            c.update(status="failed", error=str(err))
            errors.append(f"{key}: {err}")
    report["cooling_reference"] = cooling_reference(samples)
    test_log = command(["cargo", "test", "--locked", "--release", "--lib", "-p", "stirling-engine",
                        "-p", "stirling-experiment", "--", "--format", "pretty"])
    passed = set(re.findall(r"^test ([\w:]+) \.\.\. ok$", test_log, re.M))
    seen = set()
    for row in internal:
        path, symbol = row["implementation"].split("#")
        if row["id"] in seen or not re.search(r"\bfn\s+"+re.escape(symbol)+r"\s*\(", Path(path).read_text()):
            errors.append(f"Invalid internal contract {row['id']}: {row['implementation']}")
        seen.add(row["id"])
        test = row["test"]
        if test.startswith("catalog:"):
            row["status"] = contracts[test.removeprefix("catalog:")]["status"]
        elif test == "cooling_reference":
            row["status"] = report[test]["status"]
        elif test in passed:
            row["status"] = "tested"
        elif test != "-" or row["proof"] == "-":
            row["status"] = "missing_test"
            errors.append(f"{row['id']}: missing passing test {test}")
    # Pure forwarding functions expose already-inventoried kernels through other
    # entry points. Every other named function in these numerical modules needs a row.
    wrappers = {"dynamics": {"derivative", "rates_at"}, "integrator": {"advance", "advance_observing"},
                "kinematics": {"elastic_force"}}
    for module in ("gas", "combustion", "thermal_network", "dynamics", "mechanism",
                   "integrator", "energy", "kinematics"):
        path = f"crates/engine/src/{module}.rs"
        functions = set(re.findall(r"^\s*(?:pub(?:\([^)]*\))?\s+)?fn (\w+)\s*\(",
                                   Path(path).read_text(), re.M))
        registered = {row["implementation"].split("#")[1] for row in internal
                      if row["implementation"].startswith(path+"#")}
        missing = functions - registered - wrappers.get(module, set())
        if missing:
            errors.append(f"{path}: missing contracts for {sorted(missing)}")
    campaign = physical_mutants(table("mutants.tsv"), passed, seen | contracts.keys())
    report["rust_mutants"] = campaign
    errors.extend(f"{key}: Rust mutant {case['status']}"
                  for key, case in campaign.items() if case["status"] != "detected")
    if errors:
        raise ValueError("\n".join(errors))
    report["status"] = "passed"
    print(f"{len(contracts)} catalog contracts, {len(internal)} internal contracts, "
          f"{len(proofs)} non-vacuous exact-real proofs and {len(campaign)} Rust mutants. {REPORT}")


def main():
    if sys.argv[1:] == ["formal"]:
        proofs = check_formal({r["proof"] for r in table("internal.tsv")} - {"-"})
        print(f"{len(proofs)} non-vacuous exact-real proofs and {len(proofs)} negative controls passed.")
        return
    if sys.argv[1:]:
        raise SystemExit("Usage: verify.py [formal]")
    report = dict(status="incomplete", experimental_validation="not_run",
                  run_id=os.getenv("GITHUB_RUN_ID"), run_attempt=os.getenv("GITHUB_RUN_ATTEMPT"),
                  platform=platform.platform(), python=platform.python_version())
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    def save():
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=REPORT.parent,
                                         delete=False) as f:
            json.dump(report, f, indent=2, ensure_ascii=False, allow_nan=False)
            f.write("\n")
        os.replace(f.name, REPORT)
    save()
    try:
        run_matrix(report)
    except Exception as err:
        report.update(status="failed", error=str(err))
        raise
    finally:
        save()


if __name__ == "__main__":
    main()
