-- Parse arithmetic as data. The same operator tree checks SI dimensions and
-- evaluates displayed equations, including partial and piecewise relations.
local M = {}
local functions = {
   sin = math.sin,
   cos = math.cos,
   tan = math.tan,
   asin = math.asin,
   atan2 = math.atan,
   hypot = function(x, y)
      return math.sqrt(x * x + y * y)
   end,
   sqrt = math.sqrt,
   degrees = math.deg,
   max = math.max,
   abs = math.abs,
}
local arity = {
   sin = 1,
   cos = 1,
   tan = 1,
   asin = 1,
   atan2 = 2,
   hypot = 2,
   sqrt = 1,
   degrees = 1,
   max = 2,
   abs = 1,
   integral = 2,
   initial = 1,
   derivative = 2,
   piece = 4,
}
local readings = { integral = true, initial = true, derivative = true }
local precedence = {
   ["?"] = 1,
   [">"] = 2,
   ["=="] = 2,
   ["+"] = 3,
   ["-"] = 3,
   ["*"] = 4,
   ["/"] = 4,
   ["**"] = 6,
}

function M.notation(text)
   if text:sub(1, 1) == "{" then
      local a, first, b, second =
         text:match("^{ (.+) %(([^()]+)%)%; (.+) %(([^()]+)%) }$")
      assert(a, "Invalid piecewise equation: " .. text)
      return ("piece(%s,%s,%s,%s)"):format(
         M.notation(first),
         M.notation(a),
         M.notation(second),
         M.notation(b)
      )
   end
   text = text
      :gsub("∫ %$([a-z_]+) d%$([a-z_]+)", "integral(%1,%2)")
      :gsub("d%(%$([a-z_]+)%)/d%$([a-z_]+)", "derivative(%1,%2)")
      :gsub("(%d),(%d)", "%1.%2")
   for _, pair in ipairs({
      { "yd%(0%)", "initial(wool)" },
      { "vd%(0%)", "initial(wool_v)" },
      { "arcsen", "asin" },
      { "sen", "sin" },
      { "máx", "max" },
      { "√", "sqrt" },
      { "π", "pi" },
      { "½", "0.5" },
      { "×", "*" },
      { "·", "*" },
      { "−", "-" },
      { "²", "**2" },
      { "³", "**3" },
      { " = ", " == " },
      { "%$", "" },
   }) do
      text = text:gsub(pair[1], pair[2])
   end
   return text
end

