local sys = require("scripts.lib.system")
local uv = sys.uv
local mime = {
   html = "text/html; charset=utf-8",
   css = "text/css",
   js = "text/javascript",
   wasm = "application/wasm",
   ico = "image/x-icon",
   svg = "image/svg+xml",
   webp = "image/webp",
   woff2 = "font/woff2",
   json = "application/json",
}
local M = {}
--- Bind the static server on loopback and return its address.
-- @param port number Loopback TCP port.
-- @return userdata, string Listening server and local URL.
function M.SERVE_start(port, fixtures)
   local site = assert(
      uv.fs_realpath("release/dist"),
      "Build release/dist before serving"
   )
   local prefix = site .. string.sub(package.config, 1, 1)
   local server = uv.new_tcp()
   assert(server:bind("127.0.0.1", port))
   assert(server:listen(64, function(err)
      assert(not err, err)
      local client = uv.new_tcp()
      assert(server:accept(client))
      local header = ""
      client:read_start(function(read_error, chunk)
         if read_error or not chunk then
            client:close()
            return
         end
         header = header .. chunk
         if #header < 16384 and not header:find("\r\n\r\n", 1, true) then
            return
         end
         client:read_stop()
         local method, path = header:match("^(%u+) ([^ ?#]+)")
         local status, body, kind = "404 Not Found", "", "text/plain"
         if method == "GET" or method == "HEAD" then
            path = path:gsub("%%(%x%x)", function(x)
               return string.char(tonumber(x, 16))
            end)
            if path == "/" then
               path = "/index.html"
            end
            local invalid = path:find("%z")
               or path:find("\\", 1, true)
               or path:find(":", 1, true)
            local full = not invalid and uv.fs_realpath(site .. path)
            if fixtures and fixtures[path] == false then
               status = "503 Service Unavailable"
            elseif fixtures and fixtures[path] then
               status, body, kind =
                  "200 OK",
                  fixtures[path],
                  mime[path:match("%.([%w]+)$")] or "application/octet-stream"
            elseif
               full
               and full:sub(1, #prefix) == prefix
               and uv.fs_stat(full).type == "file"
            then
               status, body, kind =
                  "200 OK",
                  sys.SYSTEM_read(full),
                  mime[path:match("%.([%w]+)$")] or "application/octet-stream"
            end
         else
            status = "405 Method Not Allowed"
         end
         client:write(
            ("HTTP/1.1 %s\r\nContent-Type: %s\r\nContent-Length: %d\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n"):format(
               status,
               kind,
               #body
            ) .. (method == "HEAD" and "" or body),
            function()
               client:close()
            end
         )
      end)
   end))
   return server, "http://127.0.0.1:" .. server:getsockname().port .. "/"
end
--- Run the configured task to completion.
-- @param port number Loopback TCP port.
function M.SERVE_run(port)
   local server, url = M.SERVE_start(port)
   print("Serving Motor de Stirling at " .. url)
   io.flush()
   uv.run()
   server:close()
end
return M

-- EOF
