-- A real recruitment row, the Single Player turn handoff and a subsequent
-- improvement row. Firaxis chooses where the individual appears.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, { __index = function() return stub() end,
		__call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
local class = "GREAT_PERSON_CLASS_MERCHANT"
local upgrade = "IMPROVEMENT_CORPORATION"
local mode, owner, pillaged, improvement, resource = 1, 0, false, 7, 3
local offers, builds, recruitable, allowed = 0, 0, true, true
CivvisControlConfig, ExposedMembers = {}, {}
GameInfo = setmetatable({
	Units = { [1] = { UnitType = "UNIT_GREAT_MERCHANT" } },
	GreatPersonIndividuals = { [4] = { GreatPersonClassType = class,
		GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_ADAM_SMITH" } },
	GreatPersonClasses = { [1] = { GreatPersonClassType = class } },
	Improvements = { [7] = { ImprovementType = "IMPROVEMENT_INDUSTRY" },
		[upgrade] = { Hash = 99, ImprovementType = upgrade } },
	Resources = { [3] = { ResourceType = "RESOURCE_COCOA" },
		[6] = { ResourceType = "RESOURCE_COFFEE" } },
	UnitOperations = { UNITOPERATION_BUILD_IMPROVEMENT = { Hash = 55 } }, UnitCommands = {}
}, { __index = function() return stub() end })
GameConfiguration = { GetValue = function(key) if key == "GAMEMODE_MONOPOLIES" then return mode end end }
Game = { GetCurrentGameTurn = function() return 100 end, GetLocalPlayer = function() return 0 end,
	GetGreatPeople = function() return {
		GetTimeline = function() return {{ Individual = 4 }} end,
		CanRecruitPerson = function() return recruitable end
	} end }
Map = { GetPlot = function(x, y)
	if x == 8 and y == 5 then return {
		GetOwner = function() return owner end,
		IsImprovementPillaged = function() return pillaged end,
		GetImprovementType = function() return improvement end,
		GetResourceType = function() return resource end
	} end
end }
PlayerOperations = { PARAM_GREAT_PERSON_INDIVIDUAL_TYPE = "person", RECRUIT_GREAT_PERSON = 32 }
UI = { RequestPlayerOperation = function(pid, op, params)
	assert(pid == 0 and op == 32 and params.person == 4)
	offers = offers + 1
end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y",
	PARAM_IMPROVEMENT_TYPE = "im" }
UnitCommandTypes = {}
local x = 3
local gameplay = false
local function merchant(id)
	local props = {}
	return {
		GetUnitType = function() assert(not gameplay) return 1 end,
		GetType = function() assert(gameplay) return 1 end,
		GetOwner = function() return 0 end,
		GetX = function() return x end, GetY = function() return 5 end,
		GetID = function() return id + 100 end,
		GetProperty = function(_, k) return props[k] end,
		SetProperty = function(_, k, v) props[k] = v end,
		GetGreatPerson = function() return {
			IsGreatPerson = not gameplay and function() return true end or nil,
			GetClass = function() return 1 end,
			GetIndividual = function() return id end
		} end
	}
end
local hired, other = merchant(4), merchant(5)
local player = {
	IsTurnActive = function() return true end,
	GetUnits = function() return { Members = function() return ipairs({other, hired}) end } end
}
Players = { [0] = player }
local checks = 0
UnitManager = {
	GetUnit = function(_, id) return id == 104 and hired or other end,
	CanStartOperation = function(unit, op, _, p)
		assert(unit == hired and op == 55 and p.x == 8 and p.y == 5 and p.im == 99)
		checks = checks + 1
		return allowed
	end,
	RequestOperation = function(unit, op, p)
		assert(unit == hired and op == 55 and p.im == 99)
		builds = builds + 1
	end
}
local press
GameEvents = setmetatable({ CivvisSoloPressed = { Add = function(fn) press = fn end } },
	{ __index = function() return stub() end })
assert(loadfile(here .. "/CivvisSolo.lua"))()
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a")
f:close()
local retire = assert(loadstring(source .. "\nreturn orderGreatPerson"))()
CivvisResolveActions()
ExposedMembers.CivvisSoloOpen = { seat = 0, turn = 100, person = 1, asked = 0 }
local function claim(a, b)
	return CivvisApplyOrder(player, 0, { kind = "gp_recruit", verb = class, x = a, y = b }, 100)
end
local function build(id, turn)
	return CivvisApplyOrder(player, 0, { kind = "unit", subject = id,
		verb = "IMPROVE:" .. upgrade, x = 8, y = 5 }, turn or 101)
end
assert(claim() and offers == 1 and not CivvisCorporation.site(hired, 100))
recruitable = false
assert(not claim(8, 5) and not CivvisCorporation.site(hired, 100))
recruitable, mode = true, 0
assert(not claim(8, 5) and offers == 1)
mode = true
assert(claim(8, 5) and offers == 2)
assert(CivvisCorporation.site(hired, 100)[1] == 8 and not CivvisCorporation.site(other, 100))
assert(retire(player, hired, 104, 100, true, {}) == "moving")
assert(not build(104))
gameplay = true
press(0)
gameplay = false
ExposedMembers.CivvisSoloOpen = { seat = 0, turn = 101 }
assert(CivvisCorporation.site(hired, 101)[2] == 5 and not CivvisCorporation.site(other, 101))
x = 8
assert(not build(105))
owner = 2
assert(not build(104))
owner, pillaged = 0, true
assert(not build(104))
pillaged, resource = false, 6
assert(not build(104))
resource, improvement = 3, -1
assert(not build(104))
improvement = 7
assert(not build(104, 112))
assert(checks == 0 and builds == 0)
allowed = false
assert(not build(104) and checks == 1 and builds == 0)
allowed = true
assert(build(104) and checks == 2 and builds == 1)
print("Corporation site followed the recruited Merchant across the seat handoff")
