-- Decimal arithmetic for the independent cooling oracle. A signed mantissa is
-- stored in little-endian base 10^7 and scaled by base^exponent. Nine limbs
-- retain at least 57 significant digits, including guard digits for the 50
-- digits used by the reference. Products and carries fit in Lua 5.4 integers.
local D = {}
local mt = {}
local base, limbs = 10000000, 9

local function finish(a, sign, exponent)
   while #a > 0 and a[#a] == 0 do
      a[#a] = nil
   end
   local skip = math.max(0, #a - limbs)
   while skip < #a and a[skip + 1] == 0 do
      skip = skip + 1
   end
   if skip > 0 then
      local trimmed = {}
      table.move(a, skip + 1, #a, 1, trimmed)
      a, exponent = trimmed, exponent + skip
   end
   a.sign, a.exponent = #a == 0 and 0 or sign, exponent
   return setmetatable(a, mt)
end

local function parse(text)
   local mantissa, power = text:match("^([%+%-]?[%d%.]+)[eE]([%+%-]?%d+)$")
   mantissa = mantissa or text
   local sign, whole, fraction = mantissa:match("^([%+%-]?)(%d+)%.?(%d*)$")
   assert(whole, "Invalid decimal: " .. text)
   local exponent = (tonumber(power) or 0) - #fraction
   local digits = whole .. fraction .. string.rep("0", exponent % 7)
   local a = {}
   for high = #digits, 1, -7 do
      a[#a + 1] = tonumber(digits:sub(math.max(1, high - 6), high))
   end
   return finish(a, sign == "-" and -1 or 1, exponent // 7)
end

local constants = {}
function D.from(x)
   if type(x) == "table" then
      return x
   end
   if type(x) == "number" and math.type(x) == "float" then
      return parse(("%.17g"):format(x))
   end
   if not constants[x] then
      constants[x] = parse(tostring(x))
   end
   return constants[x]
end

function D.number(a)
   if a.sign == 0 then
      return 0
   end
   local digits = { tostring(a[#a]) }
   for i = #a - 1, 1, -1 do
      digits[#digits + 1] = ("%07d"):format(a[i])
   end
   return a.sign * tonumber(table.concat(digits) .. "e" .. (7 * a.exponent))
end

local function magnitude(a, b)
   if #a == 0 or #b == 0 then
      return #a - #b
   end
   local ah, bh = #a + a.exponent, #b + b.exponent
   if ah ~= bh then
      return ah - bh
   end
   for i = ah, math.min(a.exponent, b.exponent) + 1, -1 do
      local delta = (a[i - a.exponent] or 0) - (b[i - b.exponent] or 0)
      if delta ~= 0 then
         return delta
      end
   end
   return 0
end

function mt.__unm(a)
   return finish(table.move(a, 1, #a, 1, {}), -a.sign, a.exponent)
end

function mt.__add(a, b)
   a, b = D.from(a), D.from(b)
   if a.sign == 0 then
      return b
   end
   if b.sign == 0 then
      return a
   end
   if magnitude(a, b) < 0 then
      a, b = b, a
   end
   local low = math.min(a.exponent, b.exponent)
   local high = #a + a.exponent
   if high - (#b + b.exponent) > limbs + 1 then
      return a
   end
   local out, carry = {}, 0
   for i = low + 1, high do
      local v = (a[i - a.exponent] or 0)
         + a.sign * b.sign * (b[i - b.exponent] or 0)
         + carry
      out[#out + 1], carry = v % base, v // base
   end
   out[#out + 1] = carry
   return finish(out, a.sign, low)
end

function mt.__sub(a, b)
   return D.from(a) + (-D.from(b))
end

function mt.__mul(a, b)
   a, b = D.from(a), D.from(b)
   local out = {}
   for i = 1, #a do
      local carry = 0
      for j = 1, #b do
         local k = i + j - 1
         local v = a[i] * b[j] + (out[k] or 0) + carry
         out[k], carry = v % base, v // base
      end
      out[i + #b] = carry
   end
   return finish(out, a.sign * b.sign, a.exponent + b.exponent)
end

-- Newton's reciprocal doubles the number of correct digits at each step.
-- The leading two limbs provide the seed; apply the scale independently.
local reciprocals = setmetatable({}, { __mode = "k" })
local function reciprocal(b)
   assert(b.sign ~= 0, "Division by zero in decimal reference")
   if reciprocals[b] then
      return reciprocals[b]
   end
   local leading = b[#b] + (b[#b - 1] or 0) / base
   local x = D.from(b.sign / leading)
   x.exponent = x.exponent - (b.exponent + #b - 1)
   for _ = 1, 3 do
      x = x + x * (1 - b * x)
   end
   reciprocals[b] = x
   return x
end

function mt.__div(a, b)
   return D.from(a) * reciprocal(D.from(b))
end

function D.sqrt(a)
   assert(a.sign >= 0)
   if a.sign == 0 then
      return a
   end
   local x = D.from(math.sqrt(D.number(a)))
   for _ = 1, 3 do
      x = (x + a / x) / 2
   end
   return x
end

return D
