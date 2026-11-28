local S = require("scripts.lib.shells")
local round, rad, cos, sin = S.SHELLS_round, math.rad, math.cos, math.sin
local elevation = rad(12)
--- Project a point from a cylindrical surface.
local function exterior_point(r, h, a)
   return {
      round(S.axis + r * cos(rad(a))),
      round(h - r * sin(elevation) * sin(rad(a))),
   }
end
--- Approximate the projected circular arc with a cubic segment.
local function exterior_arc(r, h, a, b)
   local k = 4 / 3 * math.tan(rad(b - a) / 4)
   --- Calculate the Bézier control point for the arc tangent.
   local function exterior_control(angle, t)
      local p = exterior_point(r, h, angle)
      return {
         round(p[1] - t * r * sin(rad(angle))),
         round(p[2] - t * r * sin(elevation) * cos(rad(angle))),
      }
   end
   return {
      exterior_point(r, h, a),
      exterior_control(a, k),
      exterior_control(b, -k),
      exterior_point(r, h, b),
   }
end
--- Close the shallow dome at the centre of the pressed floor.
local function exterior_dishCentre(face)
   local cap = {}
   for a = 0, 315, 45 do
      cap = S.SHELLS_join(cap, exterior_arc(0.307, -1.513, a, a + 45))
   end
   face.p = { cap }
   face.z = round(-1.513 * 8 * S.tilt)
