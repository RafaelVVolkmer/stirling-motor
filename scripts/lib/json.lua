-- JSON used by the validation records, asset importer and browser protocol.
local M = { null = {} }
local object = { __name = "JSON object" }
--- Preserve object semantics when encoding an empty Lua table.
-- @param t table Optional initial fields.
-- @return table Object with stable empty-table encoding.
function M.JSON_object(t)
   return setmetatable(t or {}, object)
end
local escapes = {
   ['"'] = '\\"',
   ["\\"] = "\\\\",
   ["\b"] = "\\b",
   ["\f"] = "\\f",
   ["\n"] = "\\n",
   ["\r"] = "\\r",
   ["\t"] = "\\t",
}
--- Escape a JSON string including control characters.
local function json_quote(s)
   return '"'
      .. s:gsub('[%z\1-\31\\"]', function(c)
         return escapes[c] or ("\\u%04x"):format(c:byte())
      end)
      .. '"'
end
--- Serialize finite values with stable object key order.
-- @param v any JSON-compatible value.
-- @return string Encoded JSON.
function M.JSON_encode(v)
   if v == M.null then
      return "null"
   end
   local kind = type(v)
   if kind == "string" then
      return json_quote(v)
   end
   if kind == "number" then
      assert(v == v and math.abs(v) ~= math.huge, "Non-finite JSON number")
      return tostring(v)
   end
   if kind == "boolean" then
      return tostring(v)
   end
   assert(kind == "table", "Unsupported JSON value")
   local items = {}
   if getmetatable(v) == object or type(next(v)) == "string" then
      local keys = {}
      for k in pairs(v) do
         keys[#keys + 1] = k
      end
      table.sort(keys)
      for i, k in ipairs(keys) do
         items[i] = json_quote(k) .. ":" .. M.JSON_encode(v[k])
      end
      return "{" .. table.concat(items, ",") .. "}"
   end
   for i, item in ipairs(v) do
      items[i] = M.JSON_encode(item)
   end
   return "[" .. table.concat(items, ",") .. "]"
end
local unescape = {
   ['"'] = '"',
   ["\\"] = "\\",
   ["/"] = "/",
   b = "\b",
   f = "\f",
   n = "\n",
   r = "\r",
   t = "\t",
}
--- Read exactly one JSON value and reject trailing input.
-- @param s string UTF-8 document.
-- @return any Decoded value.
function M.JSON_decode(s)
   local pos = 1
   --- Advance to the next JSON token.
   local function json_whitespace()
      pos = s:match("^%s*()", pos)
   end
   --- Decode a quoted string including Unicode surrogate pairs.
   local function json_stringValue()
      local parts = {}
      pos = pos + 1
      while true do
         local stop = assert(s:find('[\\"]', pos), "Unterminated JSON string")
         parts[#parts + 1] = s:sub(pos, stop - 1)
         pos = stop + 1
         if s:sub(stop, stop) == '"' then
            return table.concat(parts)
         end
         local c = s:sub(pos, pos)
         pos = pos + 1
         if c == "u" then
            local n = assert(tonumber(s:sub(pos, pos + 3), 16))
            pos = pos + 4
            if n >= 0xd800 and n <= 0xdbff then
               assert(s:sub(pos, pos + 1) == "\\u")
               local low = assert(tonumber(s:sub(pos + 2, pos + 5), 16))
               assert(low >= 0xdc00 and low <= 0xdfff)
               n = 0x10000 + (n - 0xd800) * 1024 + low - 0xdc00
               pos = pos + 6
            end
            parts[#parts + 1] = utf8.char(n)
         else
            parts[#parts + 1] = assert(unescape[c], "Invalid JSON escape")
         end
      end
   end
   --- Consume the next JSON value at the cursor.
   local function json_value()
      json_whitespace()
      local c = s:sub(pos, pos)
      if c == '"' then
         return json_stringValue()
      end
      if c == "[" or c == "{" then
         local map = c == "{"
         local result = map and M.JSON_object() or {}
         local close = map and "}" or "]"
         pos = pos + 1
         json_whitespace()
         if s:sub(pos, pos) ~= close then
            while true do
               local key = #result + 1
               if map then
                  json_whitespace()
                  assert(s:sub(pos, pos) == '"')
                  key = json_stringValue()
                  json_whitespace()
                  assert(s:sub(pos, pos) == ":")
                  pos = pos + 1
               end
               result[key] = json_value()
               json_whitespace()
               if s:sub(pos, pos) == close then
                  break
               end
               assert(s:sub(pos, pos) == ",", "Expected JSON separator")
               pos = pos + 1
            end
         end
         pos = pos + 1
         return result
      end
      local token, after = s:match("^([%w.eE+%-]+)()", pos)
      assert(token, "Invalid JSON value at byte " .. pos)
      pos = after
      if token == "false" then
         return false
      end
      if token == "true" then
         return true
      end
      if token == "null" then
         return M.null
      end
      return assert(tonumber(token), "Invalid JSON token " .. token)
   end
   local result = json_value()
   json_whitespace()
   assert(pos == #s + 1, "Trailing JSON data")
   return result
end
return M

-- EOF
