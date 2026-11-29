local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local uv = sys.uv
local dir = "temp/reports/validation"
local record = dir .. "/validation.json"
local log = dir .. "/cargo-test.txt"
local inventory = dir .. "/cargo-test-list.txt"
--- Hash the maintained files in archive order.
local function audit_inputs()
   local files = {
      "LICENSE",
      "README.md",
      ".editorconfig",
      ".gitattributes",
      ".gitignore",
      "Cargo.toml",
      "Cargo.lock",
      "rust-toolchain.toml",
      "tools/stylua/stylua.toml",
      "tools/selene/selene.toml",
      "tools/selene/lua54.yml",
   }
   for _, d in ipairs({
      ".cargo",
      ".github/workflows",
      "docs",
      "apps",
      "crates",
      "tests",
      "scripts",
   }) do
      for _, p in ipairs(sys.SYSTEM_files(d)) do
         files[#files + 1] = p
      end
   end
   table.sort(files)
   local items = {}
   for i, p in ipairs(files) do
      items[i] = p
         .. "\0"
         .. sys.SYSTEM_sha(p):gsub("..", function(b)
            return string.char(tonumber(b, 16))
         end)
   end
   return files,
      sys.SYSTEM_spawn({ "sha256sum" }, { input = table.concat(items) })
         :match("^%x+")
end
--- Publish the audit record with an atomic rename.
local function audit_save(r)
   sys.SYSTEM_write(record .. ".tmp", json.JSON_encode(r) .. "\n")
   assert(uv.fs_rename(record .. ".tmp", record))
end
--- Decide which evidence paths can enter a source release.
local function audit_allowed(path)
   for _, name in ipairs({
      "cargo-test.txt",
      "cargo-test-list.txt",
      "ci-audit-tests.txt",
      "contracts.json",
      "fuzz-calibration.txt",
      "fuzz-engine.json",
      "fuzz-calibration.json",
      "coverage.lcov",
      "coverage-native.txt",
      "fuzz.txt",
      "experiment.csv",
      "licenses.txt",
      "lighthouse.json",
      "canvas-mock.json",
      "dependencies.json",
   }) do
      if path == dir .. "/" .. name then
         return true
      end
   end
   return path == "temp/reports/review/pixel-equivalence.json"
      or path:match("^temp/reports/browser/[%w%-]+%.json$") ~= nil
end
local exports = {}

--- Hash the workspace and bind the release archive to its validation evidence.
-- @param action string Audit, collect or package command.
-- @param contracts function Run the physical contract campaign.
function exports.AUDIT_execute(action, contracts)
   sys.SYSTEM_mkdir(dir)
   local files, digest = audit_inputs()
   if action == "audit" or action == "audit-native" then
      local sec, usec = uv.gettimeofday()
      local native = action == "audit-native"
      local commit, _, git_status = sys.SYSTEM_spawn(
         { "git", "rev-parse", "--verify", "HEAD" },
         { allow_failure = true }
      )
      local audit = {
         utc = os.date("!%Y-%m-%dT%H:%M:%SZ", sec),
         started = { sec = sec, nsec = usec * 1000 },
         source_sha256 = digest,
         commit = git_status == 0 and commit:match("%x+") or json.null,
         run_id = os.getenv("GITHUB_RUN_ID") or json.null,
         run_attempt = os.getenv("GITHUB_RUN_ATTEMPT") or json.null,
         profile = native and "workspace release offline, no default features"
            or "workspace release",
         status = "incomplete",
         native_status = "not_run",
         contracts_status = "not_run",
         calibration = "Estimated parameters. No prototype measurements.",
      }
      audit_save(audit)
      assert(
         not os.getenv("GITHUB_SHA") or audit.commit == os.getenv("GITHUB_SHA"),
         "Checkout differs from the CI revision"
      )
      local cmd = { "cargo", "test", "--workspace" }
      if native then
         cmd[#cmd + 1] = "--offline"
         cmd[#cmd + 1] = "--no-default-features"
      end
      for _, v in ipairs({
         "--release",
         "--locked",
         "--no-fail-fast",
         "--",
         "--list",
      }) do
         cmd[#cmd + 1] = v
      end
      local listed, list_diagnostics, list_status =
         sys.SYSTEM_spawn(cmd, { allow_failure = true })
      sys.SYSTEM_write(inventory, list_diagnostics .. listed)
      audit.cargo_test_list_sha256 = sys.SYSTEM_sha(inventory)
      cmd[#cmd] = "--show-output"
      local tests, diagnostics, status =
         sys.SYSTEM_spawn(cmd, { echo = true, allow_failure = true })
      sys.SYSTEM_write(log, diagnostics .. tests)
      local count = 0
      for n in tests:gmatch("test result: ok%. (%d+) passed") do
         count = count + tonumber(n)
      end
      audit.native_status = list_status == 0
            and status == 0
            and count > 0
            and "passed"
         or "failed"
      audit.rust_tests_passed = count
      audit.cargo_test_sha256 = sys.SYSTEM_sha(log)
      audit_save(audit)
      -- The contract matrix has its own baseline and can diagnose physical failures
      -- even when another workspace test has failed.
      local matrix = dir .. "/contracts.json"
      if uv.fs_stat(matrix) then
         assert(uv.fs_unlink(matrix))
      end
      local completed, physics = pcall(contracts)
      audit.contracts_status = completed
            and physics.status == "passed"
            and "passed"
         or "failed"
      audit.status = audit.native_status == "passed"
            and audit.contracts_status == "passed"
            and "passed"
         or "failed"
      if uv.fs_stat(matrix) then
         audit.contracts_sha256 = sys.SYSTEM_sha(matrix)
      end
      audit_save(audit)
      assert(completed, physics)
      assert(
         audit.status == "passed",
         "Native tests or physical contracts failed"
      )
      local proof_count = 0
      for _ in pairs(physics.exact_real) do
         proof_count = proof_count + 1
      end
      local bundled = {}
      for _, p in ipairs(sys.SYSTEM_files("crates/scene/assets")) do
         if p:match("%.gz$") then
            bundled[p] = sys.SYSTEM_sha(p)
         end
      end
      audit.rustc = sys.SYSTEM_spawn({ "rustc", "-V" }):match("[^\n]+")
      audit.z3 = sys.SYSTEM_spawn({ "z3", "--version" }):match("[^\n]+")
      audit.smt_properties = proof_count
      audit.bundled_assets_sha256 = bundled
      audit_save(audit)
      return
   end
   local r = json.JSON_decode(sys.SYSTEM_read(record))
   assert(
      r.status == "passed",
      "Complete the audit before collecting or packaging evidence"
   )
   assert(
      r.source_sha256 == digest,
      "Source files have changed since the audit"
   )
   assert(
      r.cargo_test_sha256 == sys.SYSTEM_sha(log)
         and r.cargo_test_list_sha256 == sys.SYSTEM_sha(inventory),
      "Test inventory or log differs from the audit"
   )
   assert(
      r.contracts_sha256 == sys.SYSTEM_sha(dir .. "/contracts.json"),
      "Physical evidence differs from the audit"
   )
   if action == "collect" then
      r.evidence = json.JSON_object({
         [log] = r.cargo_test_sha256,
         [inventory] = r.cargo_test_list_sha256,
         [dir .. "/contracts.json"] = r.contracts_sha256,
      })
      for _, d in ipairs({ dir, "temp/reports/browser", "temp/reports/review" }) do
         if uv.fs_stat(d) then
            for _, p in ipairs(sys.SYSTEM_files(d)) do
               local t = uv.fs_stat(p).mtime
               if
                  audit_allowed(p)
                  and (
                     t.sec > r.started.sec
                     or t.sec == r.started.sec and t.nsec >= r.started.nsec
                  )
               then
                  r.evidence[p] = sys.SYSTEM_sha(p)
               end
            end
         end
      end
      audit_save(r)
   else
      assert(
         r.evidence and r.evidence[log] == r.cargo_test_sha256,
         "Collect the evidence before packaging"
      )
      files[#files + 1] = record
      for p, hash in pairs(r.evidence) do
         assert(
            audit_allowed(p) and sys.SYSTEM_sha(p) == hash,
            "Evidence changed: " .. p
         )
         files[#files + 1] = p
      end
      table.sort(files)
      sys.SYSTEM_mkdir("temp/build")
      sys.SYSTEM_mkdir("release")
      local scratch = sys.SYSTEM_scratch("package")
      local tmp = scratch .. "/sources.zip"
      sys.SYSTEM_spawn(
         { "zip", "-q", "-X", tmp, "-@" },
         { input = table.concat(files, "\n") .. "\n" }
      )
      sys.SYSTEM_spawn({ "unzip", "-tq", tmp })
      assert(uv.fs_rename(tmp, "release/stirling-sources.zip"))
      sys.SYSTEM_remove(scratch)
      print("Created release/stirling-sources.zip")
   end
end

return exports

-- EOF
