-- Use libuv argument vectors so paths work on both Windows and Unix.
local uv = require("luv")
local M = { uv = uv }
--- Read the complete binary file.
-- @param path string File or directory path.
-- @return string File bytes.
function M.SYSTEM_read(path)
   local f <close> = assert(io.open(path, "rb"))
   return assert(f:read("a"))
end
--- Replace the binary contents and check close errors.
-- @param path string File or directory path.
-- @param data string File contents.
function M.SYSTEM_write(path, data)
   local f = assert(io.open(path, "wb"))
   assert(f:write(data))
   assert(f:close())
end
--- Create a directory and its missing parents.
-- @param path string File or directory path.
function M.SYSTEM_mkdir(path)
   if uv.fs_stat(path) then
      return
   end
   local parent = path:match("^(.*)/[^/]+$")
   if parent and parent ~= "" then
      M.SYSTEM_mkdir(parent)
   end
   assert(uv.fs_mkdir(path, 493))
end
--- Allocate an empty workspace for one build or validation operation.
-- @param name string Task name used as the directory prefix.
function M.SYSTEM_scratch(name)
   M.SYSTEM_mkdir("temp/build")
   return assert(uv.fs_mkdtemp("temp/build/" .. name .. "-XXXXXX"))
end

--- Remove generated files recursively without following symbolic links.
-- @param path string Known generated file or directory.
function M.SYSTEM_remove(path)
   local stat, message, code = uv.fs_lstat(path)
   if code == "ENOENT" then
      return
   end
   assert(stat, message)
   if stat.type == "directory" then
      local entries = assert(uv.fs_scandir(path))
      while true do
         local child = uv.fs_scandir_next(entries)
         if not child then
            break
         end
         M.SYSTEM_remove(path .. "/" .. child)
      end
      assert(uv.fs_rmdir(path))
   else
      assert(uv.fs_unlink(path))
   end
end

--- Enumerate maintained files in deterministic path order.
-- @param dir string Root of the maintained file tree.
-- @return table Sorted relative paths.
function M.SYSTEM_files(dir)
   local files = {}
   --- Traverse the maintained directory tree.
   local function system_walk(root)
      local req = assert(uv.fs_scandir(root))
      while true do
         local name, kind = uv.fs_scandir_next(req)
         if not name then
            break
         end
         local path = root .. "/" .. name
         if
            kind == "directory"
            and name ~= "__pycache__"
            and name ~= "target"
            and name ~= ".git"
            and name ~= "corpus"
            and name ~= "artifacts"
         then
            system_walk(path)
         elseif
            kind == "file" and not name:find("Zone.Identifier", 1, true)
         then
            files[#files + 1] = path
         end
      end
   end
   system_walk(dir)
   table.sort(files)
   return files
end
--- Run an argument vector and collect both streams until the child exits.
-- @param argv table Ordered executable and arguments.
-- @param options table Optional process I/O settings.
-- @return string, string, integer Standard output, diagnostics and exit status.
function M.SYSTEM_spawn(argv, options)
   options = options or {}
   local output, errors = {}, {}
   local stdout = options.stdout_path
         and assert(uv.fs_open(options.stdout_path, "w", 420))
      or uv.new_pipe(false)
   local stderr = uv.new_pipe(false)
   local status, handle
   local input = options.input and uv.new_pipe(false) or nil
   local args = { table.unpack(argv, 2) }
   local reason
   handle, reason = uv.spawn(
      argv[1],
      { args = args, stdio = { input, stdout, stderr }, cwd = options.cwd },
      function(code, signal)
         status = signal == 0 and code or 128 + signal
         handle:close()
      end
   )
   assert(handle, argv[1] .. ": " .. tostring(reason))
   --- Drain a child stream and optionally echo its chunks.
   local function system_collect(pipe, chunks, stream)
      pipe:read_start(function(err, data)
         assert(not err, err)
         if data then
            chunks[#chunks + 1] = data
            if options.echo then
               stream:write(data)
            end
         else
            pipe:close()
         end
      end)
   end
   if options.stdout_path then
      assert(uv.fs_close(stdout))
   else
      system_collect(stdout, output, io.stdout)
   end
   system_collect(stderr, errors, io.stderr)
   if input then
      input:write(options.input)
      input:shutdown(function()
         input:close()
      end)
   end
   while
      not status
      or (not options.stdout_path and not stdout:is_closing())
      or not stderr:is_closing()
   do
      uv.run("once")
   end
   local out = options.stdout_path and M.SYSTEM_read(options.stdout_path)
      or table.concat(output)
   local diag = table.concat(errors)
   if status ~= 0 and not options.allow_failure then
      error(
         table.concat(argv, " ")
            .. " exited "
            .. status
            .. "\n"
            .. diag
            .. "\n"
            .. out,
         0
      )
   end
   return out, diag, status
end
--- Compute the SHA-256 digest of a file.
-- @param path string File or directory path.
-- @return string Lowercase SHA-256 digest.
function M.SYSTEM_sha(path)
   return assert(M.SYSTEM_spawn({ "sha256sum", path }):match("^([%x]+)"))
end
--- Run the configured task to completion.
-- @param ... string Executable followed by its arguments.
function M.SYSTEM_run(...)
   M.SYSTEM_spawn({ ... }, { echo = true })
end
--- Capture a successful process result in the validation directory.
-- @param name string Attribute or evidence name.
-- @param command table Executable and argument vector.
-- @param diagnostics boolean Include the diagnostic stream in the evidence.
function M.SYSTEM_evidence(name, command, diagnostics)
   local dir = "temp/reports/validation"
   M.SYSTEM_mkdir(dir)
   local out, err = M.SYSTEM_spawn(command)
   M.SYSTEM_write(dir .. "/" .. name, (diagnostics and err or "") .. out)
end
return M

-- EOF
