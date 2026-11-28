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
   local renderer
   for _, item in
      ipairs(build_artifacts({ "--workspace", "--bins", "--examples" }))
   do
      if type(item.executable) == "string" then
         local name = assert(item.executable:match("([^/\\]+)$"))
         local file = stage .. "/bin/" .. name
         assert(not uv.fs_stat(file), "Duplicate release executable: " .. name)
         assert(uv.fs_copyfile(item.executable, file))
         if item.target.name == "render_review" then
            renderer = file
         end
         count = count + 1
      end
   end
   assert(count > 0, "Cargo reported no native executables")
   return assert(renderer, "Missing native scene renderer")
end

local function escape(value)
   return (
      value
         :gsub("&", "&amp;")
         :gsub("<", "&lt;")
         :gsub(">", "&gt;")
         :gsub('"', "&quot;")
   )
end

--- Populate the shared player fragment with its Portuguese labels and first recorded frame.
local function build_player(renderer, messages)
   local view = json.JSON_decode(sys.SYSTEM_spawn({ renderer, "--opening" }))
   local shell = sys.SYSTEM_read(web .. "/fragments/player.html")
   return (
      shell:gsub("<[%w][^<>]*>", function(tag)
         tag =
            tag:gsub(" data%-startup%-controls", " data-startup-controls inert")
         for _, attr in ipairs({ "title", "aria-label" }) do
            tag = tag:gsub(
               "(data%-i18n%-" .. attr:gsub("%-", "%%-") .. '="([%w_.%-]+)")',
               function(binding, key)
                  return binding
                     .. " "
                     .. attr
                     .. '="'
                     .. escape(assert(messages[key], key))
                     .. '"'
               end
            )
         end
         local id = tag:match(' id="([^"]+)"')
         if id == "scene-panel" then
            return tag:sub(1, -2)
               .. (' height="%d" viewBox="0 0 660 %d" preserveAspectRatio="xMidYMin meet">'):format(
                  view.height,
                  view.height
               )
               .. view.panel
         end
         local key = tag:match(' data%-i18n="([%w_.%-]+)"')
         return tag
            .. escape(key and assert(messages[key], key) or view[id] or "")
      end)
   )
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
   local wasm = bindings .. "/stirling_ranim_bg.wasm"
   local js_file = bindings .. "/stirling_ranim.js"
   local wasm_name = "stirling_ranim_bg."
      .. sys.SYSTEM_sha(wasm):sub(1, 16)
      .. ".wasm"
   local js, count = sys.SYSTEM_read(js_file):gsub(
      "new URL%('stirling_ranim_bg%.wasm', import%.meta%.url%)",
      "new URL('../wasm/" .. wasm_name .. "', import.meta.url)"
   )
   assert(
      count == 1 and js:find("__wbg_init as default", 1, true),
      "Unexpected wasm-bindgen web module"
   )
   sys.SYSTEM_write(js_file, js .. "\nawait __wbg_init();\n")
   local js_name = "stirling_ranim."
      .. sys.SYSTEM_sha(js_file):sub(1, 16)
      .. ".js"
   local assets = stage .. "/dist/assets/"
   assert(uv.fs_rename(wasm, assets .. "wasm/" .. wasm_name))
   assert(uv.fs_rename(js_file, assets .. "js/" .. js_name))
   -- Previous Pages documents and benchmark clients import this stable URL.
   sys.SYSTEM_write(
      assets .. "js/stirling_ranim.js",
      "export { default, initSync } from './" .. js_name .. "';\n"
   )
   local messages = json.JSON_decode(
      sys.SYSTEM_read(assert(defaults, "Missing XML message catalog"))
   )
   messages["asset.module"] = "./assets/js/" .. js_name
   messages["asset.wasm"] = "./assets/wasm/" .. wasm_name
   return messages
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
      "dist/assets/fonts",
      "dist/assets/images",
      "dist/assets/css",
      "dist/assets/js",
      "dist/assets/wasm",
      "dist/licenses",
   }) do
      sys.SYSTEM_mkdir(stage .. "/" .. name)
   end
   local renderer = build_native(stage)
   local messages = build_bindings(stage)
   local css = stage .. "/dist/assets/css/player.css"
   local player_css = sys.SYSTEM_read(web .. "/style/player.css")
      .. sys.SYSTEM_read(web .. "/formatting/layout.css")
   sys.SYSTEM_write(css, player_css)
   local stylesheet = "assets/css/player."
      .. sys.SYSTEM_sha(css):sub(1, 16)
      .. ".css"
   assert(uv.fs_copyfile(css, stage .. "/dist/" .. stylesheet))
   messages["asset.css"] = "./" .. stylesheet
   assert(uv.fs_copyfile("LICENSE", stage .. "/dist/licenses/LICENSE"))
   for _, pair in ipairs({
      { "index.html", "index.html" },
      { "pages/benchmark.html", "benchmark.html" },
      {
         "assets/images/opening-engine.webp",
         "assets/images/opening-engine.webp",
      },
      {
         "assets/icons/stirling-favicon.ico",
         "assets/icons/stirling-favicon.ico",
      },
      { "style/benchmark.css", "assets/css/benchmark.css" },
      { "vendor/carbon/LICENSE.txt", "licenses/carbon-LICENSE.txt" },
      { "vendor/plex/LICENSE.txt", "licenses/plex-LICENSE.txt" },
      {
         "vendor/plex/IBMPlexSans-Regular-Latin1.woff2",
         "assets/fonts/IBMPlexSans-Regular-Latin1.woff2",
      },
      {
         "vendor/plex/IBMPlexSans-SemiBold-Latin1.woff2",
         "assets/fonts/IBMPlexSans-SemiBold-Latin1.woff2",
      },
   }) do
      local source, dest = web .. "/" .. pair[1], stage .. "/dist/" .. pair[2]
      if source:match("%.html$") then
         local page = sys.SYSTEM_read(source)
            :gsub("{{([%w_.%-]+)}}", function(key)
               local value =
                  assert(messages[key], "Unknown HTML message: " .. key)
               return escape(value)
            end)
         if pair[1] == "index.html" then
            -- Embed the layout with its markup. Relative font URLs now start
            -- at the project page instead of the assets/css directory.
            page = page:gsub("/%* player%-styles %*/", function()
               return player_css:gsub('url%("%.%./', 'url("./assets/')
            end, 1)
            local player = build_player(renderer, messages)
            page = page:gsub("<!%-%-player%-%->", function()
               return player
            end, 1)
         end
         sys.SYSTEM_write(dest, page)
      else
         assert(uv.fs_copyfile(source, dest))
      end
   end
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