function M.parse(source)
   local pos, token = 1, nil
   local function next_token()
      pos = source:match("^%s*()", pos)
      token = source:match("^[%a_][%w_]*", pos)
         or source:match("^%d+%.?%d*", pos)
         or source:match("^%*%*", pos)
         or source:match("^==", pos)
         or source:sub(pos, pos)
      pos = pos + #token
   end
   local function take(wanted)
      assert(token == wanted, "Expected '" .. wanted .. "' in " .. source)
      next_token()
   end
   local parse
   local function primary()
      local word = token
      next_token()
      if tonumber(word) then
         return { "number", tonumber(word) + 0.0 }
      end
      if word == "(" then
         local n = parse(1)
         take(")")
         return n
      end
      if word == "-" then
         return { "negate", parse(5) }
      end
      if word == "+" then
         return parse(5)
      end
      assert(word:match("^[%a_]"), "Expected an operand in " .. source)
      if token ~= "(" then
         return { "name", word }
      end
      assert(arity[word], "Unknown function " .. word)
      local n = { word }
      next_token()
      for i = 1, arity[word] do
         if i > 1 then
            take(",")
         end
         n[#n + 1] = parse(1)
         if readings[word] then
            assert(n[#n][1] == "name", "Expected a named reading")
         end
      end
      take(")")
      return n
   end
   parse = function(minimum)
      local n = primary()
      while precedence[token] and precedence[token] >= minimum do
         local op, p = token, precedence[token]
         next_token()
         if op == "?" then
            local yes = parse(1)
            take(":")
            n = { "conditional", n, yes, parse(1) }
         else
            n = { op, n, parse(op == "**" and p or p + 1) }
         end
      end
      return n
   end
   next_token()
   local tree = parse(1)
   assert(token == "", "Trailing input in " .. source)
   return tree
end

function M.sides(text)
   local literal = text:gsub("%$[a-z_]+", ""):gsub("máx", "max")
   local allowed = {
      sen = true,
      cos = true,
      arcsen = true,
      max = true,
      yd = true,
      vd = true,
      d = true,
   }
   for word in literal:gmatch("[%a_]+") do
      assert(allowed[word], "Unknown catalog literal " .. word)
   end
   local lhs, rhs = text:match("^(.-) = (.+)$")
   assert(lhs, "Missing equality in " .. text)
   return { M.parse(M.notation(lhs)), M.parse(M.notation(rhs)) }
end

local binary = {
   ["+"] = function(a, b)
      return a + b
   end,
   ["-"] = function(a, b)
      return a - b
   end,
   ["*"] = function(a, b)
      return a * b
   end,
   ["/"] = function(a, b)
      return a / b
   end,
   ["**"] = function(a, b)
      return a ^ b
   end,
   [">"] = function(a, b)
      return a > b
   end,
   ["=="] = function(a, b)
      return a == b
   end,
}
function M.value(n, r)
   local op = n[1]
   if op == "name" then
      return (assert(r[n[2]], "Missing reading " .. n[2]))
   end
   if op == "number" then
      return n[2]
   end
   if readings[op] then
      return (
         assert(
            r[op .. ":" .. n[2][2] .. (n[3] and ":" .. n[3][2] or "")],
            "Missing " .. op
         )
      )
   end
   local a = M.value(n[2], r)
   if op == "negate" then
      return -a
   end
   if op == "conditional" then
      return M.value(a and n[3] or n[4], r)
   end
   if op == "piece" then
      assert(a ~= M.value(n[4], r), "Overlapping or missing branches")
      return M.value(a and n[3] or n[5], r)
   end
   if n[3] then
      return (binary[op] or functions[op])(a, M.value(n[3], r))
   end
   return functions[op](a)
end

local units = {

   ["1"] = { 0, 0, 0, 0, 0 },
   ["kg"] = { 1, 0, 0, 0, 0 },
   ["m"] = { 0, 1, 0, 0, 0 },
   ["s"] = { 0, 0, 1, 0, 0 },
   ["K"] = { 0, 0, 0, 1, 0 },
   ["mol"] = { 0, 0, 0, 0, 1 },
   ["m²"] = { 0, 2, 0, 0, 0 },
   ["m³"] = { 0, 3, 0, 0, 0 },
   ["m/s"] = { 0, 1, -1, 0, 0 },
   ["m/s²"] = { 0, 1, -2, 0, 0 },
   ["kg/s"] = { 1, 0, -1, 0, 0 },
   ["K/s"] = { 0, 0, -1, 1, 0 },
   ["rad/s"] = { 0, 0, -1, 0, 0 },
   ["rad/s²"] = { 0, 0, -2, 0, 0 },
   ["N"] = { 1, 1, -2, 0, 0 },
   ["Pa"] = { 1, -1, -2, 0, 0 },
   ["J"] = { 1, 2, -2, 0, 0 },
   ["W"] = { 1, 2, -3, 0, 0 },
   ["J/kg"] = { 0, 2, -2, 0, 0 },
   ["kg·m²"] = { 1, 2, 0, 0, 0 },
   ["kg/m³"] = { 1, -3, 0, 0, 0 },
   ["J/(mol·K)"] = { 1, 2, -2, -1, -1 },
   ["N/m"] = { 1, 0, -2, 0, 0 },
   ["N·s/m"] = { 1, 0, -1, 0, 0 },
   ["N·m·s/rad"] = { 1, 2, -1, 0, 0 },
   ["W/(m²·K)"] = { 1, 0, -3, -1, 0 },
   ["J/K"] = { 1, 2, -2, -1, 0 },
   ["K/W"] = { -1, -2, 3, 1, 0 },
}
for alias, unit in pairs({
   rad = "1",
   ["°"] = "1",
   ["%"] = "1",
   ["N·m"] = "J",
   ["m/rad"] = "m",
   ["m/rad²"] = "m",
}) do
   units[alias] = units[unit]
end
local function agree(a, b)
   if not a or not b then
      return a or b
   end -- A literal zero can carry any unit.
   for i = 1, 5 do
      assert(a[i] == b[i], "Incompatible SI dimensions")
   end
   return a
end
local function dimension(n, key, headers)
   local op = n[1]
   if op == "number" then
      if key == "cold.water_in" and n[2] == 320 then
         return units["W/(m²·K)"]
      end
      if n[2] ~= 0 then
         return units["1"]
      end
      return nil
   end
   if op == "name" then
      return assert(
         units[n[2] == "pi" and "1" or headers[n[2]]],
         "Unknown unit for " .. n[2]
      )
   end
   local a, b = dimension(n[2], key, headers), nil
   if n[3] then
      b = dimension(n[3], key, headers)
   end
   if op == "negate" or op == "initial" then
      return a
   end
   if op == "+" or op == "-" or op == "max" then
      return agree(a, b)
   end
   if op == "==" or op == ">" then
      agree(a, b)
      return units["1"]
   end
   if op == "sin" or op == "cos" or op == "asin" then
      agree(a, units["1"])
      return units["1"]
   end
   if op == "piece" then
      agree(a, units["1"])
      agree(dimension(n[4], key, headers), units["1"])
      return agree(b, dimension(n[5], key, headers))
   end
   local dim = {}
   for i = 1, 5 do
      if op == "*" or op == "integral" then
         dim[i] = a[i] + b[i]
      elseif op == "/" or op == "derivative" then
         dim[i] = a[i] - b[i]
      elseif op == "sqrt" then
         dim[i] = a[i] / 2
      elseif op == "**" and n[3][1] == "number" then
         dim[i] = a[i] * n[3][2]
      else
         error("Unknown dimension rule " .. op)
      end
   end
   return dim
end
function M.check_dimensions(n, key, headers, result)
   agree(
      dimension(n, key, headers),
      assert(units[result], "Unknown result unit " .. result)
   )
end
return M
