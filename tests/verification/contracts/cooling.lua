-- Independent fixed-volume reduction. Only the comparison with a Rust reading
-- and the serialization of observed errors convert a decimal to binary64.
local decimal = require("tests.verification.contracts.decimal")
local d = decimal.from
local names = {
   "pressure",
   "hot_mol",
   "matrix",
   "matrix_cold",
   "hot_wall",
   "cold_wall",
   "jacket",
   "stand",
   "plume",
   "wick",
}

local function rates_for(r)
   local function v(name)
      return d(r[name])
   end
   local vh, vc, n = v("vh"), v("vc"), v("moles")
   local ah, ac, t0, bottom =
      v("hot_surface"), v("cold_surface"), v("ambient"), v("bottom")
   local pi =
      d("3.14159265358979323846264338327950288419716939937510582097494459")
   local bore = decimal.sqrt((ah - ac) / pi)
   local sheet = d("0.00012")
   local radius = (bore + sheet) * d("1.187") / d("0.644")
   local plume_cap = d("1.19")
      * pi
      * radius
      * radius
      * bottom
      * d("1.0503")
      / d("2.201")
      * 1005
   local stand_cap, hot_cap, bath_cap =
      v("stand_capacity"), v("hot_capacity"), v("bath_cap")
   local stand_area = stand_cap / (d("0.00022") * 7850 * 490)
   local cold_cap, bed_cap = ac * sheet * 2700 * 900, v("wool_mass") * 245
   local gas_r = d("8.314462618")
   local hot_g, cold_g = v("film") * ah, v("film") * ac
   local wall_g, plume_g =
      185 * 4 * pi * bore * sheet / bottom, 30 * pi * bore * bore
   local radiation = d("0.35") * d("5.670374419e-8")
   local function loss(t, area, film)
      return area * (t - t0) * (film + radiation * (t + t0) * (t * t + t0 * t0))
   end
   return function(state)
      local p, nh, mh, mc, hot, cold, bath, stand, plume, wick =
         table.unpack(state)
      local th, tc = p * vh / (nh * gas_r), p * vc / ((n - nh) * gas_r)
      local wh, wc = hot_g * (hot - th), cold_g * (cold - tc)
      local fh, fc = d("0.035") * (mh - th), d("0.035") * (mc - tc)
      local axial = d("0.025") * (mh - mc)
      local dp = (wh + wc + fh + fc) / (d("2.5") * (vh + vc))
      local enthalpy = d("2.5") * vh * dp - wh - fh
      local dn = enthalpy
         / (d("3.5") * gas_r * (enthalpy.sign >= 0 and tc or th))
      local bridge, jacket = wall_g * (hot - cold), 320 * ac * (cold - bath)
      local support, base = d("0.09") * (stand - hot), plume_g * (plume - hot)
      local plume_stand = 10 * stand_area * (plume - stand)
      return {
         dp,
         dn,
         (-fh - axial) / bed_cap,
         (axial - fc) / bed_cap,
         (base + support - bridge - loss(hot, ah, 8) - wh) / hot_cap,
         (bridge - jacket - wc) / cold_cap,
         (jacket - d("0.15") * (bath - t0)) / bath_cap,
         (plume_stand - support - loss(stand, stand_area, 9)) / stand_cap,
         (-base - plume_stand) / plume_cap,
         -d("0.0045") * (wick - t0) / d("0.045"),
      }
   end
end

local function advance(y, h, rates)
   local function stage(k, dt)
      local out = {}
      for i = 1, #y do
         out[i] = y[i] + dt * k[i]
      end
      return out
   end
   local a = rates(y)
   local b = rates(stage(a, h / 2))
   local c = rates(stage(b, h / 2))
   local last = rates(stage(c, h))
   local sum = {}
   for i = 1, #y do
      sum[i] = a[i] + 2 * b[i] + 2 * c[i] + last[i]
   end
   return stage(sum, h / 6)
end

return function(samples)
   local trace = {}
   for _, r in ipairs(samples) do
      if r.series == "cooling" then
         trace[#trace + 1] = r
      end
   end
   local first = trace[1]
   assert(
      first and first.step == 0 and trace[#trace].step == 600,
      "Incomplete cooling trajectory"
   )
   local errors, mesh, budgets, coarse = {}, {}, {}, {}
   for i, k in ipairs(names) do
      errors[k], mesh[k], budgets[k], coarse[i] =
         0, 0, ({ pressure = 2e-3, hot_mol = 5e-10 })[k] or 2e-5, d(first[k])
   end
   local fine, previous, h, rates = coarse, 0, d(1) / 2400, rates_for(first)
   for _, r in ipairs(trace) do
      assert(
         r.lit == 0
            and r.inlet == 0
            and r.filled ~= 0
            and math.abs(r.omega) <= 1e-12
            and math.abs(r.vh - first.vh) + math.abs(r.vc - first.vc)
               <= 1e-16,
         "Outside cooling domain"
      )
      for _ = previous + 1, r.step do
         coarse = advance(coarse, h, rates)
         fine = advance(advance(fine, h / 2, rates), h / 2, rates)
      end
      previous = r.step
      for i, k in ipairs(names) do
         errors[k] =
            math.max(errors[k], math.abs(r[k] - decimal.number(fine[i])))
         mesh[k] =
            math.max(mesh[k], math.abs(decimal.number(fine[i] - coarse[i])))
         assert(
            errors[k] <= budgets[k] and mesh[k] <= budgets[k] / 10,
            "Cooling budget exceeded: " .. k .. " at " .. previous
         )
      end
   end
   return {
      status = "tested",
      precision_digits = 50,
      reference_steps_s = { "1/2400", "1/4800" },
      samples = #trace,
      max_abs_error = errors,
      max_mesh_difference = mesh,
      absolute_budgets = budgets,
   }
end