end
--- Turn the stamped can ends around the same camera axis as the shell.
--- Each station specifies radius and axial height in projected scene units.
local function exterior_ends(closure)
   local faces = {}
   local function exterior_profile(group, name, stations, full)
      local first, last = -178, 62
      if full then
         if closure then
            return
         end
         last = 182
      elseif closure then
         first, last = 62, 182
      end
      -- The silver lip is exposed against the background. Shorter spans there
      -- keep the reflection continuous around the silhouette.
      local span = name == "mouth" and 12 or 20
      for i = 2, #stations do
         local lo, hi = stations[i - 1], stations[i]
         for a = first, last - span, span do
            local b = a + span
            local lower = exterior_arc(lo[1], lo[2], a, b)
            local upper = exterior_arc(hi[1], hi[2], a, b)
            local r, h = (lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2
            local paint = hi[3] and { 0.045, 0.36, 0.16, 1 }
               or { 0.65, 0.67, 0.69, 1 }
            local forward = sin(rad((a + b) / 2))
            -- At a contact, sorting by sector centres lets the wider green
            -- facets poke through the covering wrap. Its near face must paint
            -- after the whole contact arc (including half a support facet).
            if
               (name == "elastic" or name:match("^latex%-")) and forward > 0
            then
               forward = sin(rad(math.max(a - 4, math.min(90, b + 4))))
            end
            faces[#faces + 1] = {
               ("/%d/formed/%s/%d/%d"):format(group, name, i, a),
               {
                  p = { S.SHELLS_band(lower, upper) },
                  f = { paint },
                  s = { paint },
                  w = 0.45,
                  g = { lower[1], lower[4] },
                  z = round(8 * (h * S.tilt + r * forward * cos(elevation))),
               },
            }
         end
      end
   end
   -- The red support has an open mouth. The fold returns down its inner wall.
   exterior_profile(5, "mouth", {
      { 0.550, 2.754 },
      { 0.552, 2.775 },
      { 0.565, 2.786 },
      { 0.588, 2.793 },
      { 0.601, 2.810 },
      { 0.602, 2.835 },
      { 0.590, 2.854 },
      { 0.566, 2.866 },
      { 0.536, 2.864 },
      { 0.515, 2.851 },
      { 0.506, 2.828 },
      { 0.503, 2.799 },
      { 0.469, 2.778 },
      { 0.463, 2.745 },
   }, true)
   -- The membrane seats inside the green rim. The cut exposes its return.
   exterior_profile(13, "seat", {
      { 0.644, 0.39 },
      { 0.648, 0.47, true },
      { 0.673, 0.525, true },
      { 0.701, 0.556, true },
      { 0.703, 0.588, true },
      { 0.714, 0.598 },
      { 0.714, 0.618 },
      { 0.697, 0.634 },
      { 0.673, 0.634 },
      { 0.657, 0.620 },
   }, false)
   -- The balloon folds over the bead. Its clamped perimeter and the loop
   -- of natural rubber stay intact across the inspection window.
   exterior_profile(13, "latex-fold", {
      { 0.599, 0.615 },
      { 0.655, 0.631 },
      { 0.698, 0.648 },
      { 0.716, 0.637 },
      { 0.722, 0.612 },
      { 0.718, 0.603 },
   }, true)
   -- Only the hem below the band is exposed on this side.
   exterior_profile(13, "latex-hem", {
      { 0.718, 0.510 },
      { 0.721, 0.500 },
      { 0.714, 0.482 },
   }, true)
   exterior_profile(13, "elastic", {
      { 0.718, 0.510 },
      { 0.731, 0.513 },
      { 0.740, 0.527 },
      { 0.741, 0.568 },
      { 0.737, 0.587 },
      { 0.727, 0.601 },
      { 0.718, 0.603 },
   }, true)
   -- Drawn aluminium turns under the green body onto a narrow standing ring.
   exterior_profile(10, "heel", {
      { 0.491, -1.654 },
      { 0.520, -1.671 },
      { 0.548, -1.667 },
      { 0.563, -1.649 },
      { 0.569, -1.614 },
   }, true)
   exterior_profile(7, "shoulder", {
      { 0.569, -1.614 },
      { 0.576, -1.575 },
      { 0.597, -1.537, true },
      { 0.627, -1.481, true },
      { 0.642, -1.431, true },
      { 0.64375, -1.3858, true },
   }, false)
   -- The exposed floor is dished up inside the foot, including in the cut.
   exterior_profile(10, "dish", {
      { 0.569, -1.614 },
      { 0.540, -1.606 },
      { 0.516, -1.562 },
      { 0.442, -1.534 },
      { 0.307, -1.513 },
   }, true)
   return faces
end
--- Build the closed housing in depth order.
local function exterior_build(source)
   local added = exterior_ends(true)
   --- Append a generated face to the shape tracks.
   local function exterior_add(group, s)
      added[#added + 1] = { ("/%d/exterior/%d"):format(group, #added), s }
   end
   --- Calculate the projected depth for painter ordering.
   local function exterior_depth(r, h, a)
      return 8 * (h * S.tilt + r * sin(rad(a)) * cos(elevation))
   end
   --- Construct a shaded face between two arcs.
   local function exterior_face(group, lo, hi, z, colors, width)
      local y = (lo[1][2] + lo[#lo][2] + hi[1][2] + hi[#hi][2]) / 4
      exterior_add(group, {
         p = { S.SHELLS_band(lo, hi) },
         f = colors,
         s = colors,
         w = width or 0.65,
         g = { { lo[1][1], y }, { lo[#lo][1], y } },
         z = round(z),
      })
   end
   --- Calculate the highlight and shadow for a curved wall.
   local function exterior_colors(k0, k1, a)
      local f = (cos(rad(a)) - cos(rad(62))) / (cos(rad(182)) - cos(rad(62)))
      local result, last = {}, source[k1].f
      for i, v in ipairs(source[k0].f[1]) do
         result[i] = round(v + (last[#last][i] - v) * f)
      end
      return result
   end
   --- Add an annular metal face.
   local function exterior_ring(group, r, inner, h, a, b, color, width)
      exterior_face(
         group,
         exterior_arc(r, h, a, b),
         exterior_arc(inner, h, a, b),
         exterior_depth((r + inner) / 2, h, (a + b) / 2),
         { color },
         width or 0.4
      )
   end
   --- Build the visible outer cylindrical surface.
   local function exterior_wall(group, r, lo, hi, k0, k1, a, b)
      exterior_face(
         group,
         exterior_arc(r, lo, a, b),
         exterior_arc(r, hi, a, b),
         exterior_depth(r, (lo + hi) / 2, (a + b) / 2),
         { exterior_colors(k0, k1, a), exterior_colors(k0, k1, b) }
      )
   end
   --- Recover the source height before camera projection.
   local function exterior_height(key, index, r)
      return source[key].p[1][index][2] + r * sin(elevation) * sin(rad(62))
   end
   local stand, jacket, chamber, collar = 1.1875, 1.05, 0.64375, 0.7
   local top = exterior_height("/2/1", 9, stand)
   local base = top - (source["/0/0"].p[1][9][2] - source["/0/0"].p[1][5][2])
   local cold_top, cold_base =
      exterior_height("/14/3204", 9, jacket),
      exterior_height("/14/3204", 5, jacket)
   local chamber_base, chamber_top, seat =
      exterior_height("/7/19", 1, chamber),
      exterior_height("/7/19", 13, chamber),
      exterior_height("/13/19", 13, collar)
   local half = math.deg(0.09 / stand)
   local vents = { 83, 128, 173 }
   local stops = { [62] = true, [182] = true }
   for a = 64, 181, 4 do
      stops[a] = true
   end
   for _, center in ipairs(vents) do
      for i = 0, 12 do
         stops[center + half * cos(i * math.pi / 12)] = true
      end
   end
   local angles = {}
   for a in pairs(stops) do
      angles[#angles + 1] = a
   end
   table.sort(angles, function(a, b)
      return a > b
   end)
   --- Calculate the exposed height intervals for a vent.
   local function exterior_ventHeights(a, c)
      local dh = 0.09
         * math.sqrt(math.max(0, 1 - ((a - c) / half) ^ 2))
         * cos(elevation)
      local levels = { base }
      for _, h in ipairs({ 0.63, 1.20, 1.76, 2.30 }) do
         levels[#levels + 1] = base + h - dh
         levels[#levels + 1] = base + h + dh
      end
      levels[#levels + 1] = top
      return levels
   end
   for i = 1, #angles - 1 do
      local a, b = angles[i], angles[i + 1]
      local center
      for _, c in ipairs(vents) do
         if math.abs((a + b) / 2 - c) < half then
            center = c
         end
      end
      if center then
         local l, r =
            exterior_ventHeights(a, center), exterior_ventHeights(b, center)
         for j = 1, #l, 2 do
            exterior_face(
               0,
               S.SHELLS_line(
                  exterior_point(stand, l[j], a),
                  exterior_point(stand, r[j], b)
               ),
               S.SHELLS_line(
                  exterior_point(stand, l[j + 1], a),
                  exterior_point(stand, r[j + 1], b)
               ),
               exterior_depth(
                  stand,
                  (l[j] + l[j + 1] + r[j] + r[j + 1]) / 4,
                  (a + b) / 2
               ),
               {
                  exterior_colors("/0/44", "/0/21", a),
                  exterior_colors("/0/44", "/0/21", b),
               }
            )
         end
         -- Expose the same sheet thickness at each punch as at the cut edge.
         local inside = stand - 0.03125
         for j = 2, #l - 1 do
            local outer = S.SHELLS_line(
               exterior_point(stand, l[j], a),
               exterior_point(stand, r[j], b)
            )
            local inner = S.SHELLS_line(
               exterior_point(inside, l[j], a),
               exterior_point(inside, r[j], b)
            )
            if j % 2 == 1 then
               outer, inner = S.SHELLS_reverse(outer), S.SHELLS_reverse(inner)
            end
            exterior_face(
               3,
               outer,
               inner,
               exterior_depth(
                  (stand + inside) / 2,
                  (l[j] + r[j]) / 2,
                  (a + b) / 2
               ),
               { { 0.32, 0.32, 0.32, 1 } },
               0
            )
         end
      else
         exterior_wall(0, stand, base, top, "/0/44", "/0/21", a, b)
      end
   end
   for a = 182, 66, -4 do
      local b = a - 4
      exterior_ring(0, stand, jacket, top, a, b, source["/0/66/0"].f[1])
      exterior_wall(
         14,
         jacket,
         cold_base,
         cold_top,
         "/14/1021",
         "/14/1020",
         a,
         b
      )
      exterior_ring(
         14,
         jacket,
         1.01875,
         cold_top,
         a,
         b,
         source["/14/3204"].f[1]
      )
      exterior_ring(
         15,
         1.01875,
         chamber,
         0.49,
         a,
         b,
         { 0.2, 0.69412, 1, 0.62 },
         0
      )
      exterior_wall(
         7,
         chamber,
         chamber_base,
         chamber_top,
         "/7/19",
         "/7/18",
         a,
         b
      )
      exterior_wall(13, collar, chamber_top, seat, "/13/19", "/13/18", a, b)
      exterior_ring(
         13,
         collar,
         0.60,
         seat,
         a,
         b,
         source["/13/seat/19/inside"].f[1]
      )
   end
   local lift = source["/5/51"].p[1][13][2] - source["/5/50"].p[1][9][2]
   for i = 17, 50 do
      if source["/5/" .. i] then
         local s = S.SHELLS_copy(source["/5/" .. i])
         local lo = S.SHELLS_reverse({ table.unpack(s.p[1], 9, 12) })
         local hi = {}
         for j, v in ipairs(lo) do
            hi[j] = { v[1], round(v[2] + lift) }
         end
         s.p = { S.SHELLS_band(lo, hi) }
         local x = (lo[1][1] + lo[#lo][1]) / 2 - S.axis
         s.z = round(
            8
               * (
                  (lo[1][2] + lo[#lo][2] + lift) / 2 * S.tilt
                  + math.sqrt(math.max(0, 0.65 ^ 2 - x ^ 2)) / cos(elevation)
               )
         )
         exterior_add(5, s)
      end
   end
   --- Recover the axial coordinate from a projected point.
   local function exterior_axis(p, r)
      return p[2] - sin(elevation) * math.sqrt(r * r - (p[1] - S.axis) ^ 2)
   end
   local shoulder = source["/5/69/0"].p[1]
   local body, mouth =
      exterior_axis(shoulder[1], 0.65), exterior_axis(shoulder[13], 0.55)
   for i = 0, 57 do
      local s = S.SHELLS_copy(source["/5/69/" .. i])
      local lo, hi =
         { table.unpack(s.p[1], 1, 4) },
         S.SHELLS_reverse({ table.unpack(s.p[1], 9, 12) })
      local restored, diff = {}, 0
      for j, p in ipairs(hi) do
         restored[j] = {
            round(S.axis + (p[1] - S.axis) * 0.65 / 0.55),
            round(body + (p[2] - mouth) * 0.65 / 0.55),
         }
         for k = 1, 2 do
            diff = math.max(diff, math.abs(lo[j][k] - restored[j][k]))
         end
      end
      if diff >= 0.001 then
         s.p = { S.SHELLS_band(restored, lo) }
         s.z = s.z - 0.08
         exterior_add(5, s)
      end
   end
   local h = mouth
   local cap = {}
   for a = 0, 315, 45 do
      cap = S.SHELLS_join(cap, exterior_arc(0.47, h, a, a + 45))
   end
   exterior_add(5, {
      p = { cap },
      f = { { 0.62, 0.105, 0.134, 1 }, { 0.86, 0.17, 0.20, 1 } },
      s = { { 0.52, 0.09, 0.11, 1 } },
      w = 0.45,
      g = { { -4.62, h }, { -3.68, h } },
      z = 8 * h * S.tilt,
   })
   added[#added][1] = "/5/lid"
   local removed = { "/2/0", "/2/1", "/9/0", "/9/1", "/14/3203", "/14/3204" }
   for id in pairs(source) do
      local n = tonumber(id:match("^/23/0/[12]/(%d+)$"))
      if
         id:match("^/23/[23]/")
         or id:match("^/24/")
         or (n and n >= 1 and n <= 12)
      then
         removed[#removed + 1] = id
      end
   end
   table.sort(removed)
   return { added = added, removed = removed }
end
return {
   EXTERIOR_build = exterior_build,
   EXTERIOR_point = exterior_point,
   EXTERIOR_ends = exterior_ends,
   EXTERIOR_dishCentre = exterior_dishCentre,
}

-- EOF
