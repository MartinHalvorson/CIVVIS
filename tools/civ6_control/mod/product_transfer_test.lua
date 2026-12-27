-- Exercise the actual order handler with a Stock Exchange and a Seaport.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, { __index = function() return stub() end,
		__call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
CivvisControlConfig = {}
local product, slot = "GREATWORK_PRODUCT_SILK_3", "GREATWORKSLOT_PRODUCT"
local exchange, port = "BUILDING_STOCK_EXCHANGE", "BUILDING_SEAPORT"
local mode, usable, open, pillaged, held = 1, true, true, false, 12
GameConfiguration = { GetValue = function(key) if key == "GAMEMODE_MONOPOLIES" then return mode end end }
Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 92 end }
GameInfo = setmetatable({
	Building_GreatWorks = function()
		local rows = {
			{BuildingType = exchange, GreatWorkSlotType = slot},
			{BuildingType = port, GreatWorkSlotType = slot},
		}
		local i = 0
		return function() i = i + 1; return rows[i] end
	end,
	Buildings = { [exchange] = {Index = 31}, [port] = {Index = 67} },
	GreatWorkSlotTypes = { [5] = {GreatWorkSlotType = slot} },
	GreatWorks = { [10] = {GreatWorkObjectType = "GREATWORKOBJECT_PRODUCT", GreatWorkType = product} }
}, { __index = function() return stub() end })
local function city(id, index)
	local blds = {
		HasBuilding = function(_, i) return i == index end,
		IsPillaged = function() return pillaged end,
		GetNumGreatWorkSlots = function() return 3 end,
		GetGreatWorkSlotType = function() if usable then return 5 end end,
		GetGreatWorkInSlot = function(_, i, n)
			assert(index == i)
			if i == 31 then return n == 1 and held or -1 end
			return open and n == 2 and -1 or 45 + n
		end,
		GetGreatWorkTypeFromIndex = function(_, i) assert(i == 12); return 10 end
	}
	return { GetID = function() return id end, GetBuildings = function() return blds end }
end
local own = {[7] = city(7, 31), [57] = city(57, 67)}
local player = { GetCities = function() return { FindID = function(_, id) return own[id] end } end }
PlayerOperations = { PARAM_PLAYER_ONE = "pid", PARAM_CITY_SRC = "from", PARAM_CITY_DEST = "to",
	PARAM_BUILDING_SRC = "a", PARAM_BUILDING_DEST = "b", PARAM_GREAT_WORK_INDEX = "instance",
	PARAM_SLOT = "slot", MOVE_GREAT_WORK = 71 }
local calls, allowed = 0, false
UI = { RequestPlayerOperation = function(pid, op, p)
	assert(pid == 0 and op == 71 and p.pid == pid)
	assert(p.from == 7 and p.to == 57 and p.a == 31 and p.b == 67 and p.slot == 2 and p.instance == 12)
	calls = calls + 1
	return allowed
end }
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local function ask(to, name)
	return CivvisApplyOrder(player, 0, { kind = "move_product", subject = 7, verb = name or product,
		x = to or 57, y = 12 }, 92)
end
assert(not ask(7) and not ask(88) and not ask(57, "GREATWORK_PRODUCT_SILK_2"))
mode = 0
assert(not ask())
mode, held = true, 13
assert(not ask())
held, usable = 12, false
assert(not ask())
usable, open = true, false
assert(not ask())
open, pillaged = true, true
assert(not ask() and calls == 0)
pillaged = false
assert(not ask() and calls == 1)
allowed = true
assert(ask() and calls == 2)
assert(CivvisMuseumSwaps.lastTurn == 92 and not ask() and calls == 2)
print("Only the requested Product moves and only to an empty Product slot")
