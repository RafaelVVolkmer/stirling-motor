local sys = require("scripts.lib.system")
return function(cases, passed, ids)
   local root =
      assert(sys.uv.fs_realpath(sys.SYSTEM_scratch("physical-mutants")))
   local results = {}
   local ok, err = pcall(function()
      for _, path in ipairs({
         "Cargo.toml",
         "Cargo.lock",
         "rust-toolchain.toml",
         ".cargo",
         "crates",
         "apps",
         "tests/fixtures",
      }) do
         local stat = sys.uv.fs_stat(path)
         if stat then
            local files = stat.type == "directory" and sys.SYSTEM_files(path)
               or { path }
            for _, file in ipairs(files) do
               local dest = root .. "/" .. file
               sys.SYSTEM_mkdir(dest:match("^(.*)/"))
               assert(sys.uv.fs_copyfile(file, dest))
            end
         end
      end
      for _, case in ipairs(cases) do
         local key, test = case.id, case.test
         assert(
            ids[case.contract] and passed[test] and not results[key],
            "Invalid mutant " .. key
         )
         local file = assert(sys.uv.fs_realpath(root .. "/" .. case.file))
         assert(
            file:sub(1, #root + 1) == root .. "/",
            "Mutation escapes test copy"
         )
         local clean = sys.SYSTEM_read(file)
         local start, stop = clean:find(case.before, 1, true)
         local entry = {
            contract = case.contract,
            test = test,
            file = case.file,
            before = case.before,
            after = case.after,
            status = "unapplied",
         }
         results[key] = entry
         if start and not clean:find(case.before, stop + 1, true) then
            sys.SYSTEM_write(
               file,
               clean:sub(1, start - 1) .. case.after .. clean:sub(stop + 1)
            )
            local pkg = test:match("^tests::") and "stirling-engine"
               or "stirling-experiment"
            local out, diag, status = sys.SYSTEM_spawn({
               "timeout",
               "-k",
               "5",
               "180",
               "cargo",
               "test",
               "--locked",
               "--release",
               "-p",
               pkg,
               "--lib",
               "--",
               "--exact",
               test,
               "--format",
               "pretty",
            }, { cwd = root, allow_failure = true })
            sys.SYSTEM_write(file, clean)
            if status == 124 or status == 137 then
               entry.status = "timeout"
            elseif
               status == 0 and out:find("test " .. test .. " ... ok\n", 1, true)
            then
               entry.status = "survived"
            elseif
               status ~= 0
               and out:find("test " .. test .. " ... FAILED\n", 1, true)
               and out:find("test result: FAILED. 0 passed; 1 failed;", 1, true)
            then
               entry.status = "detected"
            elseif diag:find("error: could not compile", 1, true) then
               entry.status = "uncompilable"
            else
               entry.status = "inconclusive"
            end
            entry.diagnostic = (out .. diag)
               :sub(-3000)
               :gsub("^[\128-\191]+", "")
         end
      end
   end)
   sys.SYSTEM_remove(root)
   assert(ok, err)
   return results
end
