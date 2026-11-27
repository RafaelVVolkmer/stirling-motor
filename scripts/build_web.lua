--- Assemble public files from Cargo's reported artifacts and the web source.
local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local uv = sys.uv
local web = "apps/stirling/web"
local exports = {}

--- Return compiler artifacts for the requested locked release build.
local function build_artifacts(options)
   local cmd = {
      "cargo",
      "build",
      "--release",
      "--locked",
      "--message-format=json-render-diagnostics",
      table.unpack(options),
   }
   local out, log = sys.SYSTEM_spawn(cmd)
   io.stderr:write(log)
   local artifacts, defaults = {}, nil
   for line in out:gmatch("[^\r\n]+") do
      local message = json.JSON_decode(line)
      if message.reason == "compiler-artifact" then
         artifacts[#artifacts + 1] = message
      elseif message.reason == "build-script-executed" then
         local file = message.out_dir .. "/ui-defaults.json"
         if uv.fs_stat(file) then
            defaults = file
         end
      end
   end
   return artifacts, defaults
end

--- Stage native executable targets, including the three application utilities.
local function build_native(stage)
   local count = 0
   for _, item in
      ipairs(build_artifacts({ "--workspace", "--bins", "--examples" }))
   do
      if type(item.executable) == "string" then
         local name = assert(item.executable:match("([^/\\]+)$"))
         local file = stage .. "/bin/" .. name
         assert(not uv.fs_stat(file), "Duplicate release executable: " .. name)
         assert(uv.fs_copyfile(item.executable, file))
         count = count + 1
      end
   end
   assert(count > 0, "Cargo reported no native executables")
end

--- Generate the ES module and keep its WASM URL relative to the module.
local function build_bindings(stage)
   local artifacts, defaults = build_artifacts({
      "-p",
      "stirling-app",
      "--lib",
      "--target",
      "wasm32-unknown-unknown",
   })
   local module
   for _, item in ipairs(artifacts) do
      if item.target.name == "stirling_ranim" then
         for _, file in ipairs(item.filenames) do
            if file:match("%.wasm$") then
               module = file
            end
         end
      end
   end
   local bindings = stage .. "/bindings"
   sys.SYSTEM_run(
      "wasm-bindgen",
      assert(module, "Missing application WASM"),
      "--target",
      "web",
      "--out-dir",
      bindings,
      "--out-name",
      "stirling_ranim",
      "--no-typescript"
   )
   local js = sys.SYSTEM_read(bindings .. "/stirling_ranim.js")
   local count
   js, count = js:gsub(
      "new URL%('stirling_ranim_bg%.wasm', import%.meta%.url%)",
      "new URL('../wasm/stirling_ranim_bg.wasm', import.meta.url)"
   )
   assert(
      count == 1 and js:find("__wbg_init as default", 1, true),
      "Unexpected wasm-bindgen web module"
   )
   local assets = stage .. "/dist/assets/"
   sys.SYSTEM_write(assets .. "js/stirling_ranim.js", js .. [=[

const startup = __wbg_init();
const playerPage = globalThis.document?.documentElement;
if (playerPage?.hasAttribute("data-webmcp-status")) {
    try {
        document.modelContext?.waitForToolsUntil?.(startup);
    } catch (reason) {
        console.warn("WebMCP discovery delay unavailable", reason);
    }
    startup.catch(() => { playerPage.dataset.webmcpStatus = "startup-failed"; });
}
await startup;
]=])
   assert(
      uv.fs_rename(
         bindings .. "/stirling_ranim_bg.wasm",
         assets .. "wasm/stirling_ranim_bg.wasm"
      )
   )
   return json.JSON_decode(
      sys.SYSTEM_read(assert(defaults, "Missing XML message catalog"))
   )
end

--- Replace finished release groups and restore the previous build on error.
local function build_publish(stage)
   sys.SYSTEM_mkdir("release")
   local replaced, installed = {}, {}
   local ok, message = pcall(function()
      for _, name in ipairs({ "bin", "specs", "dist" }) do
         local path = "release/" .. name
         if uv.fs_stat(path) then
            assert(uv.fs_rename(path, stage .. "/previous-" .. name))
            replaced[#replaced + 1] = name
         end
         assert(uv.fs_rename(stage .. "/" .. name, path))
         installed[#installed + 1] = name
      end
   end)
   if not ok then
      for _, name in ipairs(installed) do
         assert(uv.fs_rename("release/" .. name, stage .. "/" .. name))
      end
      for _, name in ipairs(replaced) do
         assert(uv.fs_rename(stage .. "/previous-" .. name, "release/" .. name))
      end
      error(message, 0)
   end
end

--- Compile the native tools and browser application and assemble the release.
function exports.BUILD_WEB_build()
   assert(
      sys.SYSTEM_spawn({ "wasm-bindgen", "--version" })
         :match("^wasm%-bindgen 0%.2%.130%s*$"),
      "Install wasm-bindgen-cli 0.2.130"
   )
   local stage = sys.SYSTEM_scratch("release")
   for _, name in ipairs({
      "bin",
      "specs",
      "dist/assets/icons",
      "dist/assets/css",
      "dist/assets/js",
      "dist/assets/wasm",
      "dist/licenses",
   }) do
      sys.SYSTEM_mkdir(stage .. "/" .. name)
   end
   build_native(stage)
   local messages = build_bindings(stage)
   for _, pair in ipairs({
      { "index.html", "index.html" },
      { "pages/benchmark.html", "benchmark.html" },
      {
         "assets/icons/stirling-favicon.ico",
         "assets/icons/stirling-favicon.ico",
      },
      { "style/benchmark.css", "assets/css/benchmark.css" },
      { "vendor/carbon/LICENSE.txt", "licenses/carbon-LICENSE.txt" },
   }) do
      local source, dest = web .. "/" .. pair[1], stage .. "/dist/" .. pair[2]
      if source:match("%.html$") then
         local page = sys.SYSTEM_read(source)
            :gsub("{{([%w_.%-]+)}}", function(key)
               local value =
                  assert(messages[key], "Unknown HTML message: " .. key)
               return (
                  value
                     :gsub("&", "&amp;")
                     :gsub("<", "&lt;")
                     :gsub(">", "&gt;")
                     :gsub('"', "&quot;")
               )
            end)
         sys.SYSTEM_write(dest, page)
      else
         assert(uv.fs_copyfile(source, dest))
      end
   end
   sys.SYSTEM_write(
      stage .. "/dist/assets/css/player.css",
      sys.SYSTEM_read(web .. "/style/player.css")
         .. sys.SYSTEM_read(web .. "/formatting/layout.css")
   )
   for _, name in ipairs({ "equations.json", "manifest.json" }) do
      assert(
         uv.fs_copyfile(
            "crates/lesson/content/" .. name,
            stage .. "/specs/" .. name
         )
      )
   end
   assert(
      uv.fs_copyfile("crates/lesson/locales/ui.xml", stage .. "/specs/ui.xml")
   )
   sys.SYSTEM_write(stage .. "/dist/.nojekyll", "")
   build_publish(stage)
   sys.SYSTEM_remove(stage)
   print("Built release/dist, release/specs and release/bin.")
end

return exports

-- EOF
