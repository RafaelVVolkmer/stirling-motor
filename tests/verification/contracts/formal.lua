local sys = require("scripts.lib.system")
local inventory = require("tests.verification.contracts.inventory")
local M = { source = "tests/verification/formal/engine.smt2" }
function M.verify(required)
   local source = sys.SYSTEM_read(M.source):gsub(";[^\n]*", "")
   local forms = {}
   for start, form, after in source:gmatch("()(%b())()") do
      local prior = forms[#forms]
      assert(
         not source:sub(prior and prior.after or 1, start - 1):match("%S"),
         "Unbalanced SMT input"
      )
      forms[#forms + 1] =
         { text = form, op = form:match("^%(%s*([%w%-]+)"), after = after }
   end
   assert(
      forms[1] and not source:sub(forms[#forms].after):match("%S"),
      "Unbalanced SMT input"
   )
   local labels, expected, proofs = {}, {}, {}
   for i, form in ipairs(forms) do
      if form.op == "echo" then
         local id = assert(
            form.text:match('^%(%s*echo%s+"([%w_.]+)"%s*%)$'),
            "Invalid proof label"
         )
         assert(
            required[id] and not proofs[id] and forms[i + 1].op == "push",
            "Unexpected proof " .. id
         )
         local j = i + 2
         while forms[j] and forms[j].op == "assert" do
            j = j + 1
         end
         for offset, op in ipairs({ "check-sat", "assert", "check-sat", "pop" }) do
            assert(
               forms[j + offset - 1] and forms[j + offset - 1].op == op,
               "Invalid SMT scope " .. id
            )
         end
         labels[#labels + 1] = { id = id, position = forms[i + 1].after }
         expected[#expected + 1] = id .. "\nsat\nunsat\n"
         proofs[id] = {
            premises = "sat",
            counterexample = "unsat",
            contradictory_premises = "rejected",
         }
      end
   end
   assert(
      #labels > 0 and #labels == inventory.count(required),
      "SMT inventory mismatch"
   )
   local function solve(s)
      return (
         sys.SYSTEM_spawn(
            { "timeout", "30", "z3", "-T:15", "-in" },
            { input = s }
         )
            :gsub("\r\n", "\n")
      )
   end
   local baseline = table.concat(expected)
   assert(
      solve(source) == baseline,
      "Expected satisfiable premises and an unsatisfiable counterexample"
   )
   for i, label in ipairs(labels) do
      local pos = label.position
      local answers = solve(
         source:sub(1, pos - 1) .. "\n(assert false)\n" .. source:sub(pos)
      )
      local prior = expected[i]
      expected[i] = label.id .. "\nunsat\nunsat\n"
      assert(
         answers ~= baseline and answers == table.concat(expected),
         "Failed vacuity control " .. label.id
      )
      expected[i] = prior
   end
   return proofs
end
return M
