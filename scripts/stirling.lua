-- Run from the repository root. Every command passes an argument vector to its tool.
local sys = require("scripts.lib.system")
local dir = "temp/reports/validation"
--- Execute a named Rust test selection and reject empty results.
local function stirling_suite(target, filters, exact)
   local cmd =
      { "cargo", "test", "--release", "--locked", table.unpack(target) }
   cmd[#cmd + 1] = "--"
   if exact then
      cmd[#cmd + 1] = "--exact"
   end
   for _, f in ipairs(filters or {}) do
      cmd[#cmd + 1] = f
   end
   local out = sys.SYSTEM_spawn(cmd, { echo = true })
   local count = tonumber(out:match("test result: ok%. (%d+) passed"))
   assert(
      count and count > 0 and (not exact or count == #filters),
      "Incomplete test selection"
   )
end
--- Resolve the requested numerical tests in the engine crate.
local function stirling_engine(names)
   local filters = {}
   for i, name in ipairs(names) do
      filters[i] = "tests::" .. name
   end
   stirling_suite({ "-p", "stirling-engine", "--lib" }, filters, true)
end
--- Verify exact-real properties and deliberately vacuous variants with Z3.
local function stirling_formal()
   local proofs = require("tests.verification.contracts.verify").formal()
   print(
      require("tests.verification.contracts.inventory").count(proofs)
         .. " verified Z3 proofs and vacuity controls"
   )
end

--- Produce the per-equation evidence used to qualify this checkout.
local function stirling_contracts()
   return require("tests.verification.contracts.verify").audit()
end

local tasks = {}
--- Register a command and its help text.
local function stirling_task(name, help, fn)
   tasks[name] = { help, fn }
end
stirling_task(
   "build",
   "Build native executables, lesson specifications and the static site",
   require("scripts.build_web").BUILD_WEB_build
)
stirling_task(
   "serve",
   "Build and serve on localhost (optional port)",
   function(port)
      require("scripts.build_web").BUILD_WEB_build()
      require("scripts.serve").SERVE_run(port)
   end
)
stirling_task(
   "serve-existing",
   "Serve the existing release/dist/ (optional port)",
   require("scripts.serve").SERVE_run
)
stirling_task(
   "assets",
   "Rebuild vector shells, selection contours and exterior geometry",
   require("scripts.assets").ASSETS_prepare
)
stirling_task(
   "clean",
   "Remove build intermediates and validation reports from temp/",
   function()
      sys.SYSTEM_remove("temp")
   end
)
stirling_task(
   "tools",
   "Install the pinned Lua formatter and analyzer under temp/tools/bin",
   function()
      for _, tool in ipairs({
         { "stylua", "2.3.1", "lua54" },
         {
            "selene",
            "0.31.0",
            "selene-lib/lua54,selene-lib/lua53,selene-lib/lua52",
         },
      }) do
         sys.SYSTEM_run(
            "cargo",
            "install",
            tool[1],
            "--version",
            tool[2],
            "--locked",
            "--no-default-features",
            "--features",
            tool[3],
            "--root",
            "temp/tools",
            "--target-dir",
            "temp/build/tools"
         )
      end
   end
)
local quality = require("scripts.quality")
stirling_task(
   "check",
   "Check workspace boundaries, formatting, Clippy and documentation",
   quality.QUALITY_check
)
stirling_task(
   "lint-lua",
   "Run the Lua 5.4 formatter and static analyzer",
   quality.QUALITY_lintLua
)
stirling_task("test", "Run the full native release suite", function()
   sys.SYSTEM_run("cargo", "test", "--workspace", "--release", "--locked")
end)
stirling_task("engine", "Run the coupled physical model tests", function()
   stirling_suite({ "-p", "stirling-engine", "--lib" }, { "tests::" })
end)
stirling_task(
   "math",
   "Check independent geometry, energy and convergence oracles",
   function()
      stirling_engine({
         "rod_lengths_and_volume_jacobian_agree_with_geometry",
         "gas_energy_mole_transfer_and_common_pressure_close",
         "whole_thermal_network_accounts_for_exhaust_radiation_and_boundary_work",
         "refined_steps_agree_on_preheated_cycles_and_cooling_under_brake",
         "contact_reengagement_and_burnout_agree_across_step_sizes",
      })
   end
)
stirling_task(
   "state",
   "Check checkpoints, branching, pause and resume",
   function()
      stirling_suite({ "-p", "stirling-app", "--test", "player_fuzz" }, {
         "run_pause_and_resume_from_every_stage_at_each_speed",
         "physical_crossings_record_the_whole_experiment_and_resume_without_an_impulse",
         "checkpoint_restores_controls_remainder_and_samples_after_history_rolls_over",
      }, true)
   end
)
stirling_task(
   "stress",
   "Run the 300-second engine scenario and 100,000 player operations",
   function()
      stirling_engine({ "single_impulse_sustains_the_preheated_unloaded_run" })
      stirling_suite({ "-p", "stirling-app", "--test", "player_fuzz" }, {
         "one_hundred_thousand_mixed_player_operations_stay_finite_and_bounded",
      }, true)
   end
)
stirling_task(
   "formal",
   "Check each exact-real proof and its local premises with Z3",
   stirling_formal
)
stirling_task(
   "contracts",
   "Verify the equation matrix and physical mutants",
   stirling_contracts
)
stirling_task(
   "mock",
   "Run the native and compiled WASM recording adapters",
   require("scripts.recording").RECORDING_check
)
stirling_task(
   "fuzz",
   "Run seeded engine and calibration libFuzzer campaigns with the pinned nightly",
   function()
      local source, working =
         "tests/verification/fuzz", "temp/verification/fuzz"
      for _, path in ipairs(sys.SYSTEM_files(source)) do
         local dest = working .. path:sub(#source + 1)
         sys.SYSTEM_mkdir(assert(dest:match("^(.*)/")))
         assert(sys.uv.fs_copyfile(path, dest))
      end
      local runs = tonumber(os.getenv("STIRLING_FUZZ_RUNS") or "20000")
      assert(
         runs and runs >= 1 and runs % 1 == 0,
         "Expected a positive fuzz budget"
      )
      local passed = true
      for _, target in ipairs({ "engine", "calibration" }) do
         local ok = require("scripts.fuzz").FUZZ_target(
            working,
            target,
            {
               "cargo",
               "+nightly-2026-11-09",
               "fuzz",
               "run",
               "--fuzz-dir",
               working,
               target,
               "--",
            },
            runs,
            {
               rustc = sys.SYSTEM_spawn({
                  "rustc",
                  "+nightly-2026-11-09",
                  "-V",
               }):match("[^\n]+"),
               cargo_fuzz = sys.SYSTEM_spawn({ "cargo", "fuzz", "--version" })
                  :match("[^\n]+"),
            }
         )
         passed = passed and ok
      end
      assert(passed, "Incomplete nightly fuzz campaign")
   end
)
stirling_task(
   "fuzz-local",
   "Run the engine and calibration targets with rustc and Clang libFuzzer",
   require("scripts.fuzz").FUZZ_runLocal
)
stirling_task(
   "mutants",
   "Run mutation testing against the active physical model",
   function()
      local selection = {
         "-p",
         "stirling-engine",
         "-p",
         "stirling-experiment",
         "--file",
         "crates/engine/src/**",
         "--file",
         "crates/experiment/src/cycle_meter.rs",
         "--file",
         "crates/experiment/src/quantities.rs",
      }
      local shard = os.getenv("STIRLING_MUTATION_SHARD")
      if shard then
         selection[#selection + 1] = "--shard"
         selection[#selection + 1] = shard
      end
      assert(
         sys.SYSTEM_spawn({
            "cargo",
            "mutants",
            "--list",
            table.unpack(selection),
         }):match("%S"),
         "No mutants discovered"
      )
      sys.SYSTEM_mkdir("temp/mutation")
      sys.SYSTEM_run(
         "cargo",
         "mutants",
         "--output",
         "temp/mutation",
         "--test-workspace=true",
         table.unpack(selection)
      )
   end
)
stirling_task(
   "coverage",
   "Measure native line coverage and export LCOV",
   function()
      sys.SYSTEM_mkdir(dir)
      sys.uv.os_setenv(
         "CARGO_LLVM_COV_TARGET_DIR",
         sys.uv.cwd() .. "/temp/target-coverage"
      )
      sys.SYSTEM_run(
         "cargo",
         "llvm-cov",
         "--workspace",
         "--locked",
         "--lcov",
         "--output-path",
         dir .. "/coverage.lcov"
      )
      sys.SYSTEM_evidence(
         "coverage-native.txt",
         { "cargo", "llvm-cov", "report", "--summary-only" }
      )
   end
)
stirling_task(
   "dependencies",
   "Audit dependencies and inventory licenses",
   function()
      sys.SYSTEM_evidence("dependencies.json", { "cargo", "audit", "--json" })
      sys.SYSTEM_evidence("licenses.txt", { "cargo", "deny", "list" })
   end
)
stirling_task("experiment", "Export the physical run as CSV", function()
   sys.SYSTEM_evidence("experiment.csv", {
      "cargo",
      "run",
      "-p",
      "stirling-app",
      "--quiet",
      "--release",
      "--locked",
      "--example",
      "experiment",
   })
end)
stirling_task(
   "render",
   "Rasterize the SVG review and compare eight painter-order pairs",
   require("scripts.render").RENDER_review
)
stirling_task(
   "render-panels",
   "Render the inspector images independently",
   function()
      require("scripts.render").RENDER_review("temp/reports/review", true)
   end
)
stirling_task(
   "browser-smoke",
   "Check startup, recovery and fixed workbench regions in Chromium",
   function()
      require("scripts.browser").BROWSER_run(true)
   end
)
stirling_task(
   "browser",
   "Exercise the distributed WASM in Chromium and Firefox",
   require("scripts.browser").BROWSER_run
)
stirling_task(
   "web-audit",
   "Run axe and Lighthouse against the served application",
   require("scripts.web_audit").WEB_AUDIT_run
)
for _, v in ipairs({
   { "audit", "Run native tests and Z3 and fingerprint the inputs" },
   {
      "audit-native",
      "Audit the workspace offline with default features disabled",
   },
   { "collect", "Hash fresh evidence from the audited revision" },
   { "package", "Verify hashes and package the audited source tree" },
}) do
   stirling_task(v[1], v[2], function()
      require("scripts.audit").AUDIT_execute(v[1], stirling_contracts)
   end)
end
stirling_task(
   "verify-package",
   "Rebuild and test the archive in a fresh directory",
   require("scripts.package_check").PACKAGE_CHECK_rebuild
)
local name = arg[1]
if not name or name == "help" or name == "--help" then
   print("Usage: lua scripts/stirling.lua TASK [PORT]")
   local names = {}
   for key in pairs(tasks) do
      names[#names + 1] = key
   end
   table.sort(names)
   for _, n in ipairs(names) do
      print(("  %-15s %s"):format(n, tasks[n][1]))
   end
   return
end
if not tasks[name] then
   io.stderr:write("Unknown task: ", name, "\n")
   os.exit(2)
end
-- cargo-mutants copies the workspace to the OS temporary directory.
if name == "mutants" then
   local root = assert(sys.uv.fs_realpath("."))
   local scratch = sys.uv.fs_realpath(assert(sys.uv.os_tmpdir()))
   local prefix = root .. string.sub(package.config, 1, 1)
   if scratch and (scratch == root or scratch:sub(1, #prefix) == prefix) then
      for _, key in ipairs({ "TMPDIR", "TEMP", "TMP" }) do
         assert(sys.uv.os_unsetenv(key))
      end
   end
elseif name ~= "clean" then
   sys.SYSTEM_mkdir("temp/runtime")
   local scratch = assert(sys.uv.fs_realpath("temp/runtime"))
   for _, key in ipairs({ "TMPDIR", "TEMP", "TMP" }) do
      assert(sys.uv.os_setenv(key, scratch))
   end
end
if name == "serve" or name == "serve-existing" then
   local port = tonumber(arg[2] or "8081")
   assert(
      #arg <= 2 and math.type(port) == "integer" and port >= 1 and port <= 65535,
      "Expected a TCP port between 1 and 65535"
   )
   tasks[name][2](port)
else
   assert(#arg == 1, "This task takes no arguments")
   tasks[name][2]()
end

-- EOF
