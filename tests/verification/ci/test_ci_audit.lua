local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local audit = require("scripts.ci_audit")
local decimal = require("tests.verification.contracts.decimal")
local equations = require("tests.verification.contracts.expressions")
local uv = sys.uv
local root = assert(uv.cwd())
local id = { commit = string.rep("a", 40), run_id = "17", run_attempt = "2" }
local dir = "temp/reports/validation/"
local tests = {}
local function test(name, fn)
   tests[#tests + 1] = { name, fn }
end
local function write(path, data)
   sys.SYSTEM_mkdir(path:match("^(.+)/") or ".")
   sys.SYSTEM_write(
      path,
      type(data) == "string" and data or json.JSON_encode(data)
   )
end
local function manifest(extra)
   local row = {}
   for k, v in pairs(id) do
      row[k] = v
   end
   for k, v in pairs(extra) do
      row[k] = v
   end
   return row
end
local function reject(fn, expected, ...)
   local ok, err = pcall(fn, ...)
   assert(not ok, "Expected audit failure")
   local text = type(err) == "table" and err.status or tostring(err)
   assert(text:find(expected, 1, true), text)
end
local function suite(name, body)
   write("tests/verification/contracts/" .. name .. ".tsv", body)
end
test("commit_run_attempt", function()
   audit.same_run(id, id)
   for k in pairs(id) do
      reject(audit.same_run, k, manifest({ [k] = "old" }), id)
   end
   sys.SYSTEM_spawn({ "git", "init", "--quiet", "." })
   reject(audit.checkout, "git rev-parse", id)
end)
test("native_log_and_discovery", function()
   local list, log = dir .. "cargo-test-list.txt", dir .. "cargo-test.txt"
   write(list, "gas: test\n")
   write(
      log,
      "test gas ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished\n"
   )
   local data = manifest({
      native_status = "passed",
      rust_tests_passed = 1,
      cargo_test_sha256 = sys.SYSTEM_sha(log),
      cargo_test_list_sha256 = sys.SYSTEM_sha(list),
   })
   write(dir .. "validation.json", data)
   assert(audit.native(id) == "1 native tests")
   write(list, "other: test\n")
   reject(audit.native, "logs changed", id)
   data.cargo_test_list_sha256 = sys.SYSTEM_sha(list)
   write(dir .. "validation.json", data)
   reject(audit.native, "names differ", id)
end)
test("missing_and_changed_reports", function()
   local evidence = {}
   for _, path in ipairs(audit.required_files()) do
      write(path, manifest({ status = "passed" }))
      evidence[path] = sys.SYSTEM_sha(path)
   end
   write(
      dir .. "validation.json",
      manifest({ status = "passed", evidence = evidence })
   )
   assert(audit.collected(id):find("26 required files", 1, true))
   write(dir .. "coverage.lcov", "changed")
   reject(audit.collected, "changed evidence", id)
   assert(uv.fs_unlink(dir .. "coverage.lcov"))
   reject(audit.collected, "missing", id)
end)
test("vacuity_catalog_and_mutants", function()
   suite("internal", "proof\ngas\n")
   local proof = {
      premises = "sat",
      counterexample = "unsat",
      contradictory_premises = "rejected",
   }
   local formal = { exact_real = { gas = proof } }
   assert(audit.formal(formal):match("1 exact%-real"))
   proof.premises = "unsat"
   reject(audit.formal, "vacuous", formal)
   suite("catalog", "ids\ngas.volume gas.pressure\n")
   reject(audit.catalog, "inventory", { catalog = {} })
   suite("mutants", "id\nforce\n")
   reject(
      audit.physical_mutation,
      "inconclusive",
      { rust_mutants = { force = { status = "timeout" } } }
   )
end)
test("internal_evidence_and_mesh_error", function()
   suite("internal", "id\ttest\tproof\nwater\twater_balance\t-\n")
   reject(audit.internals, "Missing test", {
      internal = {
         {
            id = "water",
            test = "water_balance",
            proof = "-",
            status = "not_run",
         },
      },
   })
   local c = {
      status = "tested",
      samples = 2,
      precision_digits = 50,
      absolute_budgets = { T = 0.01 },
      max_abs_error = { T = 0.005 },
      max_mesh_difference = { T = 0.002 },
   }
   reject(audit.cooling, "budget", { cooling_reference = c })
end)
test("rebuild_requires_archive_and_success", function()
   assert(uv.os_setenv("STIRLING_PACKAGE_RESULT", "skipped"))
   reject(audit.package, "rebuild")
   assert(uv.os_setenv("STIRLING_PACKAGE_RESULT", "success"))
   reject(audit.package, "missing")
   local archive = "release/stirling-sources.zip"
   write(archive, "artifact")
   assert(audit.package():find(sys.SYSTEM_sha(archive), 1, true))
end)
local function fuzz_fixture(target)
   local seed = "temp/fuzz-local/corpus/" .. target .. "/seed"
   local log = dir
      .. (target == "engine" and "fuzz.txt" or "fuzz-calibration.txt")
   write(seed, "abc")
   write(log, "Done 20000 runs in 1 second(s)\n")
   local r = manifest({
      target = target,
      status = "passed",
      exit_code = 0,
      requested_runs = 20000,
      completed_runs = 20000,
      versions = { rustc = "x", clang = "y" },
      final_corpus = { [seed] = sys.SYSTEM_sha(seed) },
      log_sha256 = sys.SYSTEM_sha(log),
   })
   write(dir .. "fuzz-" .. target .. ".json", r)
   return seed, log, r
end
test("fuzz_budget_log_and_corpus", function()
   local seed, log, r = fuzz_fixture("engine")
   assert(audit.fuzz(id, "clang", "engine", 20000):find("20000 runs", 1, true))
   reject(audit.fuzz, "budget", id, "clang", "engine", 200000)
   write(seed, "changed")
   reject(audit.fuzz, "corpus", id, "clang", "engine", 20000)
   write(log, "Done 400 runs in 1 second(s)\n")
   reject(audit.fuzz, "log", id, "clang", "engine", 20000)
   r.log_sha256 = sys.SYSTEM_sha(log)
   write(dir .. "fuzz-engine.json", r)
   reject(audit.fuzz, "budget", id, "clang", "engine", 20000)
end)
test("missing_second_fuzz_target", function()
   -- Exercise the real entry point with a disposable Git commit and Actions identity.
   sys.SYSTEM_spawn({ "git", "init", "--quiet", "." })
   sys.SYSTEM_spawn({
      "git",
      "-c",
      "commit.gpgsign=false",
      "-c",
      "user.name=Audit",
      "-c",
      "user.email=audit@example.invalid",
      "commit",
      "--allow-empty",
      "--quiet",
      "-m",
      "test fixture",
   })
   local head = sys.SYSTEM_spawn({ "git", "rev-parse", "HEAD" }):match("^%x+")
   local function run(expected)
      local out, diag, code = sys.SYSTEM_spawn({
         "env",
         "LUA_PATH=" .. root .. "/?.lua;;",
         "GITHUB_SHA=" .. head,
         "GITHUB_RUN_ID=17",
         "GITHUB_RUN_ATTEMPT=2",
         "STIRLING_FUZZ_RUNS=20000",
         "GITHUB_STEP_SUMMARY=summary.md",
         "lua5.4",
         root .. "/scripts/ci_audit.lua",
         "clang",
      }, { allow_failure = true })
      assert(code == expected, out .. diag)
      return json.JSON_decode(sys.SYSTEM_read(dir .. "ci-audit.json")).checks
   end
   local function target(name)
      local _, _, r = fuzz_fixture(name)
      r.commit = head
      write(dir .. "fuzz-" .. name .. ".json", r)
   end
   target("engine")
   local checks = run(1)
   assert(
      checks["Fuzz calibration"].status == "missing"
         and checks["Fuzz engine"].status == "passed"
   )
   assert(
      sys.SYSTEM_read("summary.md")
         :find("| Fuzz calibration | missing |", 1, true)
   )
   target("calibration")
   assert(run(0)["Fuzz calibration"].status == "passed")
end)
test("generic_mutant_identities_and_outcomes", function()
   local base = "temp/mutation/mutants.out/"
   local a, b = { name = "a" }, { name = "b" }
   write(base .. "mutants.json", { a, b })
   local last = { scenario = { Mutant = b }, summary = "Unviable" }
   local r = {
      total_mutants = 2,
      caught = 1,
      unviable = 1,
      timeout = 0,
      success = 0,
      missed = 0,
      outcomes = {
         { scenario = "Baseline", summary = "Success" },
         { scenario = { Mutant = a }, summary = "CaughtMutant" },
         last,
      },
   }
   assert(uv.os_setenv("STIRLING_MUTATION_RESULT", "success"))
   write(base .. "outcomes.json", r)
   assert(audit.generic_mutation():find("1 unviable", 1, true))
   r.total_mutants = 1
   write(base .. "outcomes.json", r)
   reject(audit.generic_mutation, "Incomplete")
   r.total_mutants, r.timeout, r.unviable, last.summary = 2, 1, 0, "Timeout"
   write(base .. "outcomes.json", r)
   reject(audit.generic_mutation, "1 timeout")
   write(base .. "mutants.json", { b, b })
   reject(audit.generic_mutation, "identities")
end)
test("cargo_mutants_copies_outside_checkout", function()
   local fixture = assert(uv.cwd())
   assert(uv.fs_symlink(root .. "/scripts", "scripts"))
   write(
      "bin/cargo",
      [[#!/bin/sh
case "$TMPDIR/" in "$PWD/"*) echo "recursive workspace copy" >&2; exit 1;; esac
printf '%s\n' "$*" >> invocations
echo "discovered mutant"
]]
   )
   assert(uv.fs_chmod("bin/cargo", 493))
   for _, tmp in ipairs({ root, fixture }) do
      sys.SYSTEM_spawn({
         "env",
         "PATH=" .. fixture .. "/bin:" .. os.getenv("PATH"),
         "TMPDIR=" .. tmp,
         "STIRLING_MUTATION_SHARD=3/8",
         "lua5.4",
         "scripts/stirling.lua",
         "mutants",
      })
   end
   local count = 0
   for line in sys.SYSTEM_read("invocations"):gmatch("[^\n]+") do
      assert(line:find("--shard 3/8", 1, true))
      count = count + 1
      if count % 2 == 0 then
         assert(line:find("--test-workspace=true", 1, true))
      end
   end
   assert(count == 4)
end)
test("regression_log_rejects_missing_or_duplicate_tests", function()
   local p = dir .. "ci-audit-tests.txt"
   write(p, "ok 1 - foo\nok 2 - bar\n1..2\n")
   assert(audit.auditor_tests():match("^2 "))
   for _, entry in ipairs({
      { "ok 1 - foo\n", "Incomplete" },
      { "ok 1 - foo\n1..2\n", "Incomplete" },
      { "not ok 1 - foo\n1..1\n", "Unexpected" },
      { "ok 1 - foo\nok 2 - foo\n1..2\n", "Repeated" },
   }) do
      write(p, entry[1])
      reject(audit.auditor_tests, entry[2])
   end
end)
test("decimal_reference_precision", function()
   local d = decimal.from
   local function near(actual, expected, limit)
      assert(math.abs(decimal.number(actual - d(expected))) <= limit)
   end
   near(
      decimal.sqrt(d(2)),
      "1.4142135623730950488016887242096980785696718753769480731767",
      1e-54
   )
   near(
      d(1) / 7,
      "0.1428571428571428571428571428571428571428571428571428571429",
      1e-55
   )
   near((d(1) + d("1e-50") - 1), "1e-50", 0)
   near(d("-123456789.25") * d("0.0004"), "-49382.7157", 0)
   reject(function()
      return d(1) / d(0)
   end, "Division by zero")
end)
test("equation_parser_precedence_and_domains", function()
   local function eval(s, r)
      return equations.value(equations.parse(s), r or {})
   end
   assert(eval("-2**2") == -4 and eval("2**3**2") == 512)
   assert(eval("x > 0 ? 1 / x : 0", { x = 0 }) == 0)
   reject(equations.parse, "Unknown function", "execute(1)")
   reject(
      equations.check_dimensions,
      "Incompatible",
      equations.parse("p + t"),
      "unit-test",
      { p = "Pa", t = "K" },
      "Pa"
   )
end)
local failures = 0
for i, t in ipairs(tests) do
   local folder = assert(uv.fs_realpath(sys.SYSTEM_scratch("ci-audit-test")))
   assert(uv.chdir(folder))
   -- A parent checkout may export these; fixture Git operations must stay local.
   local saved = {}
   for _, k in ipairs({
      "GIT_DIR",
      "GIT_WORK_TREE",
      "STIRLING_PACKAGE_RESULT",
      "STIRLING_MUTATION_RESULT",
   }) do
      saved[k] = os.getenv(k) or false
      assert(uv.os_unsetenv(k))
   end
   local ok, err = pcall(t[2])
   for k, v in pairs(saved) do
      if v then
         assert(uv.os_setenv(k, v))
      else
         assert(uv.os_unsetenv(k))
      end
   end
   assert(uv.chdir(root))
   sys.SYSTEM_remove(folder)
   if not ok then
      failures = failures + 1
      io.stderr:write(tostring(err), "\n")
   end
   print(("%s %d - %s"):format(ok and "ok" or "not ok", i, t[1]))
end
print("1.." .. #tests)
os.exit(failures == 0 and 0 or 1)
