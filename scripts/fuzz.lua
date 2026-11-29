local sys = require("scripts.lib.system")

local fuzz = {}
local json = require("scripts.lib.json")

--- Prime each campaign with short commands that immediately advance across an event.
function fuzz.FUZZ_seed(dir, target)
   sys.SYSTEM_mkdir(dir)
   if target == "calibration" then
      sys.SYSTEM_write(dir .. "/low", string.rep(string.char(0), 5))
      sys.SYSTEM_write(dir .. "/high", string.rep(string.char(255), 5))
      return
   end
   for line in
      sys.SYSTEM_read("tests/verification/fuzz/seeds.tsv"):gmatch("[^\r\n]+")
   do
      local name, hex = line:match("^([%w_]+)\t(%x+)$")
      assert(name and #hex % 2 == 0, "Malformed physical fuzz seed")
      local bytes = hex:gsub("%x%x", function(pair)
         return string.char(tonumber(pair, 16))
      end)
      sys.SYSTEM_write(dir .. "/" .. name, bytes)
   end
end

--- Record a target's input corpus, command, versions, exit status and reproducer files.
function fuzz.FUZZ_target(base, target, command, runs, versions)
   local dir = "temp/reports/validation"
   local corpus = base .. "/corpus/" .. target
   local artifacts = base .. "/artifacts/" .. target
   fuzz.FUZZ_seed(corpus, target)
   sys.SYSTEM_mkdir(artifacts)
   sys.SYSTEM_mkdir(dir)
   for _, flag in ipairs({
      "-runs=" .. runs,
      "-max_len=96",
      "-seed=4701",
      "-artifact_prefix=" .. assert(sys.uv.fs_realpath(artifacts)) .. "/",
   }) do
      command[#command + 1] = flag
   end
   local function hashes(path)
      local files = json.JSON_object()
      for _, file in ipairs(sys.SYSTEM_files(path)) do
         files[file] = sys.SYSTEM_sha(file)
      end
      return files
   end
   local evidence = {
      commit = os.getenv("GITHUB_SHA") or json.null,
      run_id = os.getenv("GITHUB_RUN_ID") or json.null,
      run_attempt = os.getenv("GITHUB_RUN_ATTEMPT") or json.null,
      target = target,
      requested_runs = runs,
      command = command,
      versions = versions,
      platform = sys.uv.os_uname().machine,
      starting_corpus = hashes(corpus),
   }
   local out, diag, status = sys.SYSTEM_spawn(command, { allow_failure = true })
   local log = target == "engine" and "fuzz.txt" or "fuzz-calibration.txt"
   sys.SYSTEM_write(dir .. "/" .. log, diag .. out)
   evidence.log_sha256 = sys.SYSTEM_sha(dir .. "/" .. log)
   local completed = tonumber((diag .. out):match("Done (%d+) runs in "))
   evidence.completed_runs = completed or json.null
   evidence.status = status == 0
         and completed
         and completed >= runs
         and "passed"
      or "failed"
   evidence.exit_code = status
   evidence.final_corpus = hashes(corpus)
   evidence.artifacts = hashes(artifacts)
   sys.SYSTEM_write(
      dir .. "/fuzz-" .. target .. ".json",
      json.JSON_encode(evidence) .. "\n"
   )
   if evidence.status ~= "passed" then
      io.stderr:write(
         "Fuzz target "
            .. target
            .. " failed. See "
            .. dir
            .. "/"
            .. log
            .. "\n"
      )
   end
   return evidence.status == "passed"
end

--- Build the instrumented production engine and run the fixed-seed libFuzzer campaign.
function fuzz.FUZZ_runLocal()
   local base = "temp/fuzz-local"
   sys.SYSTEM_mkdir(base)
   local flags = {
      "rustc",
      "--edition=2024",
      "-Dwarnings",
      "-Copt-level=2",
      "-Clto=off",
      "-Ccodegen-units=1",
      "-Cembed-bitcode=no",
      "-Coverflow-checks=yes",
      "-Cpanic=abort",
      "-Cpasses=sancov-module",
      "-Cllvm-args=-sanitizer-coverage-level=3",
      "-Cllvm-args=-sanitizer-coverage-inline-8bit-counters",
      "-Cllvm-args=-sanitizer-coverage-pc-table",
   }
   --- Compile with coverage instrumentation for libFuzzer.
   local function fuzz_instrument(args)
      local cmd = { table.unpack(flags) }
      for _, value in ipairs(args) do
         cmd[#cmd + 1] = value
      end
      sys.SYSTEM_spawn(cmd, { echo = true })
   end
   local model = base .. "/libstirling_engine.rlib"
   fuzz_instrument({
      "--crate-type=rlib",
      "--crate-name",
      "stirling_engine",
      "-Funsafe-code",
      "crates/engine/src/lib.rs",
      "-o",
      model,
   })
   local passed = true
   for _, target in ipairs({ "engine", "calibration" }) do
      local lib = base .. "/lib" .. target .. "_inputs.a"
      local executable = base .. "/" .. target .. "-inputs"
      fuzz_instrument({
         "--crate-type=staticlib",
         "--cfg",
         target .. "_target",
         "--extern",
         "stirling_engine=" .. model,
         "tests/verification/fuzz/fuzz_targets/local.rs",
         "-o",
         lib,
      })
      sys.SYSTEM_run(
         "clang++",
         "-fsanitize=fuzzer",
         lib,
         "-ldl",
         "-lpthread",
         "-lm",
         "-o",
         executable
      )
      local ok = fuzz.FUZZ_target(
         base,
         target,
         { executable, base .. "/corpus/" .. target },
         20000,
         {
            rustc = sys.SYSTEM_spawn({ "rustc", "-V" }):match("[^\n]+"),
            clang = sys.SYSTEM_spawn({ "clang++", "--version" })
               :match("[^\n]+"),
         }
      )
      passed = passed and ok
   end
   assert(passed, "Incomplete Clang fuzz campaign")
end

return fuzz

-- EOF
