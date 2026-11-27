local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local dir = "temp/reports/validation"

local recording = {}

--- Compare native recording behavior and compiled WebAssembly metrics.
function recording.RECORDING_check()
   sys.SYSTEM_run(
      "cargo",
      "test",
      "--release",
      "--locked",
      "-p",
      "stirling-app",
      "--test",
      "canvas_mock"
   )
   local base = "temp/target-wasm-check"
   sys.SYSTEM_run(
      "cargo",
      "build",
      "--release",
      "--locked",
      "--manifest-path",
      "tests/wasm/Cargo.toml",
      "--target",
      "wasm32-unknown-unknown",
      "--target-dir",
      base
   )
   local bindings = base .. "/bindings"
   sys.SYSTEM_mkdir(bindings)
   sys.SYSTEM_run(
      "wasm-bindgen",
      base .. "/wasm32-unknown-unknown/release/stirling_wasm_check.wasm",
      "--target",
      "nodejs",
      "--out-dir",
      bindings,
      "--no-typescript"
   )
   local entry = bindings .. "/stirling_wasm_check.js"
   sys.SYSTEM_write(
      entry,
      sys.SYSTEM_read(entry) .. "\nmodule.exports.verify();\n"
   )
   local report = json.JSON_decode(
      sys.SYSTEM_spawn(
         { "node", entry },
         { stdout_path = base .. "/metrics.json" }
      )
   )
   assert(report.frames == 480 and report.backgroundCopies == 480)
   report.wasmSha256 =
      sys.SYSTEM_sha(bindings .. "/stirling_wasm_check_bg.wasm")
   report.bindingsSha256 = sys.SYSTEM_sha(entry)
   sys.SYSTEM_mkdir(dir)
   sys.SYSTEM_write(
      dir .. "/canvas-mock.json",
      json.JSON_encode(report) .. "\n"
   )
end

return recording

-- EOF
