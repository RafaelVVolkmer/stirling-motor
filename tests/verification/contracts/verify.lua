local sys = require("scripts.lib.system")
local json = require("scripts.lib.json")
local inventory = require("tests.verification.contracts.inventory")
local formal = require("tests.verification.contracts.formal")
local equations = require("tests.verification.contracts.expressions")
local traces = require("tests.verification.contracts.traces")
local cooling = require("tests.verification.contracts.cooling")
local mutants = require("tests.verification.contracts.mutants")
local M = {}
local catalog_path = "crates/lesson/content/equations.json"
local dir = "temp/reports/validation"
local domains = {
   geometry = "Rigid rods, positive crank and rod length, lower slider branch, shaft angle in radians.",
   mechanism = "Validated planar linkage, positive translating mass and inertia, both shaft directions.",
   nylon = "Nonnegative spring and damper, slack at zero extension, taut and clipped tensile branches.",
   gas = "Sealed ideal gas, common absolute pressure in Pa, positive cell volumes, charges and absolute temperatures.",
   thermal = "Lumped bodies at positive absolute temperature, constant capacities, signed heat into each body.",
   film = "Positive conductance and exchange area, absolute temperatures in K and signed wall-to-gas heat.",
   brake = "Viscous brake coefficient in [0, 0.0015] N m s/rad and signed shaft speed.",
   fuel = "Wax candle with calibrated density and bounded inlet fraction, oxygen and wick limited combustion.",
   trajectory = "Fixed midpoint steps of 1/2400 s since sealing, continuous command-free segment, zero initial work counters.",
   smooth = "First four solver intervals after release in each trace, before contact or change of nylon branch.",
   fuel_ratio = "Brake/fuel energy in percent, available for |fuel energy| >= 1e-12 J.",
   lap = "Two successive crossings one turn apart; work and energy refer to that same completed interval.",
   heat_engine_lap = "Completed turn with strictly positive signed hot-wall heat.",
   reservoirs = "Hot wall >= cold wall > 0 K. Ideal two-reservoir comparison using instantaneous wall temperatures.",
   water = "Water-filled jacket, single-phase lumped bath, with positive combined heat capacity.",
   water_zero = "Water-filled jacket, sensible energy relative to ambient. The empty jacket contributes zero water heat or water flux.",
   cos_ratio = "Shaft angle in radians with |cos(theta)| >= 1e-12.",
   sin_ratio = "Shaft angle in radians with |sin(theta)| >= 1e-12.",
}
local function applicability(domain, r)
   if domain == "smooth" and r.step > 4 then
      return "skip"
   end
   if domain == "water_zero" and r.filled == 0 then
      return "zero"
   end
   local unavailable = (
      domain == "fuel_ratio" and math.abs(r.fuel_energy) < 1e-12
   )
      or (domain == "lap" and not r.pv_lap)
      or (domain == "heat_engine_lap" and (not r.hot_lap or r.hot_lap <= 0))
      or (domain == "reservoirs" and (r.hot_wall < r.cold_wall or r.cold_wall <= 0))
      or (domain == "cos_ratio" and math.abs(math.cos(r.angle)) < 1e-12)
      or (domain == "sin_ratio" and math.abs(math.sin(r.angle)) < 1e-12)
      or (domain == "water" and r.filled == 0)
   return unavailable and "unavailable" or "available"
end

function M.catalog()
   local lesson = json.JSON_decode(sys.SYSTEM_read(catalog_path))
   assert(not lesson.parts.angles, "Reserved section angles")
   lesson.parts.angles = lesson.angle_relations
   local relations, contracts = {}, {}
   for part, data in pairs(lesson.parts) do
      for _, rel in ipairs(data.relations) do
         local key = part .. "." .. rel.result
         assert(not relations[key], "Duplicate relation " .. key)
         relations[key] = rel
      end
   end
   local integrals = {
      ["pressure:volume"] = { "pressure", "volume" },
      ["hot_heat:time"] = { "hot_heat", "time" },
   }
   for _, spec in ipairs(inventory.read("catalog")) do
      for key in spec.ids:gmatch("%S+") do
         assert(not contracts[key], "Duplicate contract " .. key)
         local rel = assert(relations[key], "Unknown relation " .. key)
         local source = rel.expression
         local before, after = spec.mutant:match("^(.-)=>(.*)$")
         local start, stop = source:find(before, 1, true)
         assert(start, "Unapplied mutation " .. key)
         local mutated = source:sub(1, start - 1)
            .. after
            .. source:sub(stop + 1)
         for _, text in ipairs({ source, mutated, spec.oracle }) do
            for y, x in
               equations
                  .notation(text)
                  :gmatch("integral%(([%w_]+),%s*([%w_]+)%)")
            do
               integrals[y .. ":" .. x] = { y, x }
            end
         end
         contracts[key] = {
            result = rel.result,
            expression = source,
            mutated = mutated,
            implementation = "crates/experiment/src/quantities.rs#"
               .. rel.result,
            unit = spec.unit,
            kind = spec.kind,
            domain = assert(domains[spec.domain]),
            domain_key = spec.domain,
            reference = spec.oracle,
            absolute = assert(tonumber(spec.absolute)),
            relative = assert(tonumber(spec.relative)),
            status = "not_run",
         }
      end
   end
   assert(
      inventory.count(relations) == inventory.count(contracts),
      "Catalog inventory mismatch"
   )
   return contracts, integrals
