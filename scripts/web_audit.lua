local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local dir = "temp/reports/validation"

local web_audit = {}

--- Audit the two supported browser engines and record page performance.
function web_audit.WEB_AUDIT_run()
   sys.SYSTEM_mkdir(dir)
   sys.SYSTEM_mkdir("temp/reports/browser")
   local fixtures = {}
   for _, width in ipairs({ 390, 1280 }) do
      local fixture = ("audit-%d.html"):format(width)
      local markup = ("<!doctype html><html lang='en'><meta charset='utf-8'><title>Motor de Stirling</title><main><iframe title='Motor de Stirling' src='./' width='%d' height='900'></iframe></main></html>"):format(
         width
      )
      fixtures["/" .. fixture] = markup
   end
   require("scripts.browser").BROWSER_withServer(function(url)
      for _, width in ipairs({ 390, 1280 }) do
         local fixture = ("audit-%d.html"):format(width)
         for _, browser in ipairs({ "chrome", "firefox" }) do
            local name = ("%s-%d-accessibility.json"):format(browser, width)
            local command = {
               "axe",
               url .. fixture,
               "--timeout",
               "120",
               "--load-delay",
               "10000",
               "--dir",
               "temp/reports/browser",
               "--save",
               name,
            }
            if browser == "firefox" then
               command[#command + 1] = "--browser"
               command[#command + 1] = "firefox"
            end
            sys.SYSTEM_spawn(command, { echo = true })
            local reports = json.JSON_decode(
               sys.SYSTEM_read("temp/reports/browser/" .. name)
            )
            if reports.violations then
               reports = { reports }
            end
            assert(
               #reports > 0 and reports[1].passes and #reports[1].passes > 0,
               "No accessibility checks completed"
            )
            for _, r in ipairs(reports) do
               for _, v in ipairs(r.violations) do
                  assert(
                     v.impact ~= "serious" and v.impact ~= "critical",
                     "Accessibility failure: " .. v.id
                  )
               end
            end
         end
      end
      sys.SYSTEM_run(
         "lighthouse",
         url,
         "--chrome-flags=--headless --no-sandbox",
         "--output=json",
         "--output-path=" .. dir .. "/lighthouse.json",
         "--quiet"
      )
   end, fixtures)
end

return web_audit

-- EOF
