-- Every revealed plot says which of its six edges is a cliff, in the bits the
-- river mask uses, and says nothing where it has none.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(arg[1] or (here .. "/CivvisControlAgent.lua"), "r"))
local source = file:read("*a"); file:close()
local code = assert(source:match("(local RIVER_W, RIVER_NW, RIVER_NE = .-\nend)\n"))

local WEST, NORTHWEST, NORTHEAST = 1, 2, 3
local around = {}
local env = setmetatable({
	try = function(f, fallback)
		local ok, value = pcall(f)
		if ok and value ~= nil then return value end
		return fallback
	end,
	DirectionTypes = { DIRECTION_WEST = WEST, DIRECTION_NORTHWEST = NORTHWEST, DIRECTION_NORTHEAST = NORTHEAST },
	Map = { GetAdjacentPlot = function(_, _, direction) return around[direction] end },
}, { __index = _G })
local chunk = assert(loadstring(code .. "\nreturn riverMask")); setfenv(chunk, env)
local mask = chunk()

-- A plot answers only for the flags it is given; with `none` the host has no
-- cliff calls at all.
local function plot(flags, none)
	local p = { GetX = function() return 5 end, GetY = function() return 6 end }
	for _, side in ipairs({ "W", "NW", "NE" }) do
		p["Is" .. side .. "OfRiver"] = function() return flags["River" .. side] == true end
		if not none then
			p["Is" .. side .. "OfCliff"] = function() return flags["Cliff" .. side] == true end
		end
	end
	return p
end

assert(mask(plot({ CliffW = true })) == 0, "a cliff is no river")
assert(mask(plot({ RiverW = true }), "Cliff") == 0, "and a river no cliff")
assert(mask(plot({ RiverW = true, RiverNE = true })) == 5, "rivers read as before")
assert(mask(plot({ CliffW = true }), "Cliff") == 1, "water to the east")
assert(mask(plot({ CliffNW = true }), "Cliff") == 2, "water to the south-east")
assert(mask(plot({ CliffNE = true }), "Cliff") == 4, "water to the south-west")
around = { [WEST] = plot({ CliffW = true }), [NORTHWEST] = plot({ CliffNW = true }), [NORTHEAST] = plot({ CliffNE = true }) }
assert(mask(plot({}), "Cliff") == 56, "the other three edges are the neighbours' flags")
around = {}
assert(mask(plot({}, true), "Cliff") == 0, "a host without the call reports none")
assert(source:find('cf = (function()\n\t\t\t\t\t\t\tlocal mask = riverMask(plot, "Cliff");\n\t\t\t\t\t\t\tif mask ~= 0 then return mask; end', 1, true),
	"every plot record carries it, and only where there is one")
print("cliff export: all checks passed")
