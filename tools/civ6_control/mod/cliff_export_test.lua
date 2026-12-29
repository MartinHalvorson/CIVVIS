-- Every revealed plot says which of its six edges is a cliff, in the bits the
-- river mask uses, and says nothing where it has none.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(arg[1] or (here .. "/CivvisControlAgent.lua"), "r"))
local source = file:read("*a"); file:close()
local code = assert(source:match("(local RIVER_W, RIVER_NW, RIVER_NE = .-\nend)\n"))

local WEST, NORTHWEST, NORTHEAST = 1, 2, 3
local around, reads = {}, {}
local env = setmetatable({
	DirectionTypes = { DIRECTION_WEST = WEST, DIRECTION_NORTHWEST = NORTHWEST, DIRECTION_NORTHEAST = NORTHEAST },
	Map = { GetAdjacentPlot = function(x, y, direction)
		assert(x == 5 and y == 6)
		reads[direction] = (reads[direction] or 0) + 1
		if around[direction] == false then error("edge of map") end
		return around[direction]
	end },
}, { __index = _G })
local chunk = assert(loadstring(code .. "\nreturn riverMask")); setfenv(chunk, env)
local mask = chunk()

local function flag(bits, value)
	return function() return bits % (2 * value) >= value end
end

-- Test every pair of masks. Each neighbour may only be asked about the edge
-- shared with this revealed plot. The exporter already has its coordinates.
local sides = { "W", "NW", "NE" }
for river = 0, 63 do
	for cliff = 0, 63 do
		local plot, other = {}, false
		reads = {}
		for i, side in ipairs(sides) do
			local neighbour = setmetatable({}, { __index = function() other = true end })
			around[i] = neighbour
			local r, c = "Is" .. side .. "OfRiver", "Is" .. side .. "OfCliff"
			plot[r], plot[c] = flag(river, 2^(i-1)), flag(cliff, 2^(i-1))
			neighbour[r], neighbour[c] = flag(river, 2^(i+2)), flag(cliff, 2^(i+2))
		end
		local rv, cf = mask(plot, 5, 6)
		assert(rv == river and cf == (cliff ~= 0 and cliff or nil))
		assert(reads[WEST] == 1 and reads[NORTHWEST] == 1 and reads[NORTHEAST] == 1)
		assert(not other, "read a different edge of a neighbouring plot")
	end
end

-- A failed lookup, method or adjacent plot must not hide any other edge.
local function yes() return true end
local function missing() error("unavailable") end
around = { [WEST] = false, [NORTHEAST] = { IsNEOfRiver = missing, IsNEOfCliff = yes } }
local rv, cf = mask(setmetatable({ IsWOfRiver = yes, IsNWOfCliff = yes }, { __index = missing }), 5, 6)
assert(rv == 1 and cf == 34)
around = {}
rv, cf = mask({ IsNEOfRiver = yes }, 5, 6)
assert(rv == 4 and cf == nil, "a host without cliff calls reports none")
assert(source:find("local rivers, cliffs = riverMask(plot, x, y);", 1, true)
	and source:find("rv = rivers, cf = cliffs,", 1, true), "write both masks to the tile")
print("cliff export: all checks passed")
