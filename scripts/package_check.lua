--- Rebuild the exact source archive that will be published.
local sys = require("scripts.lib.system")
local uv = sys.uv
local package_check = {}

--- Check that each relative page dependency resolves in the assembled site.
local function package_check_page(site, name)
   local html = sys.SYSTEM_read(site .. "/" .. name)
   for _, attribute in ipairs({ "href", "src" }) do
      for uri in html:gmatch(attribute .. '="([^"]+)"') do
         local file = uri:match("^%./([^?#]+)")
         if file then
            assert(
               uv.fs_stat(site .. "/" .. file),
               "Missing page asset: " .. uri
            )
         end
      end
   end
end

--- Run release tests and build a deployable WASM site from a clean extraction.
function package_check.PACKAGE_CHECK_rebuild()
   local root = assert(uv.fs_realpath(sys.SYSTEM_scratch("package-check")))
   local archive = assert(uv.fs_realpath("release/stirling-sources.zip"))
   print("Checking extracted release in " .. root)
   local options = { cwd = root, echo = true }
   sys.SYSTEM_spawn({ "unzip", "-q", archive, "-d", root })
   local license = sys.SYSTEM_read("LICENSE")
   assert(
      sys.SYSTEM_read(root .. "/LICENSE") == license,
      "Source ZIP license differs"
   )
   sys.SYSTEM_spawn(
      { "cargo", "test", "--release", "--workspace", "--locked" },
      options
   )
   sys.SYSTEM_spawn(
      { arg[-1] or "lua", "scripts/stirling.lua", "build" },
      options
   )
   assert(
      sys.SYSTEM_sha(
         root .. "/apps/stirling/web/assets/icons/stirling-favicon.ico"
      )
         == sys.SYSTEM_sha(
            root .. "/release/dist/assets/icons/stirling-favicon.ico"
         ),
      "Published icon differs from source"
   )
   assert(
      sys.SYSTEM_read(root .. "/release/specs/ui.xml")
         == sys.SYSTEM_read(root .. "/crates/lesson/locales/ui.xml")
   )
   local site = root .. "/release/dist"
   assert(
      sys.SYSTEM_read(site .. "/licenses/LICENSE") == license,
      "Site license differs"
   )
   package_check_page(site, "index.html")
   package_check_page(site, "benchmark.html")
   local html = sys.SYSTEM_read(site .. "/index.html")
   local module = assert(html:match('rel="modulepreload" href="%./([^"]+)"'))
   local wasm = assert(html:match('href="%./(assets/wasm/[^"]+)"'))
   local benchmark = sys.SYSTEM_read(site .. "/benchmark.html")
   local css = assert(benchmark:match('rel="stylesheet" href="%./([^"]+)"'))
   local inline = assert(html:match("<style>(.-)</style>"))
   assert(
      inline
         == sys.SYSTEM_read(site .. "/" .. css)
            :gsub('url%("%.%./', 'url("./assets/'),
      "Opening layout differs from the distributed stylesheet"
   )
   for font in inline:gmatch('url%("%./([^"]+)"%)') do
      assert(
         uv.fs_stat(site .. "/" .. font),
         "Missing inline style asset: " .. font
      )
   end
   for _, asset in ipairs({ module, wasm, css }) do
      assert(
         sys.SYSTEM_sha(site .. "/" .. asset):sub(1, 16)
            == asset:match("%.([%da-f]+)%.[%a]+$"),
         "Content fingerprint differs: " .. asset
      )
   end
   assert(html:find('import("./' .. module .. '")', 1, true))
   assert(
      sys.SYSTEM_read(site .. "/" .. module)
         :find("../" .. wasm:sub(#"assets/" + 1), 1, true)
   )
   for _, name in ipairs({ "equations.json", "manifest.json" }) do
      assert(
         sys.SYSTEM_read(root .. "/release/specs/" .. name)
            == sys.SYSTEM_read(root .. "/crates/lesson/content/" .. name)
      )
   end
   local suffix = string.sub(package.config, 1, 1) == "\\" and ".exe" or ""
   for _, name in ipairs({ "experiment", "benchmark", "render_review" }) do
      assert(uv.fs_stat(root .. "/release/bin/" .. name .. suffix))
   end
   sys.SYSTEM_write(root .. "/LICENSE", license .. "\n")
   local _, diagnostics, status = sys.SYSTEM_spawn(
      { arg[-1] or "lua", "scripts/stirling.lua", "package" },
      { cwd = root, allow_failure = true }
   )
   assert(
      status ~= 0
         and diagnostics:find(
            "Source files have changed since the audit",
            1,
            true
         ),
      "Editing only LICENSE must invalidate the audit"
   )
   sys.SYSTEM_remove(root)
   print("Verified clean source build and all release paths.")
end

return package_check

-- EOF
