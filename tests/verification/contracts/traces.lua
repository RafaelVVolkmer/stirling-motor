-- Independent kinematics, heat flows and trapezoids on every solver interval.
local inventory = require("tests.verification.contracts.inventory")
local M = { horizons = { warm = 2400, reverse = 160, dry = 32, cooling = 600 } }
local tau = 2 * math.pi
local positive = {
   "rod",
   "radius",
   "inertia",
   "wool_mass",
   "moving_mass",
   "gas_r",
   "hot_mol",
   "cold_mol",
   "vh",
   "vc",
   "pressure",
   "hot_gas",
   "cold_gas",
   "matrix",
   "matrix_cold",
   "hot_wall",
   "cold_wall",
   "film",
   "bath_cap",
}

local function derive(r)
   local x, z, dx = r.pinz, r.piny - r.height, r.radius * math.cos(r.angle)
   local dz = -x * dx / z
   local function length(angle)
      local s, c = math.sin(angle), math.cos(angle)
      local y = r.axle_height
         - r.radius * c
         - math.sqrt(r.rod ^ 2 - (r.radius * s) ^ 2)
      return y
         + math.sqrt(
            (r.central * c) ^ 2 + (r.axle_height + r.central * s - y) ^ 2
         )
   end
   local h = 1e-5
   r.floor_velocity = (length(r.angle + h) - length(r.angle - h))
      * r.omega
      / (2 * h)
   local bore = math.sqrt((r.hot_surface - r.cold_surface) / math.pi)
   local stand_area = r.stand_capacity / (490 * 0.00022 * 7850)
   local function loss(area, film, t)
      return area
         * (t - r.ambient)
         * (
            film
            + 0.35
               * 5.670374419e-8
               * (t + r.ambient)
               * (t * t + r.ambient ^ 2)
         )
   end
   local support = 0.09 * (r.stand - r.hot_wall)
   local bridge = 185
      * tau
      * bore
      * 0.00012
      / (r.bottom / 2)
      * (r.hot_wall - r.cold_wall)
   local limit = r.burn_limit * math.max(0, math.min(1, (r.wick - 400) / 120))
   r.pi, r.tau, r.jacobian, r.curvature =
      math.pi, tau, x - dz, dx + (dx ^ 2 - x ^ 2 + dz ^ 2) / z
   r.gauge_force = (r.pressure - r.atm) * math.pi * r.capradius ^ 2
   r.bed_capacity = r.wool_mass * 490 / 2
   r.wall_net = r.base_input
      + support
      - bridge
      - loss(r.hot_surface, 8, r.hot_wall)
      - r.hot_heat
   r.stand_net = 10 * stand_area * (r.plume - r.stand)
      - loss(stand_area, 9, r.stand)
      - support
   r.water_film, r.burning =
      320, r.lit ~= 0 and math.min(limit, r.air * 0.232 / 3.46) or 0
   r["derivative:floor:time"] = r.floor_velocity
end

function M.read(text, integrals)
   -- contract_samples writes unquoted numerical fields and SI column headers.
   local lines = text:gmatch("[^\r\n]+")
   local header = inventory.fields(assert(lines()), ",")
   assert(
      header[1] == "series" and header[2] == "step",
      "Missing trace headers"
   )
   local units, keys = {}, {}
   for i = 3, #header do
      local key, unit = header[i]:match("^([a-z_]+) %[(.+)%]$")
      assert(
         key and not units[key],
         "Invalid or duplicate column " .. header[i]
      )
      units[key], keys[i] = unit, key
   end
   local samples, observed = {}, {}
   local series, previous, initial, sums, unwrapped, anchor, completed
   for line in lines do
      local fields = inventory.fields(line, ",")
      local name, step = fields[1], tonumber(fields[2])
      if name ~= series then
         assert(
            not observed[name] and M.horizons[name],
            "Unexpected trajectory " .. name
         )
         previous, initial, sums, unwrapped, anchor, completed =
            nil, nil, {}, 0, nil, nil
         for key in pairs(integrals) do
            sums[key] = 0
         end
         series = name
      end
      assert(
         #fields == #header and step == (observed[name] or -1) + 1,
         "Invalid solver row " .. name
      )
      observed[name] = step
      local r = {}
      for i = 3, #header do
         if fields[i] ~= "" then
            local val = tonumber(fields[i])
            assert(
               val and math.abs(val) < math.huge,
               "Invalid trace reading " .. keys[i]
            )
            r[keys[i]] = val + 0.0
         end
      end
      for _, k in ipairs(positive) do
         assert(r[k] > 0, "Expected positive " .. k)
      end
      assert(
         r.inlet >= 0
            and r.inlet <= 1
            and r.brake_coeff >= 0
            and r.brake_coeff <= 0.0015
            and r.wax >= 0
            and math.abs(r.pinz) < r.rod,
         "Invalid controls or geometry"
      )
      derive(r)
      if previous then
         assert(
            math.abs(r.time - previous.time - 1 / 2400) < 1e-13,
            "Invalid trace interval"
         )
         local travel = r.angle - previous.angle
         travel = travel - tau * math.floor(travel / tau + 0.5)
         local before = initial.angle + unwrapped
         unwrapped = unwrapped + travel
         local after = initial.angle + unwrapped
         local turn_a, turn_b =
            math.floor(before / tau), math.floor(after / tau)
         if turn_a ~= turn_b then
            local turn = math.max(turn_a, turn_b)
            local f = (turn * tau - before) / travel
            local function partial(y, x)
               return sums[y .. ":" .. x]
                  + (previous[y] + f * (r[y] - previous[y]) / 2)
                     * f
                     * (r[x] - previous[x])
            end
            local work, heat =
               partial("pressure", "volume"), partial("hot_heat", "time")
            if anchor and anchor.turn ~= turn then
               completed = { work - anchor.work, heat - anchor.heat }
            end
            anchor = { turn = turn, work = work, heat = heat }
         end
         for key, pair in pairs(integrals) do
            local y, x = pair[1], pair[2]
            sums[key] = sums[key]
               + (previous[y] + r[y]) * (r[x] - previous[x]) / 2
         end
      else
         initial = {}
         for k, v in pairs(r) do
            initial[k] = v
         end
         if r.angle == 0 then
            anchor = { turn = 0, work = 0, heat = 0 }
         end
      end
      for k, v in pairs(initial) do
         r["initial:" .. k] = v
      end
      for k, v in pairs(sums) do
         r["integral:" .. k] = v
      end
      if completed then
         r.pv_lap, r.hot_lap = table.unpack(completed)
      end
      r.unwrapped, r.series, r.step = unwrapped, name, step
      if step <= 32 or step % 20 == 0 or r.lap_work ~= previous.lap_work then
         samples[#samples + 1] = r
      end
      previous = r
   end
   assert(inventory.equal(observed, M.horizons), "Incomplete solver trajectory")
   return units, samples
end
return M
