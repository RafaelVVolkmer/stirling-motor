local sys = require("scripts.lib.system")
--- Reduce a contour within the specified distance tolerance.
local function contours_simplify(points, first, last, limit, out)
   local a, b = points[first], points[last]
   local dx, dy = b[1] - a[1], b[2] - a[2]
   local len = dx * dx + dy * dy
   local best, split = limit * limit, nil
   for i = first + 1, last - 1 do
      local px, py = points[i][1] - a[1], points[i][2] - a[2]
      local t = len == 0 and 0
         or math.max(0, math.min(1, (px * dx + py * dy) / len))
      local d = (px - t * dx) ^ 2 + (py - t * dy) ^ 2
      if d > best then
         best, split = d, i
      end
   end
   if split then
      contours_simplify(points, first, split, limit, out)
      contours_simplify(points, split, last, limit, out)
   else
      out[#out + 1] = a
   end
end
--- Follow exposed pixel edges to construct closed contour rings.
local function contours_trace(raw, w, h, x0, y0, scale)
   local edges, stride = {}, w + 1
   --- Read the sampled edge used to close the viewing window.
   local function contours_edge(a, b)
      if not edges[a] then
         edges[a] = {}
      end
      table.insert(edges[a], b)
   end
   for y = 0, h do
      local previous = false
      for x = 0, w do
         local inside = x < w and y < h and raw:byte(y * w + x + 1) == 255
         local above = x < w and y > 0 and raw:byte((y - 1) * w + x + 1) == 255
         local p = y * stride + x
         if inside and not previous then
            contours_edge(p + stride, p)
         elseif previous and not inside then
            contours_edge(p, p + stride)
         end
         if inside and not above then
            contours_edge(p, p + 1)
         elseif above and not inside then
            contours_edge(p + 1, p)
         end
         previous = inside
      end
   end
   local rings = {}
   while next(edges) do
      local first = next(edges)
      local ring, p, previous, area = {}, first, nil, 0
      repeat
         local x, y = p % stride, p // stride
         ring[#ring + 1] = { x, y }
         local opts = assert(edges[p], "Open projected boundary")
         local index = #opts
         if previous and #opts > 1 then
            local turn = (y + x - previous % stride) * stride
               + x
               - (y - previous // stride)
            for i, v in ipairs(opts) do
               if v == turn then
                  index = i
               end
            end
         end
         local q = table.remove(opts, index)
         if #opts == 0 then
            edges[p] = nil
         end
         area = area + x * (q // stride) - (q % stride) * y
         previous, p = p, q
      until p == first
      if math.abs(area) > 2 * scale ^ 2 then
         ring[#ring + 1] = ring[1]
         local reduced = {}
         contours_simplify(ring, 1, #ring, 0.32 * scale, reduced)
         for _, v in ipairs(reduced) do
            v[1], v[2] = x0 + v[1] / scale, y0 + v[2] / scale
         end
         rings[#rings + 1] = { closed = true, points = reduced }
      end
   end
   return rings
end
local exports = {}

--- Recover visible selection rings from a supersampled occlusion mask.
-- @param fixed table Depth-sorted visible tracks.
-- @param selected table Set of selected shape families.
-- @return table Closed rings in screen coordinates.
function exports.CONTOURS_traceRegion(fixed, selected)
   local xmin, xmax, ymin, ymax = math.huge, -math.huge, math.huge, -math.huge
   local nodes = {}
   for _, entry in ipairs(fixed) do
      local shape, active = entry.shape, selected[entry.family]
      local paths = {}
      for _, path in ipairs(shape.p) do
         if #path > 0 then
            local coords = {}
            for i, p in ipairs(path) do
               if active then
                  xmin = math.min(xmin, p[1])
                  xmax = math.max(xmax, p[1])
                  ymin = math.min(ymin, p[2])
                  ymax = math.max(ymax, p[2])
               end
               if i == 1 or (i - 1) % 4 ~= 0 then
                  coords[#coords + 1] = (i == 1 and "M" or i == 2 and "C" or "")
                     .. p[1]
                     .. ","
                     .. p[2]
               end
            end
            if
               path[1][1] == path[#path][1] and path[1][2] == path[#path][2]
            then
               coords[#coords + 1] = "Z"
            end
            paths[#paths + 1] = table.concat(coords, " ")
         end
      end
      local color = active and "white" or "black"
      local fill = shape.f[1][4] >= 0.5 and color or "none"
      local stroke = shape.s[1][4] >= 0.5 and shape.w ~= 0 and color or "none"
      if fill ~= "none" or stroke ~= "none" then
         nodes[#nodes + 1] = ("<path d='%s' fill='%s' stroke='%s' stroke-width='%s' stroke-linejoin='round'/>"):format(
            table.concat(paths),
            fill,
            stroke,
            shape.w / 100
         )
      end
   end
   assert(xmin < xmax, "Missing selected housing")
   local x, y =
      math.floor(800 + 100 * xmin) - 3, math.floor(450 - 100 * ymax) - 3
   local w, h =
      math.ceil(800 + 100 * xmax) + 3 - x, math.ceil(450 - 100 * ymin) + 3 - y
   local svg = ("<svg xmlns='http://www.w3.org/2000/svg' width='%d' height='%d' viewBox='%d %d %d %d'><rect x='%d' y='%d' width='%d' height='%d' fill='black'/><g transform='translate(800 450) scale(100 -100)'>"):format(
      w * 4,
      h * 4,
      x,
      y,
      w,
      h,
      x,
      y,
      w,
      h
   )
   local raw = sys.SYSTEM_spawn({
      os.getenv("MAGICK") or "convert",
      "svg:-",
      "-colorspace",
      "gray",
      "-threshold",
      "50%",
      "-depth",
      "8",
      "gray:-",
   }, { input = svg .. table.concat(nodes) .. "</g></svg>" })
   assert(#raw == w * h * 16, "Incomplete raster mask")
   return contours_trace(raw, w * 4, h * 4, x, y, 4)
end

return exports

-- EOF
