local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local Driver = require("scripts.lib.webdriver")
local uv = sys.uv
local enter, escape, home, finish =
   utf8.char(0xe007), utf8.char(0xe00c), utf8.char(0xe011), utf8.char(0xe010)
--- Start a browser driver and retain its process handle.
local function browser_child(program, args)
   local h
   h = assert(
      uv.spawn(program, { args = args, stdio = { nil, nil, 2 } }, function()
         h:close()
      end)
   )
   return h
end
--- Poll the local service until it accepts a request.
local function browser_waitHttp(url)
   for _ = 1, 150 do
      local _, _, code = sys.SYSTEM_spawn(
         { "curl", "-fsS", "--max-time", "1", url },
         { allow_failure = true }
      )
      if code == 0 then
         return
      end
      uv.sleep(100)
   end
   error("Service did not start at " .. url)
end
--- Serve the built site for the duration of a callback.
local function browser_withServer(fn, fixtures)
   local server, url = require("scripts.serve").SERVE_start(0, fixtures)
   local ok, err = xpcall(function()
      fn(url)
   end, debug.traceback)
   server:close()
   if not ok then
      error(err, 0)
   end
end
local sizes = {
   { 320, 667 },
   { 390, 667 },
   { 844, 390 },
   { 1366, 768 },
   { 1600, 900 },
   {
      390,
      900,
   },
   {
      1280,
      900,
   },
   { 1344, 748 },
}
--- Build a fixture with selectable CSS viewport dimensions.
local function browser_viewportFixture()
   local options, css = {}, {}
   for i, size in ipairs(sizes) do
      options[i] = ("<input type=radio name=size id=s%d %s>"):format(
         i,
         i == 6 and "checked" or ""
      )
      css[i] = ("#s%d:checked ~ iframe{width:%dpx;height:%dpx}"):format(
         i,
         size[1],
         size[2]
      )
   end
   return "<!doctype html><meta charset=utf-8><title>Viewport fixture</title><style>body{margin:0}iframe{display:block;border:0}"
      .. table.concat(css)
      .. "</style>"
      .. table.concat(options)
      .. "<iframe src='./'></iframe>"
end
--- Switch the browsing context to the requested viewport.
local function browser_viewport(d, index)
   d:WEBDRIVER_request("POST", "/frame", { id = json.null })
   d:WEBDRIVER_click("#s" .. index)
   d:WEBDRIVER_request("POST", "/frame", { id = 0 })
   d:WEBDRIVER_wait(function()
      return math.abs(d:WEBDRIVER_rect("html").width - sizes[index][1]) < 1
   end, "Incorrect CSS viewport")
