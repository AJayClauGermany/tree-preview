local json = require("json")
local M = {}

local LIMIT = 10
VERSION = "1"

-- Adds two numbers.
function M.add(a, b)
  return a + b
end

function M:method(x)
  local function inner() end
  return x
end

local function helper(...)
  return ...
end

M.assigned = function(a)
  return a
end

local bound = function() end

M.table = {
  key = function(self) end,
}

return M
