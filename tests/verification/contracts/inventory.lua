local sys = require("scripts.lib.system")
local M = {}
function M.fields(line, sep)
   local fields = {}
   for field in (line .. sep):gmatch("([^" .. sep .. "]*)" .. sep) do
      fields[#fields + 1] = field
   end
   return fields
end
function M.read(name)
   local rows, keys = {}, nil
   for line in
      sys.SYSTEM_read("tests/verification/contracts/" .. name .. ".tsv")
         :gmatch("[^\r\n]+")
   do
      local fields = M.fields(line, "\t")
      if not keys then
         keys = fields
      else
         local row = {}
         assert(#fields == #keys, "Incomplete inventory: " .. name)
         for i, k in ipairs(keys) do
            assert(
               fields[i] ~= "" and not row[k],
               "Invalid inventory: " .. name
            )
            row[k] = fields[i]
         end
         rows[#rows + 1] = row
      end
   end
   assert(#rows > 0, "Empty inventory: " .. name)
   return rows
end
function M.count(map)
   local n = 0
   for _ in pairs(map) do
      n = n + 1
   end
   return n
end
function M.equal(a, b)
   if type(a) ~= "table" or type(b) ~= "table" then
      return a == b
   end
   if M.count(a) ~= M.count(b) then
      return false
   end
   for k, v in pairs(a) do
      if not M.equal(v, b[k]) then
         return false
      end
   end
   return true
end
function M.proofs(rows)
   local ids = {}
   for _, r in ipairs(rows) do
      if r.proof ~= "-" then
         ids[r.proof] = true
      end
   end
   return ids
end
return M
