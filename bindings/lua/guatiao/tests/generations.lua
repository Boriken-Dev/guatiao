-- A host in a stock Lua over a kind that grew: given the shelf kinds after
-- they grew and as they were born, and the Rust shelf libraries of both
-- generations, it asks each handle `generations` and `has`, calls the slots
-- both know and hands each shelf a basket written here. A state knows one
-- description of a kind, so each host is a run of its own.
--
-- lua generations.lua grown|born <kinds.json> <grown library> <born library>

local guatiao = require("guatiao")
local host, kinds_file, grown_file, born_file = ...

-- What a basket written here was told by `pack`, joined.
local function pack(shelf, many)
  local told = {}
  local basket = { put = function(_, item) told[#told + 1] = item end }
  if many then
    basket.put_many = function(_, item, times) told[#told + 1] = item .. "*" .. times end
  end
  assert(shelf:pack(basket) == 6)
  return table.concat(told, ",")
end

local kinds = guatiao.kinds(kinds_file)
local registry = guatiao.registry("stock-" .. host, "1.0")
assert(registry:load_file(grown_file))
assert(registry:load_file(born_file))
local grown = registry:bind("shelf_library_pantry", kinds.shelf)
local born = registry:bind("shelf_library_born_pantry", kinds.shelf)

local twice = "apple,apple,pear,pear,fig,fig"

if host == "grown" then
  -- A host after the kind grew.
  assert(#kinds.shelf.generations == 1, "the shelf kind grew once")
  assert(grown.generations == 2 and born.generations == 1)
  assert(grown:has("capacity") and grown:capacity() == 12)
  assert(not born:has("capacity") and born:has("count"))
  local ok, err = pcall(function() return born:capacity() end)
  assert(not ok and tostring(err):find("of generation 1", 1, true), tostring(err))
  assert(pack(grown, true) == "apple*2,pear*2,fig*2")
  assert(pack(born, true) == twice)
  assert(pack(grown, false) == twice)
  print("a host after the kind grew: checked")
else
  -- A host before the kind grew: the newer library is read no further.
  assert(#kinds.shelf.generations == 0, "the shelf kind as it was born")
  assert(grown.generations == 1 and born.generations == 1)
  assert(pack(grown, false) == twice and pack(born, false) == twice)
  print("a host before the kind grew: checked")
end