end
--- Check the paused canvas and its real SVG hit targets after viewport changes.
local function browser_density(d, url, download, density, prior)
   if not prior then
      d:WEBDRIVER_request("POST", "/url", { url = url .. "viewport-test.html" })
      d:WEBDRIVER_request("POST", "/frame", { id = 0 })
      d:WEBDRIVER_has("#stirling-player:not([data-opening]) #physics-panel")
   end
   local time = d:WEBDRIVER_attr("#engine-interaction", "data-time")
   local angle = d:WEBDRIVER_attr("#engine-interaction", "data-angle")
   if prior then
      assert(time == prior.time and angle == prior.angle)
      d:WEBDRIVER_wait(function()
         return d:WEBDRIVER_request("POST", "/execute/sync", {
            script = [[const c = document.querySelector('#scene-canvas');
               const scale = Math.min(2,Math.max(0.5,Math.ceil(c.getBoundingClientRect().width*devicePixelRatio/400)/4));
               return Math.abs(devicePixelRatio-arguments[0]) < 0.02 && c.width === 1600*scale;]],
            args = { density },
         })
      end, "Stationary viewport did not redraw at the new DPR")
   end
   local rows, warm = {}, nil
   -- Repeat the same raster sizes after one warm pass and record WASM memory.
   for cycle = 1, 3 do
      for _, index in ipairs({ 7, 6, 5 }) do
         browser_viewport(d, index)
         local row = d:WEBDRIVER_wait(
            function()
               return d:WEBDRIVER_request("POST", "/execute/sync", {
                  script = [=[return (async () => {
                  const c = document.querySelector('#scene-canvas');
                  const r = c.getBoundingClientRect(), dpr = devicePixelRatio;
                  const scale = Math.min(2, Math.max(0.5, Math.ceil(r.width*dpr/400)/4));
                  if (c.width !== 1600*scale || c.height !== 700*scale) return false;
                  const ctx = c.getContext('2d');
                  const buf = ctx.getImageData(0,0,Math.round(900*scale),c.height);
                  const pixel = (x,y) => 4*(Math.floor(y*scale)*buf.width + Math.floor(x*scale));
                  const view = document.querySelector('.engine-stage').getBoundingClientRect();
                  for (const [x,y,id] of [[546,85,'flywheel'],[438,198,'upper_shell']]) {
                     const left = r.left+x*r.width/1600, top = r.top+y*r.height/700;
                     if (left < view.left || left >= view.right || top < view.top || top >= view.bottom) return false;
                     const hit = document.elementFromPoint(left,top);
                     if (hit?.closest('.component-hit')?.dataset.component !== id) return false;
                     const i = pixel(x,y), [red,green,blue] = buf.data.subarray(i,i+3);
                     if (id === 'upper_shell' ? red-green < 35 : Math.min(red,blue) < 85) return false;
                     hit.dispatchEvent(new MouseEvent('click', {bubbles:true}));
                     await new Promise(requestAnimationFrame);
                     if (document.querySelector('#physics-panel').dataset.selected !== id) return false;
                  }
                  const bounds = [900,700,0,0];
                  for (let y=0; y<700; y+=4) for (let x=0; x<900; x+=4) {
                     const i = pixel(x,y);
                     if (Math.max(...buf.data.subarray(i,i+3)) < 55) continue;
                     bounds[0] = Math.min(bounds[0],x); bounds[1] = Math.min(bounds[1],y);
                     bounds[2] = Math.max(bounds[2],x); bounds[3] = Math.max(bounds[3],y);
                  }
                  const {default:init} = await import('./assets/js/stirling_ranim.js');
                  return {dpr, width:c.width, height:c.height, bounds, wasmBytes:(await init()).memory.buffer.byteLength};
               })()]=],
                  args = {},
               })
            end,
            "Paused canvas pixels or component hit targets after resize",
            15000
         )
         assert(not density or math.abs(row.dpr - density) < 0.02)
         local b = row.bounds
         assert(
            b[1] >= 248
               and b[1] <= 272
               and b[2] <= 24
               and b[2] >= 8
               and b[3] >= 592
               and b[3] <= 612
               and b[4] >= 652
               and b[4] <= 672,
            "Clipped or misplaced paused assembly"
         )
         assert(
            d:WEBDRIVER_attr("#engine-interaction", "data-time") == time
               and d:WEBDRIVER_attr("#engine-interaction", "data-angle")
                  == angle
         )
         rows[#rows + 1] = row
      end
      if cycle == 1 then
         warm = rows[#rows].wasmBytes
      end
   end
   assert(
      rows[#rows].wasmBytes <= warm + 2 * 1024 * 1024,
      "WASM growth after repeated canvas resize"
   )
   sys.SYSTEM_write(
      download
         .. "/"
         .. d.engine
         .. "-resize-"
         .. tostring(math.floor(rows[1].dpr * 100 + 0.5))
         .. ".json",
      json.JSON_encode(rows) .. "\n"
   )
   return { time = time, angle = angle }
end
--- Check readable chart labels, header dimensions and plot alignment.
local function browser_readable(d)
   local hdr, panel =
      d:WEBDRIVER_rect(".inspector-header"), d:WEBDRIVER_rect("#formula-scroll")
   assert(
      hdr.height >= 79.99 and math.abs(hdr.y + hdr.height - panel.y) < 1,
      "Inspector header moved"
   )
   local tab = d:WEBDRIVER_rect("#tab-formulas")
   assert(
      tab.height >= 39.99
         and tonumber(
               d:WEBDRIVER_element("#tab-formulas", "GET", "css/font-size")
                  :match("[%d.]+")
            )
            >= 14
   )
   assert(d:WEBDRIVER_count("#temperatures dd") == 3)
   if d:WEBDRIVER_count("[data-chart]") == 0 then
      return
   end
   local left, right, legend =
      d:WEBDRIVER_rect("[data-experiment-chart]"),
      d:WEBDRIVER_rect("[data-cycle-chart]"),
      d:WEBDRIVER_rect("[data-cycle-legend]")
   assert(
      (left.x + left.width <= right.x + 1 and math.abs(left.y - right.y) <= 1)
         or left.y + left.height <= right.y + 1,
      "Charts overlap or lost alignment"
   )
   local svg = d:WEBDRIVER_rect("#scene-panel")
   assert(
      legend.y >= right.y + right.height - 1
         and legend.y + legend.height <= svg.y + svg.height + 1,
      "Cycle legend exceeds its reader"
   )
   assert(d:WEBDRIVER_count("[data-phase-label][data-current='true']") == 1)
   assert(
      d:WEBDRIVER_element("#formula-scroll", "GET", "property/scrollWidth")
         <= panel.width + 1,
      "Horizontal overflow"
   )
   d:WEBDRIVER_request("POST", "/execute/sync", {
      script = "document.querySelector('[data-experiment-chart]').scrollIntoView({ block: 'start' })",
      args = {},
   })
   local texts = d:WEBDRIVER_request(
      "POST",
      "/elements",
      { using = "css selector", value = "#scene-panel [data-chart] text" }
   )
   local visible = 0
   for _, node in ipairs(texts) do
      local path = "/element/" .. node["element-6066-11e4-a52e-4f735466cecf"]
      local bounds = d:WEBDRIVER_request("GET", path .. "/rect")
      if
         bounds.height > 0
         and bounds.y >= panel.y
         and bounds.y + bounds.height <= panel.y + panel.height
      then
         local font = tonumber(
            d:WEBDRIVER_request("GET", path .. "/css/font-size"):match("[%d.]+")
         )
         assert(
            font * svg.width / 660 >= 11.99,
            "Chart labels shrank below the reading threshold"
         )
         visible = visible + 1
      end
   end
   assert(visible > 0, "No visible chart text")
   d:WEBDRIVER_request("POST", "/execute/sync", {
      script = "document.querySelector('#formula-scroll').scrollTop = 0",
      args = {},
   })
end
--- Activate the focused control using the Enter key.
local function browser_activate(d, selector)
   d:WEBDRIVER_press(selector, enter)
end
--- Exercise captured drawing gestures over both reading surfaces.
local function browser_annotations(d)
   local model = d:WEBDRIVER_rect(".engine-stage")
   local chart = d:WEBDRIVER_rect("#formula-scroll")
   local function browser_move(rect, fraction)
      return {
         type = "pointerMove",
         x = math.floor(rect.x + fraction * rect.width),
         y = math.floor(rect.y + 0.3 * rect.height),
         duration = 30,
      }
   end
   d:WEBDRIVER_click("#draw-toggle")
   d:WEBDRIVER_click("[data-ink='#ff8389']")
   for i, tool in ipairs({ "pen", "circle", "rect", "line", "arrow" }) do
      d:WEBDRIVER_click("[data-tool='" .. tool .. "']")
      local start = i % 2 == 0 and chart or model
      local finish_at = tool == "arrow" and chart or start
      d:WEBDRIVER_request("POST", "/actions", {
         actions = {
            {
               type = "pointer",
               id = "ink",
               parameters = { pointerType = "mouse" },
               actions = {
                  browser_move(start, 0.35),
                  { type = "pointerDown", button = 0 },
                  browser_move(finish_at, 0.55),
                  { type = "pointerUp", button = 0 },
               },
            },
         },
      })
      assert(d:WEBDRIVER_count("#draw-layer path[d][stroke='#ff8389']") == i)
   end
   d:WEBDRIVER_click("#draw-undo")
   assert(d:WEBDRIVER_count("#draw-layer path") == 4)
   d:WEBDRIVER_press("#draw-toggle", escape)
   d:WEBDRIVER_has("#draw-toggle[aria-pressed=false]")
   assert(d:WEBDRIVER_count("#draw-layer path") == 4)
   d:WEBDRIVER_click("#draw-toggle")
   d:WEBDRIVER_click("#draw-clear")
   assert(d:WEBDRIVER_count("#draw-layer path") == 0)
   d:WEBDRIVER_click("#draw-toggle")
end
--- Exercise the live interface and compare displayed readings with CSV.
local function browser_scenario(d, url, index, download)
   d:WEBDRIVER_request("POST", "/url", { url = url .. "viewport-test.html" })
   d:WEBDRIVER_request("POST", "/frame", { id = 0 })
   browser_viewport(d, index)
   d:WEBDRIVER_has("#stirling-player:not([data-opening]) #physics-panel")
   assert(
      d:WEBDRIVER_count(".component-label-hit") == 14
         and d:WEBDRIVER_count("#stage-progress button") == 12
   )
   assert(
      d:WEBDRIVER_attr("link[rel=icon]", "href")
         == "./assets/icons/stirling-favicon.ico"
   )
   assert(d:WEBDRIVER_element("#speed", "GET", "property/value") == "0.05")
   browser_readable(d)
   local paused = d:WEBDRIVER_attr("#engine-interaction", "data-time")
   for _, locale in ipairs({
      { "en", "Language", "Engine overview", "Isothermal expansion" },
      { "es", "Idioma", "Resumen del motor", "Expansión isotérmica" },
      { "pt-BR", "Idioma", "Resumo do motor", "Expansão isotérmica" },
   }) do
      d:WEBDRIVER_click("#language-picker option[value='" .. locale[1] .. "']")
      d:WEBDRIVER_wait(function()
         return d:WEBDRIVER_attr("html", "lang") == locale[1]
            and d:WEBDRIVER_attr("[data-phase-label='0']", "aria-label")
               == locale[4]
      end, "Translated cycle legend")
      assert(
         d:WEBDRIVER_element("#language-picker", "GET", "computedrole")
            == "combobox"
      )
      assert(
         d:WEBDRIVER_element("#language-picker", "GET", "computedlabel")
            == locale[2]
      )
      assert(
         d:WEBDRIVER_element("#component-title", "GET", "property/textContent")
            == locale[3]
      )
      assert(d:WEBDRIVER_attr("#engine-interaction", "data-time") == paused)
   end
   if d.engine == "chrome" then
      local tree = d:WEBDRIVER_request(
         "POST",
         "/goog/cdp/execute",
         { cmd = "Page.getFrameTree", params = json.JSON_object() }
      )
      local frame = assert(tree.frameTree.childFrames[1]).frame.id
      local ax = d:WEBDRIVER_request(
         "POST",
         "/goog/cdp/execute",
         { cmd = "Accessibility.getFullAXTree", params = { frameId = frame } }
      )
      sys.SYSTEM_write(
         download
            .. "/chromium-"
            .. sizes[index][1]
            .. "-accessibility-tree.json",
         json.JSON_encode(ax) .. "\n"
      )
      local named = {}
      for _, node in ipairs(ax.nodes) do
         if not node.ignored and node.role and node.name then
            named[node.role.value .. "/" .. node.name.value] = true
         end
      end
      assert(
         named["combobox/Idioma"]
            and named["tab/Fórmulas"]
            and named["navigation/Reprodução e etapas"],
         "Missing simulator accessibility landmarks or controls"
      )
   end
   --- Select a component through the interactive overlay.
   local function browser_part(key)
      if sizes[index][1] < 900 then
         d:WEBDRIVER_click("#component-picker option[value='" .. key .. "']")
      else
         browser_activate(
            d,
            ".component-label-hit[data-component='" .. key .. "']"
         )
      end
      d:WEBDRIVER_has("#physics-panel[data-selected='" .. key .. "']")
   end
   browser_part("gas")
   assert(
      d:WEBDRIVER_attr(".selection-graphics > path", "d")
         == d:WEBDRIVER_attr(".component-hit[data-component=gas] > path", "d")
   )
   d:WEBDRIVER_has("[data-formula='1']")
   browser_activate(d, "[data-formula='1']")
   d:WEBDRIVER_has("[data-cycle-chart]")
   d:WEBDRIVER_click("#inspector-back")
   d:WEBDRIVER_has("#physics-panel[data-formula-view=list]")
   d:WEBDRIVER_click("#inspector-back")
   d:WEBDRIVER_has("[data-selected='overview']")
   local stamp = d:WEBDRIVER_attr("#engine-interaction", "data-time")
   --- Read the drawing surface in the active viewport.
   local function browser_canvas()
      return d:WEBDRIVER_element("#scene-canvas", "GET", "screenshot")
   end
   local before = browser_canvas()
   browser_annotations(d)
   d:WEBDRIVER_click("#cutaway")
   d:WEBDRIVER_has("#engine-interaction[data-view=exterior]")
   assert(
      d:WEBDRIVER_attr("#engine-interaction", "data-time") == stamp
         and browser_canvas() ~= before,
      "Exterior view lost time or geometry"
   )
   d:WEBDRIVER_click("#cutaway")
   d:WEBDRIVER_has("#engine-interaction[data-view=cutaway]")
   assert(browser_canvas() == before)
   d:WEBDRIVER_press("#cutaway", escape)
   d:WEBDRIVER_click("#tab-angles")
   d:WEBDRIVER_has("[data-crank-wheel]")
   assert(d:WEBDRIVER_count("[data-crank-wheel]") == 3)
   local header = d:WEBDRIVER_rect(".inspector-header").y
   local strip = d:WEBDRIVER_rect("#temperatures").y
   browser_activate(d, "[data-formula='8']")
   d:WEBDRIVER_has("[data-formula-view='8']")
   assert(
      d:WEBDRIVER_attr("#formula-scroll", "data-layout") == "scroll"
         and d:WEBDRIVER_rect(".inspector-header").y == header
         and d:WEBDRIVER_rect("#temperatures").y == strip
   )
   d:WEBDRIVER_press("[data-disclosure]", escape)
   d:WEBDRIVER_has("[data-formula='8']:focus")
   d:WEBDRIVER_click("#legend-toggle")
   d:WEBDRIVER_has("#symbol-dialog[open]")
   assert(d:WEBDRIVER_count("#legend-content dd") > 0)
   d:WEBDRIVER_press("#legend-close", escape)
   d:WEBDRIVER_has("#legend-toggle:focus")
   d:WEBDRIVER_press("#tab-angles", utf8.char(0xe012))
   d:WEBDRIVER_has("#tab-formulas:focus")
   browser_part("crank")
   browser_activate(d, "[data-formula='0']")
   d:WEBDRIVER_has("[data-torque-diagram]")
   for i, a in ipairs({ 0, 45, 90, 120, 150, 180, 210, 240, 270, 300, 330, 360 }) do
      d:WEBDRIVER_click("#chapter-count")
      d:WEBDRIVER_click("#stage-" .. (i - 1))
      d:WEBDRIVER_has("#stage-" .. (i - 1) .. "[aria-current=step]")
      assert(
         (
            tonumber(d:WEBDRIVER_attr("#engine-interaction", "data-angle"))
            - a
            + 360
         )
               % 360
            < 1
      )
      assert(
         d:WEBDRIVER_attr("[data-cycle-chart]", "data-time")
            == d:WEBDRIVER_attr("#engine-interaction", "data-time")
      )
   end
   if index == 7 then
      local count = 0
      for id, component in
         pairs(
            json.JSON_decode(
               sys.SYSTEM_read("crates/lesson/content/equations.json")
            ).parts
         )
      do
         browser_part(id)
         for i = 0, #component.relations - 1 do
            browser_activate(d, "#scene-panel [data-formula='" .. i .. "']")
            d:WEBDRIVER_has("#physics-panel[data-formula-view='" .. i .. "']")
            assert(
               d:WEBDRIVER_count("#scene-panel [data-experiment-chart]") == 1
                  and d:WEBDRIVER_count("#scene-panel [data-cycle-chart]") == 1
                  and d:WEBDRIVER_attr(
                        "[data-experiment-chart]",
                        "data-quantity"
                     )
                     == component.relations[i + 1].result
            )
            browser_activate(d, "#inspector-back")
            d:WEBDRIVER_has("#physics-panel[data-formula-view=list]")
            count = count + 1
         end
      end
      assert(count == 74)
   end
   d:WEBDRIVER_click("#settings-toggle")
   d:WEBDRIVER_click("#reset")
   d:WEBDRIVER_press("#reset", escape)
   browser_part("gas")
   browser_activate(d, "[data-formula='3']")
   d:WEBDRIVER_has("[data-cycle-chart]")
   for i = 1, #sizes do
      browser_viewport(d, i)
      d:WEBDRIVER_wait(function()
         browser_readable(d)
         return true
      end, "Responsive inspector", 5000)
   end
   browser_viewport(d, index)
   d:WEBDRIVER_click("#run")
   d:WEBDRIVER_click("#settings-toggle")
   d:WEBDRIVER_click("#kick")
   d:WEBDRIVER_press("#air", home)
   assert(d:WEBDRIVER_element("#light", "GET", "enabled") == false)
   d:WEBDRIVER_press("#air", finish)
   d:WEBDRIVER_click("#light")
   d:WEBDRIVER_press("#brake", finish)
   d:WEBDRIVER_click("#run")
   d:WEBDRIVER_has("#lesson-panel[data-state=paused]")
   stamp = d:WEBDRIVER_attr("[data-cycle-chart]", "data-time")
   uv.sleep(170)
   assert(
      tonumber(stamp) > 0
         and stamp == d:WEBDRIVER_attr("#engine-interaction", "data-time")
   )
   local csv = download .. "/ensaio-stirling.csv"
   os.remove(csv)
   d:WEBDRIVER_click("#export-toggle")
   d:WEBDRIVER_click("#export-csv")
   d:WEBDRIVER_wait(function()
      return uv.fs_stat(csv)
   end, "CSV download")
   local content = sys.SYSTEM_read(csv)
   local cols, values = {}, {}
   for key in content:match("^[^\r\n]+"):gmatch("[^,]+") do
      cols[#cols + 1] = key
   end
   local last = content:match("([^\r\n]+)%s*$")
   local i = 0
   for field in (last .. ","):gmatch("(.-),") do
      i = i + 1
      values[cols[i]] = tonumber(field)
   end
   assert(values["time [s]"] == tonumber(stamp))
   assert(
      math.abs(
         values["pressure [Pa]"] / 1000
            - tonumber(
               d:WEBDRIVER_attr("[data-cycle-marker]", "data-pressure-kpa")
            )
      ) < 1e-8
   )
   assert(
      math.abs(
         values["volume [m³]"] * 1e6
            - tonumber(
               d:WEBDRIVER_attr("[data-cycle-marker]", "data-volume-cm3")
            )
      ) < 1e-8
   )
   assert(
      values["work [J]"]
         == tonumber(d:WEBDRIVER_attr("[data-live-marker]", "data-value"))
   )
   for label, column in pairs({
      base = "hot_wall",
      plume = "plume",
      water = "water",
   }) do
      local k = assert(values[column .. " [K]"])
      assert(
         d:WEBDRIVER_element("#" .. label .. "-k", "GET", "text")
            == ("%.2f K"):format(k):gsub("%.", ",")
      )
      assert(
         d:WEBDRIVER_element("#" .. label .. "-c", "GET", "text")
            == ("%.2f °C"):format(k - 273.15):gsub("%.", ",")
      )
   end
   assert(d:WEBDRIVER_attr("#player-error", "hidden") ~= json.null)
   local binary = sys.SYSTEM_spawn(
      { "base64", "--decode" },
      { input = d:WEBDRIVER_element("html", "GET", "screenshot") }
   )
   sys.SYSTEM_write(
      download .. "/" .. d.engine .. "-" .. sizes[index][1] .. "-experiment.png",
      binary
   )
   local file = download .. "/ensaio-stirling.json"
   os.remove(file)
   d:WEBDRIVER_click("#export-trial")
   d:WEBDRIVER_wait(function()
      return uv.fs_stat(file)
   end, "Trial download")
   d:WEBDRIVER_click("#settings-toggle")
   d:WEBDRIVER_click("#reset")
   d:WEBDRIVER_click("#settings-toggle")
   d:WEBDRIVER_press("#import-trial", file)
   d:WEBDRIVER_wait(function()
      return d:WEBDRIVER_element("#start-condition", "GET", "property/value")
            == "imported"
         and d:WEBDRIVER_attr("#engine-interaction", "data-time") == stamp
   end, "Resume imported trial")
   assert(d:WEBDRIVER_element("#brake", "GET", "property/value") == "100")
   local model = download .. "/modelo-stirling.json"
   os.remove(model)
   d:WEBDRIVER_click("#export-toggle")
   d:WEBDRIVER_click("#export-model")
   d:WEBDRIVER_wait(function()
      return uv.fs_stat(model)
   end, "Physical model download")
   local calibration = json.JSON_decode(sys.SYSTEM_read(model))
   assert(calibration.id and calibration.parameters.gas_film.unit)
   calibration.id = "browser-calibration"
   sys.SYSTEM_write(model, json.JSON_encode(calibration))
   d:WEBDRIVER_press("#import-trial", model)
   d:WEBDRIVER_wait(function()
      return d:WEBDRIVER_element("#trial-status", "GET", "text")
         == "Modelo carregado · browser-calibration"
   end, "Import physical model and metadata")
end
--- Exercise native registration when available and the same descriptors in a fixture otherwise.
local function browser_webmcp(d, url)
   d:WEBDRIVER_request("POST", "/url", { url = url })
   d:WEBDRIVER_has("html[data-webmcp-status]:not([data-webmcp-status=loading])")
   if d:WEBDRIVER_attr("html", "data-webmcp-status") == "unavailable" then
      d:WEBDRIVER_request("POST", "/url", { url = url .. "webmcp-test.html" })
   end
   d:WEBDRIVER_has("html[data-webmcp-status=ready]")
   local function query(body, args)
      return d:WEBDRIVER_request("POST", "/execute/sync", {
         script = "const ctx = document.modelContext || navigator.modelContext; "
            .. body,
         args = args or {},
      })
   end
   local names = query(
      "return Promise.resolve(ctx.getTools()).then(tools => tools.map(t => t.name).sort());"
   )
   assert(
      table.concat(names, ",")
         == "list_equations,read_experiment,select_equation",
      "Unexpected native WebMCP tool list"
   )
   local function invoke(name, input)
      local result = query(
         "const [name, input] = arguments; "
            .. "if (ctx.invokeTool) return ctx.invokeTool(name, input); "
            .. "return ctx.getTools().then(tools => ctx.executeTool(tools.find(t => t.name === name), input));",
         { name, input or json.JSON_object() }
      )
      return type(result) == "string" and json.JSON_decode(result) or result
   end
   local before = invoke("read_experiment")
   assert(type(before.pressure_pa) == "number" and before.pressure_pa > 0)
   local gas
   for _, locale in ipairs({
      { "en", "Tension is zero when it goes slack." },
      { "es", "Si está flojo, la tensión es cero." },
      { "pt-BR", "Com fio frouxo a tração é zero." },
   }) do
      d:WEBDRIVER_click("#language-picker option[value='" .. locale[1] .. "']")
      local tension
      for _, component in ipairs(invoke("list_equations")) do
         for _, equation in ipairs(component.equations) do
            assert(type(equation.effect) == "string" and equation.effect ~= "")
         end
         if component.component == "gas" then
            gas = assert(component.equations[1])
         elseif component.component == "nylon" then
            tension = component.equations[4]
         end
      end
      assert(tension and tension.effect:find(locale[2], 1, true))
   end
   local after = invoke(
      "select_equation",
      { component = "gas", equation = assert(gas).index }
   )
   assert(
      after.component == "gas"
         and after.equation == gas.index
         and after.time_s == before.time_s
   )
   assert(
      d:WEBDRIVER_element("#component-picker", "GET", "property/value") == "gas"
   )
   for _, group in ipairs(invoke("list_equations")) do
      for _, equation in ipairs(group.equations) do
         invoke(
            "select_equation",
            { component = group.component, equation = equation.index }
         )
         local selected = invoke("read_experiment")
         assert(
            selected.component == group.component
               and selected.equation == equation.index
         )
      end
   end
end

--- Measure the same scenarios on the installed reference and candidate sites.
local function browser_performance(d, url, download, reference)
   d:WEBDRIVER_request("POST", "/url", { url = url .. "benchmark.html" })
   d:WEBDRIVER_has("#start:enabled")
   if reference then
      d:WEBDRIVER_request("POST", "/execute/sync", {
         script = "document.querySelector('#app').src='./reference/index.html?benchmark'",
         args = {},
      })
   end
   d:WEBDRIVER_click("#start")
   d:WEBDRIVER_wait(function()
      return d:WEBDRIVER_attr("#download", "hidden") == json.null
   end, "Browser benchmark", 360000)
   local path = download .. "/stirling-browser-performance.json"
   os.remove(path)
   d:WEBDRIVER_click("#download")
   d:WEBDRIVER_wait(function()
      return uv.fs_stat(path)
   end, "Benchmark download")
   local report = json.JSON_decode(sys.SYSTEM_read(path))
   assert(#report.rows == 6 and report.pausedCallbacksIn500Ms == 0)
   for i, width in ipairs({ 1280, 390 }) do
      local row = report.rows[3 * i]
      assert(row.viewportWidth == width and row.scenario == "full_history")
      assert(row.playbackSpeed == 2 and row.historySamplesAtStart == 3601)
      assert(row.callbacks > 1 and row.rafFps > 0)
   end
   d:WEBDRIVER_request("POST", "/frame", { id = 0 })
   report.switchGrowthBytes = d:WEBDRIVER_request("POST", "/execute/sync", {
      script = [[return (async () => {
          const {default: init} = await import('./assets/js/stirling_ranim.js');
          const wasm = await init();
          const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
          const picker = document.querySelector('#component-picker');
          const switches = async () => {
              for (let i = 0; i < 40; i++) {
                  picker.value = i % 2 ? 'gas' : 'flywheel';
                  picker.dispatchEvent(new Event('change'));
                  await frame();
              }
          };
          await switches();
          const before = wasm.memory.buffer.byteLength;
          await switches();
          return wasm.memory.buffer.byteLength - before;
      })()]],
      args = {},
   })
   d:WEBDRIVER_request("POST", "/frame", { id = json.null })
   sys.SYSTEM_write(
      download
         .. "/"
         .. d.engine
         .. (reference and "-baseline" or "")
         .. "-performance.json",
      json.JSON_encode(report)
   )
   os.remove(path)
   return report
end

local function browser_compare(candidate, baseline)
   assert(candidate.environment == baseline.environment)
   for i, row in ipairs(candidate.rows) do
      local prior = baseline.rows[i]
      assert(
         row.scenario == prior.scenario
            and row.viewportWidth == prior.viewportWidth
      )
      assert(
         row.callbackP95Ms <= prior.callbackP95Ms * 1.35 + 2,
         "Callback P95 regression: " .. row.scenario
      )
      assert(
         row.wasmLinearBytes <= prior.wasmLinearBytes * 1.35 + 4 * 1024 * 1024,
         "WASM memory regression: " .. row.scenario
      )
   end
   assert(
      candidate.switchGrowthBytes
         <= baseline.switchGrowthBytes + 2 * 1024 * 1024,
      "Memory grew on repeated component changes"
   )
end

local M = { BROWSER_withServer = browser_withServer }
--- Surface the original JavaScript/WASM error in the CI log if mounting fails.
local function browser_ready(d)
   d:WEBDRIVER_has(
      "#stirling-player:not([data-opening]), #boot-error:not([hidden])"
   )
   if d:WEBDRIVER_count("#boot-error:not([hidden])") > 0 then
      error(
         "Simulation startup failed: "
            .. d:WEBDRIVER_element(
               "#boot-detail",
               "GET",
               "property/textContent"
            )
      )
   end
end
--- Measure navigation up to the first usable controls on the normal page.
local function browser_startup(d, url)
   d:WEBDRIVER_request("POST", "/url", { url = url })
   browser_ready(d)
   local startup = d:WEBDRIVER_request("POST", "/execute/sync", {
      script = [[const ready = performance.getEntriesByName('stirling-interactive')[0];
        const wasm = performance.getEntriesByType('resource').filter(r => r.name === document.querySelector('link[as=fetch]').href);
        const nav = performance.getEntriesByType('navigation')[0];
        return {navigationToControlsMs:ready.startTime, htmlResponseStartMs:nav.responseStart,
                wasmRequests:wasm.length, wasmEncodedBytes:wasm.reduce((sum,r) => sum+r.encodedBodySize,0)};]],
      args = {},
   })
   return startup
end
--- Check the first paint before allowing the distributed startup script to execute.
local function browser_opening(d, page)
   d:WEBDRIVER_request("POST", "/url", { url = page })
   d:WEBDRIVER_has("#stirling-player[data-opening] #physics-panel")
   local canvas = d:WEBDRIVER_find("#scene-canvas")
   local reading = d:WEBDRIVER_element("#base-k", "GET", "text")
   assert(reading:match(" K$") and d:WEBDRIVER_find(".dock[inert]"))
   assert(d:WEBDRIVER_request("POST", "/execute/sync", {
      script = [[const image = document.querySelector('#opening-engine');
         if (!image.naturalWidth || !image.getBoundingClientRect().height) return false;
         if (getComputedStyle(document.querySelector('.lesson')).display !== 'grid' ||
             document.querySelector('.language-picker svg').getBoundingClientRect().width !== 16) return false;
         const script = document.createElement('script');
         script.type = 'module';
         script.textContent = document.querySelector('#deferred-start').textContent;
         document.body.append(script);
         return true;]],
      args = {},
   }))
   d:WEBDRIVER_has("#stirling-player:not([data-opening]) .dock:not([inert])")
   assert(d:WEBDRIVER_find("#scene-canvas") == canvas)
   assert(d:WEBDRIVER_element("#base-k", "GET", "text") == reading)
end

--- Record the workbench areas in CSS pixels, independently of scrollable content.
local function browser_regions(d)
   return d:WEBDRIVER_request("POST", "/execute/sync", {
      script = [[const selectors = [
         '.engine-header', '.language-picker', '.engine-viewport', '.cutaway-option', '.engine-stage', '#scene-canvas', '#engine-interaction',
         '#inspector', '.inspector-heading', '#legend-toggle', '#tab-formulas', '#tab-angles',
         '#formula-scroll', '#temperatures', '.transport', '#cutaway', '#trial-status', '#cycle-toggle',
         '#import-toggle', '#export-toggle', '#settings-toggle', '#run', '#previous', '#step', '#draw-toggle'
      ];
      const rects = {};
      for (const selector of selectors) {
         const {x,y,width,height} = document.querySelector(selector).getBoundingClientRect();
         if (width <= 0 || height <= 0) throw new Error('Empty area: ' + selector);
         rects[selector] = {x,y,width,height};
      }
      function before(first, second, axis, dimension) {
         const a = rects[first], b = rects[second];
         if (a[axis] + a[dimension] > b[axis] + 0.5) throw new Error(first + ' overlaps ' + second);
      }
      if (document.querySelector('.transport #cycle-menu, .transport .cutaway-option')) throw new Error('Toolbar contains stage or cutaway control');
      const stage = rects['#cycle-toggle'], run = rects['#run'];
      if (Math.abs(stage.x + stage.width/2 - run.x - run.width/2) > 1) throw new Error('Stage count moved away from Play');
      before('#cycle-toggle', '.transport', 'y', 'height');
      const view = rects['.engine-viewport'], cut = rects['.cutaway-option'];
      if (Math.abs(view.x + view.width - cut.x - cut.width - 8) > 1 ||
          Math.abs(view.y + view.height - cut.y - cut.height) > 1) throw new Error('Cutaway is not anchored to the model');
      before('.engine-header', '.engine-stage', 'y', 'height');
      before('#tab-formulas', '#tab-angles', 'x', 'width');
      before('#tab-formulas', '#formula-scroll', 'y', 'height');
      before('#formula-scroll', '#temperatures', 'y', 'height');
      const buttons = ['#import-toggle', '#export-toggle', '#settings-toggle', '#run', '#previous', '#step', '#draw-toggle'];
      for (let i = 1; i < buttons.length; i++) before(buttons[i-1], buttons[i], 'x', 'width');
      if (document.documentElement.scrollWidth > innerWidth + 1) throw new Error('Horizontal page overflow');
      return rects;]],
      args = {},
   })
end

--- Exercise the same document before and after WASM hydration at fixed viewport sizes.
local function browser_stability(d, url, download)
   d:WEBDRIVER_request("POST", "/window/rect", { width = 1550, height = 960 })
   for _, index in ipairs({ 8, 2, 1 }) do
      d:WEBDRIVER_request(
         "POST",
         "/url",
         { url = url .. "stirling-motor/viewport-test.html" }
      )
      browser_viewport(d, index)
      d:WEBDRIVER_has("#stirling-player[data-opening] .dock[inert]")
      local opening = browser_regions(d)
      local function check(state)
         local regions = browser_regions(d)
         for area, rect in pairs(regions) do
            for metric, value in pairs(rect) do
               assert(
                  math.abs(value - opening[area][metric]) <= 0.5,
                  ("%s %s %s at %dpx: %.2f became %.2f"):format(
                     state,
                     area,
                     metric,
                     sizes[index][1],
                     opening[area][metric],
                     value
                  )
               )
            end
         end
      end
      d:WEBDRIVER_request("POST", "/execute/sync", {
         script = [[const script = document.createElement('script');
            script.type = 'module'; script.textContent = document.querySelector('#deferred-start').textContent;
            document.body.append(script);]],
         args = {},
      })
      browser_ready(d)
      d:WEBDRIVER_has("#engine-interaction[data-time]")
      d:WEBDRIVER_request(
         "POST",
         "/execute/sync",
         { script = "return document.fonts.ready.then(() => true)", args = {} }
      )
      check("interactive")
      local capture = d:WEBDRIVER_element("#lesson-panel", "GET", "screenshot")
      local evidence = download
         .. "/"
         .. d.engine
         .. "-"
         .. sizes[index][1]
         .. "-workbench"
      sys.SYSTEM_write(
         evidence .. ".png",
         sys.SYSTEM_spawn({ "base64", "--decode" }, { input = capture })
      )
      sys.SYSTEM_write(evidence .. ".json", json.JSON_encode(opening) .. "\n")
      for _, action in ipairs({
         { "#step", "#stage-1[aria-current=step]" },
         { "#cutaway", "#engine-interaction[data-view=exterior]" },
         { "#tab-angles", "#tab-angles[aria-selected=true]" },
         { "#tab-formulas", "#tab-formulas[aria-selected=true]" },
         { "#chapter-count", "#cycle-menu[open]" },
         { "#chapter-count", "#cycle-menu:not([open])" },
         { "#export-toggle", "#export-menu[open]" },
         { "#export-toggle", "#export-menu:not([open])" },
         { "#settings-toggle", "#settings-menu[open]" },
         { "#settings-toggle", "#settings-menu:not([open])" },
         { "#run", "#run[aria-pressed=true]" },
         { "#run", "#run[aria-pressed=false]" },
         { "#draw-toggle", "#draw-layer[data-active]" },
         { "#draw-toggle", "#draw-layer:not([data-active])" },
         { "#language-picker option[value=en]", "html[lang=en]" },
         { "#language-picker option[value=es]", "html[lang=es]" },
         { "#language-picker option[value='pt-BR']", "html[lang='pt-BR']" },
      }) do
         d:WEBDRIVER_click(action[1])
         d:WEBDRIVER_has(action[2])
         check(action[2])
      end
      d:WEBDRIVER_click("#chapter-count")
      local tray = d:WEBDRIVER_rect("#stage-tray")
      browser_activate(d, "#theory-toggle")
      d:WEBDRIVER_has("#theory-dialog[open]")
      assert(d:WEBDRIVER_count("#theory-dialog details") == 6)
      browser_activate(d, "#theory-dialog summary")
      d:WEBDRIVER_has("#theory-dialog details[open]")
      browser_activate(d, "#theory-dialog form button")
      d:WEBDRIVER_has("#theory-toggle:focus")
      browser_activate(d, "#theory-toggle")
      browser_activate(d, "#theory-dialog button[value='piston/face_force']")
      d:WEBDRIVER_has("#theory-dialog:not([open])")
      d:WEBDRIVER_has(
         "#physics-panel[data-selected=piston] [data-quantity=face_force]"
      )
      d:WEBDRIVER_has("#scene-panel [data-disclosure]:focus")
      d:WEBDRIVER_click("#chapter-count")
      for _, stage in ipairs({ 10, 3, 0 }) do
         d:WEBDRIVER_click("#stage-" .. stage)
         d:WEBDRIVER_has("#stage-" .. stage .. "[aria-current=step]")
         d:WEBDRIVER_click("#chapter-count")
         local current = d:WEBDRIVER_rect("#stage-tray")
         for _, metric in ipairs({ "x", "y", "width", "height" }) do
            assert(
               math.abs(current[metric] - tray[metric]) <= 0.5,
               "Stage picker changed " .. metric
            )
         end
      end
      d:WEBDRIVER_click("#chapter-count")
      d:WEBDRIVER_click("#settings-toggle")
      local function water_label(label)
         d:WEBDRIVER_wait(function()
            return d:WEBDRIVER_element("#water-toggle", "GET", "text") == label
         end, label)
      end
      water_label("Retirar água")
      d:WEBDRIVER_click("#water-toggle")
      water_label("Colocar água")
      assert(d:WEBDRIVER_element("#water-c", "GET", "text") == "Sem água")
      d:WEBDRIVER_click("#water-toggle")
      water_label("Retirar água")
      d:WEBDRIVER_click("#settings-toggle")
      browser_activate(d, ".component-label-hit[data-component='gas']")
      d:WEBDRIVER_has("#physics-panel[data-selected=gas]")
      check("component")
      browser_activate(d, "#scene-panel [data-formula='0']")
      d:WEBDRIVER_has("#physics-panel[data-formula-view='0']")
      check("equation")
      local title = d:WEBDRIVER_rect(".formula-detail-equation")
      local metrics = d:WEBDRIVER_rect("[data-readings]")
      browser_activate(d, "[data-disclosure]")
      d:WEBDRIVER_has("[data-disclosure][aria-expanded=true]:focus")
      assert(d:WEBDRIVER_rect("[data-readings]").y > metrics.y)
      check("expanded equation")
      browser_activate(d, "[data-disclosure]")
      d:WEBDRIVER_has("[data-disclosure][aria-expanded=false]")
      assert(math.abs(d:WEBDRIVER_rect("[data-readings]").y - metrics.y) <= 0.5)
      assert(
         math.abs(d:WEBDRIVER_rect(".formula-detail-equation").y - title.y)
            <= 0.5
      )
      browser_activate(d, "#inspector-back")
      d:WEBDRIVER_has("[data-formula='0']:focus")
      browser_activate(d, "#scene-panel [data-formula='3']")
      d:WEBDRIVER_has("#physics-panel[data-formula-view='3']")
      browser_activate(d, ".component-label-hit[data-component='flywheel']")
      local flywheel = "#physics-panel[data-selected=flywheel]"
      local equation = flywheel .. "[data-formula-view=list] [data-formula='0']"
      d:WEBDRIVER_has(equation)
      browser_activate(d, equation)
      d:WEBDRIVER_has(
         flywheel
            .. "[data-formula-view='0'] [data-experiment-chart][data-quantity=rotation]"
      )
      local stamp = d:WEBDRIVER_attr("#engine-interaction", "data-time")
      d:WEBDRIVER_press("[data-probe]", home)
      d:WEBDRIVER_has("[data-probe][aria-valuenow='0']")
      d:WEBDRIVER_has("#sample-probe[visibility=visible]")
      browser_activate(d, "[data-phase-label='1']")
      d:WEBDRIVER_has("[data-phase-label='1'][aria-pressed=true]")
      assert(d:WEBDRIVER_attr("#engine-interaction", "data-time") == stamp)
   end
end

--- Run the release smoke check or the complete cross-browser suite.
function M.BROWSER_run(smoke)
   sys.SYSTEM_mkdir("temp/reports/browser")
   local fixtures = { ["/viewport-test.html"] = browser_viewportFixture() }
   local index = sys.SYSTEM_read("release/dist/index.html")
   fixtures["/opening-test.html"] = index:gsub(
      '<script type="module">',
      '<script type="text/plain" id="deferred-start">',
      1
   )
   -- Match the GitHub Pages project path, including all relative imports.
   local prefix = "/stirling-motor/"
   for _, file in ipairs(sys.SYSTEM_files("release/dist/assets")) do
      fixtures[prefix .. file:sub(#"release/dist/" + 1)] = sys.SYSTEM_read(file)
   end
   fixtures[prefix .. "opening-test.html"] = fixtures["/opening-test.html"]
   -- Serve a cached document from a previous deployment with its hashed
   -- JS and WASM removed, as happens when Pages replaces the artifact.
   fixtures[prefix .. "cached-opening.html"] = fixtures["/opening-test.html"]
      :gsub("stirling_ranim%.[%da-f]+%.js", "stirling_ranim.expired.js")
      :gsub(
         "stirling_ranim_bg%.[%da-f]+%.wasm",
         "stirling_ranim_bg.expired.wasm"
      )
   fixtures[prefix .. "viewport-test.html"] =
      browser_viewportFixture():gsub("src='./'", "src='opening-test.html'", 1)
   fixtures["/previous-shell.html"] = index
      :gsub(' data%-shell="[^"]+"', "", 1)
      :gsub('id="draw%-layer"', 'id="previous-drawing-layer"', 1)
   fixtures["/webmcp-test.html"] = index:gsub(
      "<head>",
      [[<head><script>
       const tools = [];
       Object.defineProperty(document, "modelContext", {value: {
           registerTool(tool) { tools.push(tool); },
           getTools() { return Promise.resolve(tools); },
           invokeTool(name, args) { return tools.find(tool => tool.name === name).execute(args); }
       }});
   </script>]],
      1
   )
   local reference = os.getenv("STIRLING_BASELINE_SITE")
   if reference then
      for _, path in ipairs(sys.SYSTEM_files(reference)) do
         fixtures["/reference" .. path:sub(#reference + 1)] =
            sys.SYSTEM_read(path)
      end
      assert(fixtures["/reference/index.html"], "Missing baseline site")
   end
   browser_withServer(function(url)
      for _, engine in ipairs(smoke and { "chrome" } or { "chrome", "firefox" }) do
         local download = assert(uv.fs_realpath("temp/reports/browser"))
         local port = engine == "chrome" and 9515 or 4444
         local driver = engine == "chrome"
               and browser_child("chromedriver", { "--port=" .. port })
            or browser_child("geckodriver", { "--port", tostring(port) })
         local d
         local passed, why = xpcall(function()
            browser_waitHttp("http://127.0.0.1:" .. port .. "/status")
            d = Driver.WEBDRIVER_new(engine, port, download)
            local first = browser_startup(d, url)
            local repeat_visit = browser_startup(d, url)
            sys.SYSTEM_write(
               download .. "/" .. engine .. "-startup.json",
               json.JSON_encode({ first = first, repeat_visit = repeat_visit })
            )
            browser_opening(d, url .. "opening-test.html")
            browser_opening(d, url .. prefix:sub(2) .. "cached-opening.html")
            for _, asset in ipairs({
               assert(index:match('rel="modulepreload" href="%.([^"]+)"')),
               assert(index:match('href="%.(/assets/wasm/[^"]+)"')),
            }) do
               fixtures[asset] = false
               d:WEBDRIVER_request("POST", "/url", { url = url })
               d:WEBDRIVER_has(
                  "html[data-webmcp-status=startup-failed] #retry-startup"
               )
               assert(
                  d:WEBDRIVER_element("#boot-error [role=alert]", "GET", "text")
                     == "Não foi possível carregar a simulação."
               )
               d:WEBDRIVER_has("#stirling-player[data-opening] #opening-engine")
               fixtures[asset] = nil
               d:WEBDRIVER_click("#retry-startup")
               d:WEBDRIVER_has(
                  "#stirling-player:not([data-opening]) #physics-panel"
               )
            end
            d:WEBDRIVER_request(
               "POST",
               "/url",
               { url = url .. "previous-shell.html" }
            )
            d:WEBDRIVER_has("#stirling-player:not([data-opening]) #draw-layer")
            browser_stability(d, url, download)
            if smoke then
               return
            end
            browser_webmcp(d, url)
            d:WEBDRIVER_request(
               "POST",
               "/window/rect",
               { width = 1780, height = 1050 }
            )
            for _, i in ipairs({ 6, 7 }) do
               browser_scenario(d, url, i, download)
            end
            local baseline = reference
               and browser_performance(d, url, download, true)
            local candidate = browser_performance(d, url, download, false)
            if baseline then
               browser_compare(candidate, baseline)
            end
            local paused = browser_density(d, url, download)
            if engine == "chrome" then
               d:WEBDRIVER_request("POST", "/goog/cdp/execute", {
                  cmd = "Emulation.setDeviceMetricsOverride",
                  params = {
                     width = 1780,
                     height = 1050,
                     deviceScaleFactor = 1.75,
                     mobile = false,
                  },
               })
               browser_density(d, url, download, 1.75, paused)
            else
               d:WEBDRIVER_close()
               d = Driver.WEBDRIVER_new(engine, port, download, 1.75)
               d:WEBDRIVER_request(
                  "POST",
                  "/window/rect",
                  { width = 1780, height = 1050 }
               )
               browser_density(d, url, download, 1.75)
            end
         end, debug.traceback)
         if not passed then
            sys.SYSTEM_write(download .. "/" .. engine .. "-failure.txt", why)
         end
         if d then
            pcall(d.WEBDRIVER_close, d)
         end
         if not driver:is_closing() then
            driver:kill("sigterm")
         end
         assert(passed, why)
      end
   end, fixtures)
end
return M

-- EOF
