-- Cubic geometry shared by the camera cut, mating rims and visible hit regions.
local S = {}
S.axis, S.seat, S.tilt = -4.15, 0.61474, math.tan(math.rad(12))
--- Round projected coordinates to a fixed decimal precision.
-- @param n number Value to round.
-- @param digits number Optional decimal places.
-- @return number Rounded coordinate.
function S.SHELLS_round(n, digits)
   return tonumber(("%." .. (digits or 5) .. "f"):format(n))
end
local round = S.SHELLS_round
--- Copy a nested vector shape before modifying its geometry.
-- @param value any Input value.
-- @return any Independent copy.
function S.SHELLS_copy(value)
   if type(value) ~= "table" then
      return value
   end
   local result = setmetatable({}, getmetatable(value))
   for k, v in pairs(value) do
      result[k] = S.SHELLS_copy(v)
   end
   return result
end
--- Concatenate path segments in painter order.
-- @param ... table Path segments in traversal order.
-- @return table Concatenated segments.
function S.SHELLS_join(...)
   local result = {}
   for _, list in ipairs({ ... }) do
      for _, v in ipairs(list) do
         result[#result + 1] = v
      end
   end
   return result
end
--- Reverse the order of points in a contour.
-- @param list table Ordered points.
-- @return table Reversed contour.
function S.SHELLS_reverse(list)
   local out = {}
   for i = #list, 1, -1 do
      out[#out + 1] = list[i]
   end
   return out
end
--- Represent a straight segment as a cubic Bézier.
-- @param a table Start point.
-- @param b table End point.
-- @return table Cubic control points.
function S.SHELLS_line(a, b)
   local path = { a }
   for _, t in ipairs({ 1 / 3, 2 / 3 }) do
      path[#path + 1] =
         { round(a[1] + t * (b[1] - a[1])), round(a[2] + t * (b[2] - a[2])) }
   end
   path[4] = b
   return path
end
--- Close the region between the lower and upper arcs.
-- @param lower table Lower arc.
-- @param upper table Upper arc.
-- @return table Closed band outline.
function S.SHELLS_band(lower, upper)
   return S.SHELLS_join(
      lower,
      S.SHELLS_line(lower[#lower], upper[#upper]),
      S.SHELLS_reverse(upper),
      S.SHELLS_line(upper[1], lower[1])
   )
end
--- Sample piecewise cubic Béziers at regular parameter intervals.
-- @param path table Piecewise cubic control points.
-- @param count number Samples per cubic segment.
-- @return table Sampled coordinates.
function S.SHELLS_sample(path, count)
   local points = {}
   for offset = 1, #path, 4 do
      for j = 0, count - 1 do
         local t = j / count
         local weights =
            { (1 - t) ^ 3, 3 * t * (1 - t) ^ 2, 3 * t ^ 2 * (1 - t), t ^ 3 }
         local x, y = 0, 0
         for i, w in ipairs(weights) do
            x = x + w * path[offset + i - 1][1]
            y = y + w * path[offset + i - 1][2]
         end
         points[#points + 1] = { x, y }
      end
   end
   points[#points + 1] = path[#path]
   return points
end
--- Map scene coordinates to interaction pixels.
-- @param points table Scene coordinates.
-- @return table Projected pixel coordinates.
function S.SHELLS_project(points)
   local result = {}
   for _, p in ipairs(points) do
      result[#result + 1] =
         { round(800 + 100 * p[1], 3), round(450 - 100 * p[2], 3) }
   end
   return result
end
--- Scale an arc around the housing seat.
local function shells_radial(arc, r)
   local result = {}
   for i, p in ipairs(arc) do
      result[i] = {
         round(S.axis + (p[1] - S.axis) * r / 0.7),
         round(S.seat + (p[2] - S.seat) * r / 0.7),
      }
   end
   return result
end
--- Update the face, gradient and depth after moving a shell segment.
local function shells_recast(shape, path, dh)
   local dx, dy = 0, 0
   for i = 1, 16, 4 do
      dx = dx + (path[i][1] - shape.p[1][i][1]) / 4
      dy = dy + (path[i][2] - shape.p[1][i][2]) / 4
   end
   shape.p = { path }
   for _, p in ipairs(shape.g) do
      p[1], p[2] = round(p[1] + dx), round(p[2] + dy)
   end
   shape.z = round(shape.z + 8 * (dh * S.tilt - (dy - dh) / S.tilt))
end
--- End the straight chamber sheets where the stamped heel takes over.
--- Recover the lower arc from its matching upper arc, including on a rebuild.
function S.SHELLS_chamberHeel(data)
   for _, track in ipairs(data.objects) do
      if track.id:match("^/[789]/%d+$") then
         local face = data.shapes[track.samples[1] + 1]
         local path = face.p[1]
         local upper = S.SHELLS_reverse({ table.unpack(path, 9, 12) })
         local lower = {}
         for i, pt in ipairs(upper) do
            lower[i] = { pt[1], round(pt[2] - 1.94581) }
         end
         face.p = { S.SHELLS_band(lower, upper) }
      end
   end
end
--- Fit the upper housing to the lower rim and preserve the central opening.
-- @param data table Decoded scene tracks to update.
-- @return boolean Whether new geometry was inserted.
function S.SHELLS_seatUpper(data)
   local tracks = {}
   for _, t in ipairs(data.objects) do
      tracks[t.id] = t
   end
   if tracks["/5/seat/right"] then
      return false
   end
   --- Resolve the fixed shape referenced by an asset track.
   local function shells_shape(id)
      local seq = assert(tracks[id], id).samples
      for _, i in ipairs(seq) do
         assert(i == seq[1] and i >= 0, id)
      end
      return data.shapes[seq[1] + 1]
   end
   --- Append a generated face to the shape tracks.
   local function shells_add(id, face)
      local seq = {}
      for i = 1, #tracks["/5/0"].samples do
         seq[i] = #data.shapes
      end
      data.shapes[#data.shapes + 1] = face
      data.objects[#data.objects + 1] = { id = id, samples = seq }
   end
   local remove = { ["/6/0"] = true }
   for _, i in ipairs({ 19, 21, 23, 25, 27, 39, 41, 43, 45, 47 }) do
      remove["/5/" .. i] = true
   end
   local keep = {}
   for _, t in ipairs(data.objects) do
      if
         not (
            remove[t.id]
            or t.id:match("^/5/7[01]/")
            or t.id:match("^/13/38/")
         )
      then
         keep[#keep + 1] = t
      end
   end
   data.objects = keep
   local finish = shells_shape("/13/38/0")
   for i = 0, 37 do
      local skirt, collar =
         shells_shape("/5/68/" .. i), shells_shape("/13/" .. i)
      local outer = S.SHELLS_reverse({ table.unpack(collar.p[1], 9, 12) })
      for j, p in ipairs(outer) do
         assert(
            p[1] == skirt.p[1][j][1] and p[2] == skirt.p[1][j][2],
            "Disconnected can sector " .. i
         )
      end
      local seam, top =
         shells_radial(outer, 0.65),
         S.SHELLS_reverse({ table.unpack(skirt.p[1], 9, 12) })
      shells_recast(skirt, S.SHELLS_band(seam, top), 0)
      for _, strip in ipairs({
         { "outside", outer, seam },
         { "inside", seam, shells_radial(outer, 0.60) },
      }) do
         local ledge = S.SHELLS_copy(collar)
         shells_recast(
            ledge,
            S.SHELLS_band(strip[2], strip[3]),
            (outer[1][2] - collar.p[1][1][2]) / 2
         )
         ledge.f, ledge.s, ledge.w = finish.f, finish.s, finish.w
         shells_add("/13/seat/" .. i .. "/" .. strip[1], ledge)
      end
      if i == 18 or i == 19 then
         local edge = S.SHELLS_copy(shells_shape("/6/1"))
         local tip = i == 18 and #top or 1
         edge.p = {
            S.SHELLS_join(
               S.SHELLS_line(edge.p[1][i == 18 and 1 or #edge.p[1]], top[tip]),
               S.SHELLS_line(top[tip], seam[tip])
            ),
         }
         edge.z = math.max(
            skirt.z,
            shells_shape(i == 18 and "/5/18" or "/5/49").z
         ) + 0.01
         shells_add(i == 18 and "/5/seat/left" or "/5/seat/right", edge)
      end
   end
   return true
end
return S

-- EOF
