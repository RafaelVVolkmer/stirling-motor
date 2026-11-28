local sys = require("scripts.lib.system")

local fuzz = {}

--- Prime each campaign with short commands that immediately advance across an event.
function fuzz.FUZZ_seed(dir)
   sys.SYSTEM_mkdir(dir)
   for i, name in ipairs({ "burnout", "contact", "reengagement", "stop" }) do
      sys.SYSTEM_write(
         dir .. "/" .. name,
         string.char(i * 16 + (5 - i * 16) % 6, 255, 5, 255)
      )
   end
end

--- Build the instrumented production engine and run the fixed-seed libFuzzer campaign.
function fuzz.FUZZ_runLocal()
   local base = "temp/fuzz-local"
   sys.SYSTEM_mkdir(base)
   local lib = base .. "/libengine_inputs.a"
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
   fuzz_instrument({
      "--crate-type=staticlib",
      "--extern",
      "stirling_engine=" .. model,
      "tests/verification/fuzz/fuzz_targets/local.rs",
      "-o",
      lib,
   })
   local executable = base .. "/engine-inputs"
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
   local corpus = base .. "/corpus"
   fuzz.FUZZ_seed(corpus)
   sys.SYSTEM_evidence("fuzz.txt", {
      executable,
      corpus,
      "-runs=20000",
      "-max_len=96",
      "-seed=4701",
      "-artifact_prefix=" .. base .. "/",
   }, true)
end

return fuzz

-- EOF
