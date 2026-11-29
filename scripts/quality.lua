--- Quality gates shared by local development and CI.
local system = require("scripts.lib.system")
local json = require("scripts.lib.json")
local quality = {}

--- Reject dependencies that couple numerical code to presentation or the browser.
local function quality_checkBoundaries()
   local metadata = json.JSON_decode(system.SYSTEM_spawn({
      "cargo",
      "metadata",
      "--format-version",
      "1",
      "--no-deps",
      "--locked",
   }))
   local allowed = {
      engine = {},
      experiment = { engine = true },
      lesson = { experiment = true },
      scene = { engine = true, experiment = true },
      inspector = { engine = true, experiment = true, lesson = true },
      app = {
         engine = true,
         experiment = true,
         lesson = true,
         scene = true,
         inspector = true,
      },
   }
   local found = {}
   for _, package in ipairs(metadata.packages) do
      local owner = package.name:match("^stirling%-(.+)$")
      assert(allowed[owner], "Unexpected workspace member: " .. package.name)
      found[owner] = true
      for _, dependency in ipairs(package.dependencies) do
         local name = dependency.name:match("^stirling%-(.+)$")
         assert(
            not name or allowed[owner][name],
            package.name .. " depends on " .. dependency.name
         )
         assert(
            owner ~= "engine",
            "The numerical engine must build with the standard library alone"
         )
      end
   end
   for name in pairs(allowed) do
      assert(found[name], "Missing workspace member: " .. name)
   end
end

--- Validate syntax and check that all maintained code passes both Lua tools.
function quality.QUALITY_lintLua()
   for _, tree in ipairs({ "scripts", "tests/verification" }) do
      for _, path in ipairs(system.SYSTEM_files(tree)) do
         if path:match("%.lua$") then
            assert(loadfile(path))
         end
      end
   end
   system.SYSTEM_spawn({
      "temp/tools/bin/stylua",
      "--config-path",
      "tools/stylua/stylua.toml",
      "--check",
      "scripts",
      "tests/verification",
   }, { echo = true })
   system.SYSTEM_spawn({
      "temp/tools/bin/selene",
      "--config",
      "tools/selene/selene.toml",
      "scripts",
      "tests/verification",
   }, { echo = true })
end

--- Check production feature sets, every native target and the compiled mock.
function quality.QUALITY_check()
   quality_checkBoundaries()
   local commands = {
      { "cargo", "fmt", "--all", "--check" },
      {
         "cargo",
         "fmt",
         "--manifest-path",
         "tests/wasm/Cargo.toml",
         "--all",
         "--check",
      },
      {
         "cargo",
         "fmt",
         "--manifest-path",
         "tests/verification/fuzz/Cargo.toml",
         "--all",
         "--check",
      },
      { "cargo", "verify-native" },
      { "cargo", "verify-wasm" },
      {
         "cargo",
         "check",
         "--workspace",
         "--locked",
         "--all-targets",
         "--no-default-features",
      },
      {
         "cargo",
         "doc",
         "--workspace",
         "--all-features",
         "--no-deps",
         "--locked",
      },
      {
         "cargo",
         "clippy",
         "--manifest-path",
         "tests/wasm/Cargo.toml",
         "--workspace",
         "--lib",
         "--target",
         "wasm32-unknown-unknown",
         "--locked",
         "--",
         "-Dwarnings",
      },
   }
   for _, command in ipairs(commands) do
      system.SYSTEM_spawn(command, { echo = true })
   end
end

return quality

-- EOF