end

function M.check_catalog(key, c, samples, headers)
   assert(headers[c.result] == c.unit, "Wrong unit " .. key)
   assert(
      c.absolute >= 0
         and c.relative >= 0
         and c.absolute < math.huge
         and c.relative < math.huge,
      "Invalid tolerance"
   )
   local sides = equations.sides(c.expression)
   for _, side in ipairs(sides) do
      equations.check_dimensions(side, key, headers, c.unit)
   end
   local faulty, oracle =
      equations.sides(c.mutated), equations.parse(c.reference)
   c.samples, c.outside_domain, c.max_abs_error, c.mutant_status =
      0, 0, 0, "survived"
   for _, r in ipairs(samples) do
      local where = r.series .. " step " .. r.step
      local mode, actual = applicability(c.domain_key, r), r[c.result]
      if mode == "available" then
         assert(actual ~= nil, "Missing reading " .. key .. " at " .. where)
         local ref = equations.value(oracle, r)
         local budget = c.absolute + c.relative * math.abs(ref)
         for _, v in ipairs({
            actual,
            equations.value(sides[1], r),
            equations.value(sides[2], r),
         }) do
            local delta = math.abs(v - ref)
            assert(
               delta < math.huge and delta <= budget,
               ("%s at %s: error %g > %g %s"):format(
                  key,
                  where,
                  delta,
                  budget,
                  c.unit
               )
            )
            c.max_abs_error = math.max(delta, c.max_abs_error)
         end
         c.samples = c.samples + 1
         if c.mutant_status == "survived" then
            for _, side in ipairs(faulty) do
               local value = equations.value(side, r)
               if not (math.abs(value - ref) <= budget) then
                  c.mutant_status, c.mutant_witness = "detected", where
                  break
               end
            end
         end
      elseif mode ~= "skip" then
         assert(
            actual == (mode == "zero" and 0 or nil),
            key .. " at " .. where .. ": expected " .. mode
         )
         c.outside_domain = c.outside_domain + 1
      end
   end
   assert(
      c.samples > 0 and c.mutant_status == "detected",
      key .. ": empty test or surviving mutant"
   )
   local partial = {
      fuel_ratio = true,
      lap = true,
      heat_engine_lap = true,
      reservoirs = true,
      water = true,
      water_zero = true,
      cos_ratio = true,
      sin_ratio = true,
   }
   assert(
      not partial[c.domain_key] or c.outside_domain > 0,
      key .. ": untested boundary"
   )
   c.status = "tested"
end

local function internal_tests(rows, report, passed)
   local ids, registered = {}, {}
   for _, row in ipairs(rows) do
      local path, symbol = row.implementation:match("^(.+)#([%w_]+)$")
      assert(
         not ids[row.id]
            and sys.SYSTEM_read(path):match("%f[%w_]fn%s+" .. symbol .. "%s*%("),
         "Invalid binding " .. row.id
      )
      ids[row.id], registered[row.implementation] = true, true
      local linked = row.test:match("^catalog:(.+)$")
      if linked then
         row.status = assert(report.catalog[linked]).status
      elseif row.test == "cooling_reference" then
         row.status = report.cooling_reference.status
      elseif passed[row.test] then
         row.status = "tested"
      elseif row.test == "-" and report.exact_real[row.proof] then
         row.status = "proved"
      else
         error("Missing passing test " .. row.test .. " for " .. row.id)
      end
   end
   local wrappers = {
      dynamics = { derivative = true, rates_at = true },
      integrator = { advance = true, advance_observing = true },
      kinematics = { elastic_force = true },
   }
   for _, mod in ipairs({
      "gas",
      "combustion",
      "thermal_network",
      "dynamics",
      "mechanism",
      "integrator",
      "energy",
      "kinematics",
   }) do
      local path = "crates/engine/src/" .. mod .. ".rs"
      for line in sys.SYSTEM_read(path):gmatch("[^\n]+") do
         local symbol = line
            :gsub("^%s*pub%b()%s+", "")
            :gsub("^%s*pub%s+", "")
            :match("^%s*fn%s+([%w_]+)%s*%(")
         if symbol then
            assert(
               registered[path .. "#" .. symbol]
                  or (wrappers[mod] or {})[symbol],
               "Missing contract " .. path .. "#" .. symbol
            )
         end
      end
   end
   return ids
