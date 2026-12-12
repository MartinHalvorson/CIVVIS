-- A resource discovery can repaint its icon without a PlotYieldChanged
-- event. Check the hotseat view's contribution to the Yield_Icons layer.
-- Run with lua5.1 tools/civ6_control/mod/hotseat_yield_icons_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisHotseatView.lua", "r"))
local source = file:read("*a")
file:close()

local HIDDEN, REVEALED, VISIBLE = 0, 1, 2
local horses = { Hash = 302, PrereqTech = "TECH_ANIMAL_HUSBANDRY" }
local resources = { [2] = horses, [3] = { Hash = 303 }, [4] = { Hash = 304, PrereqCivic = "CIVIC_UNLOCK" } }
local now = { seat = 0, known = true, hasTech = true, hasCivic = true, visible = VISIBLE, layer = 2,
	district = -1, amounts = { 2, 2, 0 } }
local iconCalls, clears, reads, painted = 0, 0, 0, {}
local plot = { GetIndex = function() return 71 end, GetDistrictType = function() return now.district end,
	GetYield = function(_, idx)
		reads = reads + 1
		return assert(now.amounts[idx])
	end }
local sight = {
	GetState = function(_, idx) assert(idx == 71) return now.visible end,
	GetLayerValue = function(_, layer, idx) assert(layer == 5 and idx == 71) return now.layer end,
}
local player = {
	GetResources = function() return { IsResourceVisible = function(_, h)
		assert(h == 302 or h == 304)
		return now.known
	end } end,
	GetTechs = function() return { HasTech = function(_, i) assert(i == 17) return now.hasTech end } end,
	GetCulture = function() return { HasCivic = function(_, i) assert(i == 18) return now.hasCivic end } end,
}
local handlers = {}
local function event(name)
	return { Add = function(callback) handlers[name] = callback end }
end
local env = setmetatable({
	Game = { GetLocalPlayer = function() return now.seat end },
	GameInfo = {
		Yields = function()
			local names = { "YIELD_FOOD", "YIELD_PRODUCTION", "YIELD_GOLD" }
			local index = 0
			return function()
				index = index + 1
				if names[index] then return { Index = index, YieldType = names[index] } end
			end
		end,
		Resources = resources, Technologies = { TECH_ANIMAL_HUSBANDRY = { Index = 17 } },
		Civics = { CIVIC_UNLOCK = { Index = 18 } },
		Districts = { DISTRICT_CITY_CENTER = { Index = 0 } }
	},
	RevealedState = { HIDDEN = HIDDEN, REVEALED = REVEALED, VISIBLE = VISIBLE },
	ContextPtr = { GetID = function() return "WorldViewIconsManager" end },
	ExposedMembers = { CivvisView = { seat = 0 } },
	Events = setmetatable({}, { __index = function(_, name) return event(name) end }),
	LuaEvents = { CivvisViewSeat = event("CivvisViewSeat") },
	Map = { GetPlotByIndex = function(idx) assert(idx == 71) return plot end },
	Players = { [0] = player }, VisibilityLayerTypes = { RESOURCES = 5 },
	PlayerVisibilityManager = { GetPlayerVisibility = function(pid) assert(pid == 0) return sight end },
	UILens = {
		CreateLensLayerHash = function(name) assert(name == "Yield_Icons") return 8 end,
		ClearHexes = function(id, plots)
			assert(id == 8 and #plots == 1 and plots[1] == 71)
			clears, painted = clears + 1, {}
		end,
		SetLayerHexesArea = function(id, pid, plots, variations, key)
			assert(id == 8 and pid == 0 and #plots == 1 and plots[1] == 71)
			assert(#variations <= 1)
			if variations[1] then assert(variations[1][2] == 71) end
			painted[#painted + 1] = key .. (variations[1] and "+" .. variations[1][1] or "")
		end,
	},
}, { __index = _G })
env.include = function(name)
	assert(name == "WorldViewIconsManager")
	env.Rebuild = function() end
	env.SetResourceIcon = function(instance, p, kind, state)
		assert(instance == 12 and p == plot and kind == now.layer and state ~= nil)
		iconCalls = iconCalls + 1
	end
end
local chunk = assert(loadstring(source))
setfenv(chunk, env)
chunk()
local function icon(state)
	local before = iconCalls
	env.SetResourceIcon(12, plot, now.layer, state or VISIBLE)
	assert(iconCalls == before + 1, "the original resource icon was dropped")
end
local function flush()
	if handlers.GameCoreEventPublishComplete then handlers.GameCoreEventPublishComplete() end
end

-- The resource is discovered on plains, then the same icon is reported
-- again before the engine has finished updating the plot.
now.amounts = { 1, 1, 0 }
icon()
icon()
assert(clears == 0)
now.amounts = { 2, 2, 0 }
flush()
assert(clears == 1 and table.concat(painted, " ") == "Yield_Food_2 Yield_Production_2",
	"the discovered Horses still show the old Plains yields")
flush()
assert(clears == 1, "quiet frames repaint nothing")

-- Never ask for or redraw a hidden yield. Recheck the plot when the batch
-- is applied, including a discovery that was retracted before publication.
local reading = reads
for _, name in ipairs({ "PlayerVisibilityManager", "VisibilityLayerTypes", "UILens" }) do
	local saved = env[name]
	env[name] = nil
	icon()
	flush()
	env[name] = saved
	assert(reads == reading and clears == 1, "missing " .. name)
end
for _, state in ipairs({ HIDDEN, REVEALED }) do
	icon(state)
	flush()
	icon()
	now.visible = state
	flush()
	now.visible = VISIBLE
end
for _, field in ipairs({ "known", "hasTech" }) do
	now[field] = false
	icon()
	flush()
	now[field] = true
end
now.layer = 3
icon()
flush()
now.layer = 4
now.hasCivic = false
icon()
flush()
now.layer = 2
icon()
now.layer = 3
flush()
now.layer = 2
now.district = 5
icon()
flush()
now.district = -1
assert(clears == 1 and reads == reading, "a hidden, ordinary or replaced deposit was read")

-- The observer can be the person on somebody else's turn. Only the
-- person's own turn can provide the plot yields.
now.seat = 2
icon()
flush()
assert(clears == 1 and reads == reading)
now.amounts = { 5, 3, 1 }
now.seat = 0
handlers.LocalPlayerTurnBegin()
assert(clears == 2 and table.concat(painted, " ") == "Yield_Food_5 Yield_Production_3 Yield_Gold_1")
flush()
assert(clears == 2)
now.layer, now.hasCivic, now.amounts = 4, true, { 6, 12, 0 }
icon()
flush()
assert(table.concat(painted, " ") == "Yield_Food_5+Yield_Variation_6 Yield_Production_5+Yield_Variation_Many")
assert(clears == 3)

-- No partial amount replaces the last good icons. A change of person
-- cannot carry a queued discovery into the next player's map.
now.amounts = { 1 }
icon()
flush()
assert(clears == 3)
now.amounts = { 3, 2, 0 }
local paint = env.UILens.SetLayerHexesArea
env.UILens.SetLayerHexesArea = nil
icon()
flush()
assert(clears == 3, "a missing painter must not blank the tile")
env.UILens.SetLayerHexesArea = paint
icon()
env.ExposedMembers.CivvisView.seat = 1
flush()
env.ExposedMembers.CivvisView.seat = 0
flush()
assert(clears == 3)
icon()
flush()
assert(clears == 4 and table.concat(painted, " ") == "Yield_Food_3 Yield_Production_2")
print("hotseat_yield_icons_test: ok")
