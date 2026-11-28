local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local uv = sys.uv
local dir = "temp/reports/validation"
local record = dir .. "/validation.json"
local log = dir .. "/cargo-test.txt"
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
-- @param formal function Execute the formal identities.
function exports.AUDIT_execute(action, formal)
   sys.SYSTEM_mkdir(dir)
   local files, digest = audit_inputs()
   if action == "audit" or action == "audit-native" then
      os.remove(record)
      local sec, usec = uv.gettimeofday()
      local native = action == "audit-native"
      local cmd = { "cargo", "test", "--workspace" }
      if native then
         cmd[#cmd + 1] = "--offline"
         cmd[#cmd + 1] = "--no-default-features"
      end
      for _, v in ipairs({ "--release", "--locked", "--", "--show-output" }) do
         cmd[#cmd + 1] = v
      end
      local tests, diagnostics = sys.SYSTEM_spawn(cmd, { echo = true })
      sys.SYSTEM_write(log, diagnostics .. tests)
      local count = 0
      for n in tests:gmatch("test result: ok%. (%d+) passed") do
         count = count + tonumber(n)
      end
      assert(count > 0, "No completed test suite")
      formal()
      local commit, _, status = sys.SYSTEM_spawn(
         { "git", "rev-parse", "--verify", "HEAD" },
         { allow_failure = true }
      )
      local bundled = {}
      for _, p in ipairs(sys.SYSTEM_files("crates/scene/assets")) do
         if p:match("%.gz$") then
            bundled[p] = sys.SYSTEM_sha(p)
         end
      end
      audit_save({
         utc = os.date("!%Y-%m-%dT%H:%M:%SZ", sec),
         started = { sec = sec, nsec = usec * 1000 },
         source_sha256 = digest,
         commit = status == 0 and commit:match("%x+") or json.null,
         profile = native and "workspace release offline, no default features"
            or "workspace release",
         rustc = sys.SYSTEM_spawn({ "rustc", "-V" }):match("[^\n]+"),
         rust_tests_passed = count,
         smt_properties = 5,
         z3 = sys.SYSTEM_spawn({ "z3", "--version" }):match("[^\n]+"),
         cargo_test_sha256 = sys.SYSTEM_sha(log),
         bundled_assets_sha256 = bundled,
         calibration = "Estimated parameters. No prototype measurements.",
      })
      return
   end
   local r = json.JSON_decode(sys.SYSTEM_read(record))
   assert(
      r.source_sha256 == digest,
      "Source files have changed since the audit"
   )
   assert(
      r.cargo_test_sha256 == sys.SYSTEM_sha(log),
      "Test log differs from the audit"
   )
   if action == "collect" then
      r.evidence = json.JSON_object({ [log] = r.cargo_test_sha256 })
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