end

function M.formal()
   return formal.verify(inventory.proofs(inventory.read("internal")))
end
local function run(report)
   local head, _, status = sys.SYSTEM_spawn(
      { "git", "rev-parse", "--verify", "HEAD" },
      { allow_failure = true }
   )
   report.commit = status == 0 and head:match("%x+") or json.null
   assert(
      not os.getenv("GITHUB_SHA") or report.commit == os.getenv("GITHUB_SHA"),
      "Checkout differs from Actions revision"
   )
   local inputs = {
      catalog_path,
      formal.source,
      "Cargo.toml",
      "Cargo.lock",
      "rust-toolchain.toml",
   }
   for _, tree in ipairs({
      "tests/verification/contracts",
      "crates/engine",
      "crates/experiment",
   }) do
      for _, p in ipairs(sys.SYSTEM_files(tree)) do
         if
            ({ lua = true, rs = true, tsv = true, toml = true })[p:match(
               "%.([%w]+)$"
            )]
         then
            inputs[#inputs + 1] = p
         end
      end
   end
   report.input_sha256 = {}
   for _, p in ipairs(inputs) do
      report.input_sha256[p] = sys.SYSTEM_sha(p)
   end
   report.internal = inventory.read("internal")
   for _, row in ipairs(report.internal) do
      row.status = "not_run"
   end
   report.rustc = sys.SYSTEM_spawn({ "rustc", "-V" }):match("[^\n]+")
   report.z3 = sys.SYSTEM_spawn({ "z3", "-version" }):match("[^\n]+")
   report.exact_real = formal.verify(inventory.proofs(report.internal))
   local contracts, integrals = M.catalog()
   report.catalog, report.catalog_sha256 =
      contracts, sys.SYSTEM_sha(catalog_path)
   report.trace_command = {
      "cargo",
      "run",
      "--locked",
      "--release",
      "-p",
      "stirling-experiment",
      "--example",
      "contract_samples",
   }
   local trace = sys.SYSTEM_spawn(report.trace_command)
   local units, samples = traces.read(trace, integrals)
   report.trace_sha256 = sys.SYSTEM_spawn({ "sha256sum" }, { input = trace })
      :match("^%x+")
   report.step_s, report.solver_timeout_s, report.rust_mutant_timeout_s, report.trace_steps =
      "1/2400", 15, 180, traces.horizons
   local errors = {}
   for key, c in pairs(contracts) do
      local ok, err = pcall(M.check_catalog, key, c, samples, units)
      if not ok then
         c.status, c.error = "failed", tostring(err)
         errors[#errors + 1] = key .. ": " .. c.error
      end
   end
   report.cooling_reference = cooling(samples)
   local log = sys.SYSTEM_spawn({
      "cargo",
      "test",
      "--locked",
      "--release",
      "--lib",
      "-p",
      "stirling-engine",
      "-p",
      "stirling-experiment",
      "--",
      "--format",
      "pretty",
   })
   local passed = {}
   for name in ("\n" .. log):gmatch("\ntest ([%w_:]+) %.%.%. ok%f[%s]") do
      passed[name] = true
   end
   local ids = internal_tests(report.internal, report, passed)
   for key in pairs(contracts) do
      ids[key] = true
   end
   report.rust_mutants = mutants(inventory.read("mutants"), passed, ids)
   for key, m in pairs(report.rust_mutants) do
      if m.status ~= "detected" then
         errors[#errors + 1] = key .. ": " .. m.status
      end
   end
   assert(#errors == 0, table.concat(errors, "\n"))
end

function M.audit()
   local report = {
      status = "incomplete",
      experimental_validation = "not_run",
      run_id = os.getenv("GITHUB_RUN_ID") or json.null,
      run_attempt = os.getenv("GITHUB_RUN_ATTEMPT") or json.null,
      platform = sys.uv.os_uname().machine,
      lua = _VERSION,
   }
   sys.SYSTEM_mkdir(dir)
   local function save()
      local fd, path = assert(sys.uv.fs_mkstemp(dir .. "/contracts-XXXXXX"))
      assert(sys.uv.fs_close(fd))
      sys.SYSTEM_write(path, json.JSON_encode(report) .. "\n")
      assert(sys.uv.fs_rename(path, dir .. "/contracts.json"))
   end
   save()
   local ok, err = pcall(run, report)
   report.status = ok and "passed" or "failed"
   if not ok then
      report.error = tostring(err)
   end
   save()
   assert(ok, err)
   print(
      ("%d catalog relations, %d internal contracts, %d proofs and %d Rust mutants."):format(
         inventory.count(report.catalog),
         #report.internal,
         inventory.count(report.exact_real),
         inventory.count(report.rust_mutants)
      )
   )
   return report
end
return M
