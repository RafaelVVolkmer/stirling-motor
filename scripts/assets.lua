local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local S = require("scripts.lib.shells")
local E = require("scripts.lib.exterior")
local region = require("scripts.lib.contours").CONTOURS_traceRegion
local exports = {}

--- Prepare scene tracks, occlusion contours and the closed exterior.
-- @param dir string Optional directory holding the compressed scene assets.
function exports.ASSETS_prepare(dir)
   dir = dir or "crates/scene/assets"
   local files =
      { "motor.vectors.json.gz", "interaction.json.gz", "exterior.json.gz" }
   local recipes = {
      "assets",
      "lib/shells",
      "lib/contours",
      "lib/exterior",
      "lib/json",
      "lib/system",
   }
   local receipt = dir .. "/preparation.sha256"
   --- Identify the complete asset recipe and its compressed products.
   local function assets_fingerprint()
      local hashes = {}
      for _, name in ipairs(recipes) do
         hashes[#hashes + 1] = sys.SYSTEM_sha("scripts/" .. name .. ".lua")
      end
      for _, name in ipairs(files) do
         if not sys.uv.fs_stat(dir .. "/" .. name) then
            return nil
         end
         hashes[#hashes + 1] = sys.SYSTEM_sha(dir .. "/" .. name)
      end
      return table.concat(hashes, "\n") .. "\n"
   end
   if
      sys.uv.fs_stat(receipt)
      and sys.SYSTEM_read(receipt) == assets_fingerprint()
   then
      print("Vector assets are current.")
      return
   end
   --- Read the complete binary file.
   local function assets_read(name)
      return json.JSON_decode(
         sys.SYSTEM_spawn({ "gzip", "-dc", dir .. "/" .. name })
      )
   end
   --- Encode canonical JSON and compress it without a timestamp.
   local function assets_pack(data)
      return sys.SYSTEM_spawn(
         { "gzip", "-n", "-9", "-c" },
         { input = json.JSON_encode(data) }
      )
   end
   local v = assets_read("motor.vectors.json.gz")
   S.SHELLS_chamberHeel(v)
   S.SHELLS_seatUpper(v)
   local tracks, used = {}, {}
   for _, t in ipairs(v.objects) do
      if t.id == "/10/0" then
         E.EXTERIOR_dishCentre(v.shapes[t.samples[1] + 1])
      end
      if
         not t.id:match("^/21/")
         and not t.id:find("/formed/", 1, true)
         and not t.id:match("^/5/73/") -- Superseded by the continuous rolled mouth.
         and not t.id:match("^/10/1/")
      then
         tracks[#tracks + 1] = t
         for _, n in ipairs(t.samples) do
            if n >= 0 then
               used[n] = true
            end
         end
      end
   end
   local shapes, remap = {}, {}
   for i, s in ipairs(v.shapes) do
      if used[i - 1] then
         remap[i - 1] = #shapes
         shapes[#shapes + 1] = s
      end
   end
   local ends = E.EXTERIOR_ends(false)
   local outputs = {}
   do
      local static = 0
      for _, t in ipairs(tracks) do
         local still = true
         for j, n in ipairs(t.samples) do
            t.samples[j] = n >= 0 and remap[n] or -1
            still = still and t.samples[j] == t.samples[1]
         end
         if still then
            static = static + 1
         end
      end
      for _, face in ipairs(ends) do
         local samples = {}
         for i = 1, #tracks[1].samples do
            samples[i] = #shapes
         end
         tracks[#tracks + 1] = { id = face[1], samples = samples }
         shapes[#shapes + 1] = face[2]
      end
      static = static + #ends
      v.objects, v.shapes = tracks, shapes
      local raw = json.JSON_encode(v)
      outputs["motor.vectors.json.gz"] = sys.SYSTEM_spawn(
         { "gzip", "-n", "-9", "-c" },
         { input = raw }
      )
      outputs["conversion.json"] = json.JSON_encode({
         objects = #tracks,
         shapes = #shapes,
         static_objects = static,
         samples = #tracks[1].samples,
         uncompressed_bytes = #raw,
         compressed_bytes = #outputs["motor.vectors.json.gz"],
         video_assets = false,
         removed_legacy_wool_tracks = 217,
      }) .. "\n"
   end
   local data = assets_read("interaction.json.gz")
   data.fixed_parts = data.fixed_parts or json.JSON_object()
   local dirty = false
   for _, part in ipairs(data.parts) do
      local key = part.key
      if part.static and not data.fixed_parts[key] then
         local reference = data.frames[1].parts[key]
         local bytes = json.JSON_encode(reference)
         local same = true
         for _, f in ipairs(data.frames) do
            if json.JSON_encode(f.parts[key]) ~= bytes then
               same = false
               break
            end
         end
         if same then
            data.fixed_parts[key] = reference
            for _, f in ipairs(data.frames) do
               f.parts[key] = nil
            end
            dirty = true
         end
      end
   end
   local source = {}
   for _, t in ipairs(v.objects) do
      if t.samples[1] >= 0 then
         source[t.id] = v.shapes[t.samples[1] + 1]
      end
   end
   --- Resolve the visible shape families from the sorted draw tracks.
   local function assets_layers(groups, exterior)
      local families, blocked = {}, {}
      for _, group in pairs(groups) do
         for family in pairs(group) do
            families[family] = true
         end
      end
      for _, id in ipairs(exterior.removed) do
         blocked[id] = true
      end
      local result = {}
      --- Append an eligible source shape to its family.
      local function assets_entry(id, shape)
         if not shape or blocked[id] then
            return
         end
         local family = id:match("^/([^/]+)")
         if id:match("^/23/[045]/") then
            family = "journal"
         elseif id:match("^/23/1[45]/") then
            family = "wheel"
         end
         if families[family] then
            result[#result + 1] =
               { family = family, shape = shape, order = #result }
         end
      end
      for _, t in ipairs(v.objects) do
         assets_entry(t.id, source[t.id])
      end
      for _, item in ipairs(exterior.added) do
         assets_entry(item[1], item[2])
      end
      table.sort(result, function(a, b)
         if a.shape.z == b.shape.z then
            return a.order < b.order
         end
         return a.shape.z < b.shape.z
      end)
      return result
   end
   --- Index whitespace-separated family identifiers.
   local function assets_set(words)
      local t = {}
      for k in words:gmatch("%S+") do
         t[k] = true
      end
      return t
   end
   local recipe = outputs["motor.vectors.json.gz"]
      or sys.SYSTEM_read(dir .. "/motor.vectors.json.gz")
   for _, p in ipairs({ "assets", "lib/shells", "lib/contours", "lib/exterior" }) do
      recipe = recipe .. sys.SYSTEM_read("scripts/" .. p .. ".lua")
   end
   local digest = sys.SYSTEM_spawn({ "sha256sum" }, { input = recipe })
      :match("^%x+")
   do
      local groups = {
         lower_shell = assets_set("0 1 2 3 4"),
         upper_shell = assets_set("5 6"),
         chamber = assets_set("7 8 9 13"),
         others = assets_set("10 14 16 17 18"),
      }
      local fixed = assets_layers(groups, { removed = {}, added = {} })
      for _, key in ipairs({ "upper_shell", "lower_shell", "chamber" }) do
         local part = data.fixed_parts[key]
         local details = {}
         if key == "upper_shell" then
            for _, id in ipairs({ "/6/1", "/5/seat/left", "/5/seat/right" }) do
               details[#details + 1] = {
                  closed = false,
                  points = S.SHELLS_project(
                     S.SHELLS_sample(source[id].p[1], 5)
                  ),
               }
            end
         elseif key == "lower_shell" then
            for _, p in ipairs(part.outline) do
               if not p.closed then
                  details[#details + 1] = p
               end
            end
         end
         part.hit = region(fixed, groups[key])
         assert(#part.hit > 0, key)
         part.outline = S.SHELLS_join(part.hit, details)
      end
      data.can_contours, dirty = 1, true
   end
   do
      local exterior = E.EXTERIOR_build(source)
      local groups = {
         lower_shell = assets_set("0 1 3 4"),
         upper_shell = assets_set("5 6"),
         cold = assets_set("14 15 16 17"),
         chamber = assets_set("7 8 13"),
         hot = assets_set("10 18"),
         crank = assets_set("journal"),
         wheel = assets_set("wheel"),
      }
      local fixed = assets_layers(groups, exterior)
      groups.wheel = nil
      data.exterior_parts = json.JSON_object()
      for key, selected in pairs(groups) do
         local rings = region(fixed, selected)
         local origin = data.fixed_parts[key] or data.frames[1].parts[key]
         local leader, details = S.SHELLS_copy(origin.leader), {}
         if key == "upper_shell" then
            for _, p in ipairs(origin.outline) do
               if not p.closed then
                  details[#details + 1] = p
               end
            end
         end
         if #leader > 0 then
            local best, endpoint = math.huge, leader[#leader]
            for _, r in ipairs(rings) do
               for i, a in ipairs(r.points) do
                  local b = r.points[i % #r.points + 1]
                  local dx, dy = b[1] - a[1], b[2] - a[2]
                  local l = dx ^ 2 + dy ^ 2
                  local t = l == 0 and 0
                     or math.max(
                        0,
                        math.min(
                           1,
                           (
                              (endpoint[1] - a[1]) * dx
                              + (endpoint[2] - a[2]) * dy
                           ) / l
                        )
                     )
                  local x, y =
                     S.SHELLS_round(a[1] + t * dx, 3),
                     S.SHELLS_round(a[2] + t * dy, 3)
                  local d = (x - endpoint[1]) ^ 2 + (y - endpoint[2]) ^ 2
                  if d < best then
                     best = d
                     leader[#leader] = { x, y }
                  end
               end
            end
         end
         data.exterior_parts[key] = {
            hit = rings,
            outline = S.SHELLS_join(rings, details),
            leader = leader,
         }
      end
      local rim = {}
      for a = 62, 182, 4 do
         rim[#rim + 1] = E.EXTERIOR_point(0.65, 0.61474, a)
      end
      --- Read the sampled edge used to close the viewing window.
      local function assets_edge(id)
         return S.SHELLS_sample(source[id].p[1], 6)
      end
      data.red_window = S.SHELLS_project(
         S.SHELLS_join(
            assets_edge("/6/1"),
            assets_edge("/5/seat/right"),
            rim,
            S.SHELLS_reverse(assets_edge("/5/seat/left"))
         )
      )
      data.exterior_source, dirty = digest, true
      outputs["exterior.json.gz"] = assets_pack(exterior)
   end
   if dirty then
      data.version = "rust-2"
      outputs["interaction.json.gz"] = assets_pack(data)
   end
   local scratch = sys.SYSTEM_scratch("assets")
   for name, bytes in pairs(outputs) do
      sys.SYSTEM_write(scratch .. "/" .. name, bytes)
   end
   -- Publish the recipe digest last so an interrupted import is retried.
   for _, name in ipairs({
      "motor.vectors.json.gz",
      "conversion.json",
      "exterior.json.gz",
      "interaction.json.gz",
   }) do
      if outputs[name] then
         assert(sys.uv.fs_rename(scratch .. "/" .. name, dir .. "/" .. name))
      end
   end
   sys.SYSTEM_write(
      scratch .. "/preparation.sha256",
      assert(assets_fingerprint())
   )
   assert(sys.uv.fs_rename(scratch .. "/preparation.sha256", receipt))
   sys.SYSTEM_remove(scratch)
   print(
      next(outputs) and "Prepared vector assets and selection contours."
         or "Vector assets are current."
   )
end

return exports

-- EOF
