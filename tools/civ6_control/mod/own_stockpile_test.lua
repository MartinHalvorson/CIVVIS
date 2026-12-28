-- Run the real per-player exporter. A field omitted after reading a foreign
-- inventory still fails. Check both sides of a change in the active seat.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a")
file:close()
local exporter = assert(source:match("(local function publicEmpireStats%(subject, suzerainCounts%).-\n\tend)"))
local make = assert((loadstring or load)("return function(pid)\n" .. exporter .. "\nreturn publicEmpireStats end"))()
local asks, reads = 0, 0
GameInfo = { WMDs = {
	WMD_NUCLEAR_DEVICE = { Index = 4 },
	WMD_THERMONUCLEAR_DEVICE = { Index = 6 },
} }
function try(f, fallback)
	local ok, value = pcall(f)
	if ok then return value end
	return fallback
end
CivvisK = { unitTotals = function() return { unit_count = 8, military_unit_count = 3 } end }
local function player(id, unavailable)
	return {
		GetID = function() return id end,
		GetWMDs = function()
			asks = asks + 1
			if unavailable then error("no inventory") end
			return { GetWeaponCount = function(_, which)
				reads = reads + 1
				if which == 4 then return id + 2 end
				if which == 6 then return id end
				error("unexpected inventory")
			end }
		end,
	}
end
local function hidden(seat, other)
	asks, reads = 0, 0
	local stats = make(seat)(player(other), { [other] = 3 })
	assert(asks == 0 and reads == 0, "queried a foreign inventory")
	assert(stats.nuclear_devices == nil and stats.thermonuclear_devices == nil, "exported a foreign inventory")
	assert(stats.suzerain_count == 3, "lost a public count")
end
for seat = 0, 1 do
	hidden(seat, 1 - seat)
	local stats = make(seat)(player(seat))
	assert(asks == 1 and reads == 2)
	assert(stats.nuclear_devices == seat + 2 and stats.thermonuclear_devices == seat)
	assert(stats.unit_count == 8)
	local missing = make(seat)(player(seat, true))
	assert(missing.nuclear_devices == -1 and missing.thermonuclear_devices == -1)
end
hidden(nil, 0)
hidden(0, -1)
print("Only the current seat reads its inventory")
