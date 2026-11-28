-- W3C WebDriver client. The browser and driver are ordinary external binaries.
local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local uv = sys.uv
local W = {}
W.__index = W
local key = "element-6066-11e4-a52e-4f735466cecf"
--- Send a WebDriver command and propagate protocol errors.
-- @param self table Active browser session.
-- @param method string HTTP method.
-- @param path string WebDriver endpoint relative to the session.
-- @param data table Optional JSON payload.
-- @return any Protocol response value.
function W.WEBDRIVER_request(self, method, path, data)
   local args = {
      "curl",
      "--silent",
      "--show-error",
      "--max-time",
      "45",
      "--request",
      method,
      self.base .. path,
   }
   if data then
      args[#args + 1] = "--header"
      args[#args + 1] = "Content-Type: application/json"
      args[#args + 1] = "--data-binary"
      args[#args + 1] = "@-"
   end
   local value = json.JSON_decode(
      sys.SYSTEM_spawn(args, { input = data and json.JSON_encode(data) })
   ).value
   if type(value) == "table" and value.error then
      error(value.error .. ": " .. tostring(value.message), 0)
   end
   return value
end
--- Create a browser session and configure its timeouts.
-- @param engine string Browser name.
-- @param port number Loopback TCP port.
-- @param download string Absolute download directory.
-- @return table Open WebDriver session.
function W.WEBDRIVER_new(engine, port, download, density)
   local d =
      setmetatable({ engine = engine, base = "http://127.0.0.1:" .. port }, W)
   local caps = { browserName = engine }
   if engine == "chrome" then
      caps["goog:chromeOptions"] = {
         args = {
            "--headless",
            "--no-sandbox",
            "--disable-dev-shm-usage",
            "--enable-features=WebMCP",
         },
         prefs = {
            ["download.default_directory"] = download,
            ["download.prompt_for_download"] = false,
         },
      }
   else
      caps["moz:firefoxOptions"] = {
         args = { "-headless" },
         prefs = {
            ["layout.css.devPixelsPerPx"] = density and tostring(density),
            ["dom.modelcontext.enabled"] = true,
            ["dom.modelcontext.testing.enabled"] = true,
            ["browser.download.folderList"] = 2,
            ["browser.download.dir"] = download,
            ["browser.helperApps.neverAsk.saveToDisk"] = "text/csv,application/json,application/octet-stream",
            ["browser.download.alwaysOpenPanel"] = false,
         },
      }
   end
   if engine == "chrome" and os.getenv("CHROME_BIN") then
      caps["goog:chromeOptions"].binary = os.getenv("CHROME_BIN")
   end
   if engine == "firefox" and os.getenv("FIREFOX_BIN") then
      caps["moz:firefoxOptions"].binary = os.getenv("FIREFOX_BIN")
   end
   local session = d:WEBDRIVER_request(
      "POST",
      "/session",
      { capabilities = { alwaysMatch = caps } }
   )
   d.base = d.base .. "/session/" .. assert(session.sessionId)
   d:WEBDRIVER_request(
      "POST",
      "/timeouts",
      { implicit = 0, pageLoad = 60000, script = 30000 }
   )
   return d
end
--- Resolve a CSS selector to a WebDriver element identifier.
-- @param selector string CSS selector.
-- @return string Element identifier.
function W:WEBDRIVER_find(selector)
   return self:WEBDRIVER_request(
      "POST",
      "/element",
      { using = "css selector", value = selector }
   )[key]
end
--- Count the elements matching a CSS selector.
-- @param selector string CSS selector.
-- @return integer Number of matches.
function W:WEBDRIVER_count(selector)
   return #self:WEBDRIVER_request(
      "POST",
      "/elements",
      { using = "css selector", value = selector }
   )
end
--- Send a command to the selected DOM element.
-- @param sel string CSS selector.
-- @param method string HTTP method.
-- @param path string Element-relative WebDriver endpoint.
-- @param data table Optional JSON payload.
-- @return any Element command result.
function W:WEBDRIVER_element(sel, method, path, data)
   return self:WEBDRIVER_request(
      method,
      "/element/" .. self:WEBDRIVER_find(sel) .. "/" .. path,
      data
   )
end
--- Read a named DOM attribute.
-- @param sel string CSS selector.
-- @param name string Attribute or evidence name.
-- @return any Attribute value or the JSON null sentinel.
function W:WEBDRIVER_attr(sel, name)
   return self:WEBDRIVER_element(sel, "GET", "attribute/" .. name)
end
--- Send a key to the selected element.
-- @param sel string CSS selector.
-- @param value any Input value.
function W:WEBDRIVER_press(sel, value)
   self:WEBDRIVER_element(
      sel,
      "POST",
      "value",
      { text = value, value = { value } }
   )
end
--- Activate the selected element through WebDriver.
-- @param sel string CSS selector.
function W:WEBDRIVER_click(sel)
   self:WEBDRIVER_element(sel, "POST", "click", json.JSON_object())
end
--- Read the CSS bounding rectangle.
-- @param sel string CSS selector.
-- @return table Bounding rectangle in CSS pixels.
function W:WEBDRIVER_rect(sel)
   return self:WEBDRIVER_element(sel, "GET", "rect")
end
--- Poll a predicate until it succeeds or its deadline expires.
-- @param predicate function Condition polled until satisfied.
-- @param message string Failure diagnostic.
-- @param ms number Optional timeout in milliseconds.
function W:WEBDRIVER_wait(predicate, message, ms)
   local end_time = uv.hrtime() / 1e6 + (ms or 10000)
   local cause
   repeat
      local ok, result = pcall(predicate)
      if ok and result then
         return result
      end
      if not ok then
         cause = result
      end
      uv.sleep(50)
   until uv.hrtime() / 1e6 > end_time
   error(message .. (cause and " (" .. cause .. ")" or ""), 0)
end
--- Wait for an element to appear in the document.
-- @param sel string CSS selector.
function W:WEBDRIVER_has(sel)
   return self:WEBDRIVER_wait(function()
      return self:WEBDRIVER_count(sel) > 0
   end, "Missing " .. sel)
end
--- Release the remote WebDriver session.
function W:WEBDRIVER_close()
   self:WEBDRIVER_request("DELETE", "")
end
return W

-- EOF
