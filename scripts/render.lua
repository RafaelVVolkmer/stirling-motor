local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local exports = {}

--- Check visible materials on the same unlabelled camera frame used for review.
local function render_materials(path, cutaway)
   local rgb = sys.SYSTEM_spawn({ "convert", path, "-depth", "8", "rgb:-" })
   local function render_pixel(x, y)
      local i = 1 + 3 * (math.floor(y + 0.5) * 1600 + math.floor(x + 0.5))
      return rgb:byte(i, i + 2)
   end
   -- Follow the near elliptical arcs. A single spot would miss sections of
   -- the neck or the green collar punching through their outer covering.
   for angle = 25, 155, 3 do
      local theta = math.rad(angle)
      local function render_ring(radius, height)
         return render_pixel(
            385 + 100 * radius * math.cos(theta),
            360
               - 100
                  * (height - radius * math.sin(math.rad(12)) * math.sin(theta))
         )
      end
      local r, g, b = render_ring(0.602, 2.827)
      assert(
         math.min(r, g, b) > 66 and math.max(r, g, b) - math.min(r, g, b) < 23,
         "Obscured silver lip at " .. angle .. " degrees"
      )
      r, g, b = render_ring(0.741, 0.552)
      assert(
         r > g + 22 and g > b + 22,
         "Obscured rubber band at " .. angle .. " degrees"
      )
   end
   if cutaway then
      -- The transfer is drawn with individual tracer tips, leaving the
      -- fibres visible through the space between them.
      for _, bounds in ipairs({ { 325, 355 }, { 371, 412 } }) do
         local violet = 0
         for y = 346, 500 do
            for x = bounds[1], bounds[2] do
               local r, g, b = render_pixel(x, y)
               if b > 98 and r > g + 12 and b > r + 16 then
                  violet = violet + 1
               end
            end
         end
         assert(violet < 300, "A violet band covers the regenerator")
      end
   end
end

--- Rasterize inspector views and verify the engine painter order.
-- @param dir string Optional working directory.
-- @param panels_only boolean Skip full-scene comparisons when true.
function exports.RENDER_review(dir, panels_only)
   dir = dir or "temp/reports/review"
   sys.SYSTEM_mkdir(dir)
   sys.SYSTEM_spawn({
      "cargo",
      "run",
      "-p",
      "stirling-app",
      "--release",
      "--locked",
      "--example",
      "render_review",
      "--",
      dir,
   }, { echo = true })
   local results = {}
   --- Rasterize an SVG and verify its pixel dimensions.
   local function render_draw(name, w, h, destination)
      local src = dir .. "/" .. name .. ".svg"
      local dest = destination or dir .. "/" .. name .. ".png"
      sys.SYSTEM_spawn({
         "gdk-pixbuf-thumbnailer",
         "-s",
         tostring(math.max(w, h)),
         src,
         dest,
      })
      local dimensions =
         sys.SYSTEM_spawn({ "identify", "-format", "%w %h", dest })
      assert(
         dimensions == w .. " " .. h,
         "Incorrect raster size for " .. name .. ": " .. dimensions
      )
      return dest
   end
   --- Count differing pixels between two painter orders.
   local function render_compare(left, right, fields)
      local a = render_draw(left, 1600, 700)
      local temp = dir .. "/comparison.png"
      render_draw(right, 1600, 700, temp)
      local pixels, diag, status = sys.SYSTEM_spawn(
         { "compare", "-metric", "AE", a, temp, "null:" },
         { allow_failure = true }
      )
      os.remove(temp)
      assert(
         status == 0
            and tonumber((diag .. pixels):match("^%s*([%d.eE+%-]+)")) == 0,
         "Painter order differs in " .. left .. ": " .. diag
      )
      fields.different_channels = 0
      fields.max_channel_difference = 0
      results[#results + 1] = fields
   end
   if not panels_only then
      for _, angle in ipairs({ "0", "45", "90", "180", "270", "359.9" }) do
         render_compare(
            "engine-" .. angle,
            "engine-" .. angle .. "-depth",
            { angle = angle }
         )
      end
      for _, view in ipairs({ "montagem-em-corte", "montagem-fechada" }) do
         render_compare(view .. "-motor", view .. "-depth", { view = view })
         render_materials(
            dir .. "/" .. view .. "-motor.png",
            view == "montagem-em-corte"
         )
         render_draw(view, 1280, 560)
      end
   end
   for _, name in ipairs({
      "formula-crank-list",
      "formula-gas-list",
      "formula-piston-0",
      "formula-crank-0",
      "formula-crank-1",
      "formula-cold-0",
      "angles-list",
      "angles-2",
      "angles-2-pole",
      "angles-2-crossing",
      "compact-angles-list",
      "compact-crank-list",
      "compact-piston-0",
      "compact-crank-0",
   }) do
      local svg = sys.SYSTEM_read(dir .. "/" .. name .. ".svg")
      if name == "angles-2-pole" or name == "angles-2-crossing" then
         assert(svg:find("data-quantity='tan'", 1, true))
         local marker =
            assert(svg:match("<circle data%-live%-marker='current'[^>]+>"))
         local value = marker:match("data%-value='([^']*)'")
         if name == "angles-2-pole" then
            assert(
               value == "" and marker:find("display='none'", 1, true),
               "Expected undefined tangent at pi/2"
            )
         else
            assert(
               tonumber(value) and marker:find("display='inline'", 1, true),
               "Expected a tangent at the recorded crossing"
            )
         end
      end
      local header = svg:match("<svg[^>]+>")
      local w = math.floor(tonumber(header:match("width=['\"]([%d.]+)")) + 0.5)
      local h = math.floor(tonumber(header:match("height=['\"]([%d.]+)")) + 0.5)
      render_draw(name, w, h)
   end
   if #results > 0 then
      sys.SYSTEM_write(
         dir .. "/pixel-equivalence.json",
         json.JSON_encode(results) .. "\n"
      )
   end
   print("Verified " .. #results .. " painter-order image pairs.")
end

return exports

-- EOF
