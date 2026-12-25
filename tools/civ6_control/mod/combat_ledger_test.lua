-- The tactical ledger: the mod writes who fought whom, and what it cost.
--
-- ⚠ Loads the SHIPPED `CivvisControlAgent.lua` and drives its own
-- `CivvisLedger` handlers against a fake host, so the record the ledger tool
-- reads is the record the agent writes.
--
-- What is checked:
--   1. a strike order emits `strike` with the host's preview (or an honest
--      nil when the preview API is absent);
--   2. CombatVisBegin/End produce one `combat` event with damage both ways,
--      read back from hit points, and the strike's preview joined on;
--   3. a defender that no longer resolves at End is `defender_killed`;
--   4. UnitDamageChanged deltas inside an open combat are recorded;
--   5. our unit leaving the map emits `unit_lost` with its last known kind
--      and the treasury; another player's does not;
--   5a. a Great Person consumed by activation keeps that witness but is marked
--       with its non-loss cause;
--   5c. so is a Spy lifted off the map by our own travel request;
--   5b. our unit TAKEN emits `unit_captured` naming the captor and whether it
--      is the barbarians (`UnitCaptured.lua:8`); a unit we capture does not;
--   6. a city changing hands emits `city_occupation`.
--
-- Run: lua5.1 tools/civ6_control/mod/combat_ledger_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = { CivvisLedger = true }
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
ComponentType = { UNIT = 1, CITY = 2, DISTRICT = 3 }
CombatVisType = { ATTACKER = "attacker", DEFENDER = "defender", INTERCEPTOR = "interceptor", ANTI_AIR = "anti_air" }
CombatTypes = { RANGED = 10, BOMBARD = 11, MELEE = 12 }
CombatResultParameters = { ATTACKER = "att", DEFENDER = "def", DAMAGE_TO = "dmg", DEFENSE_DAMAGE_TO = "wall",
	COMBAT_STRENGTH = "str", ID = "id" }
DefenseTypes = { DISTRICT_GARRISON = 1, DISTRICT_OUTER = 2 }
GameInfo = setmetatable({}, { __index = function(_, k)
	if k == "Units" then
		return setmetatable({}, { __index = function(_, name) return { UnitType = name, Combat = 20, RangedCombat = 0 } end })
	end
	return stub()
end })
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

-- ---------------------------------------------------------------- fake host
local host = { districts = {}, units = {}, preview = nil, busy = false, gold = 120 }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetX = function() return u.x end,
		GetY = function() return u.y end,
		GetDamage = function() return u.damage or 0 end,
		GetUnitType = function() return u.kind end,
		GetRangedCombat = function() return u.ranged or 0 end,
		GetBombardCombat = function() return u.bombard or 0 end,
		GetComponentID = function() return { player = u.player, id = u.id, type = ComponentType.UNIT } end,
	}
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[pid .. ":" .. id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
}
UI = { IsGameCoreBusy = function() return host.busy end }
CombatManager = {
	SimulateAttackInto = function(component, combatType, x, y)
		host.lastSim = { component = component, combatType = combatType, x = x, y = y }
		return host.preview
	end,
}
Players = setmetatable({}, { __index = function(_, pid)
	return {
		GetTreasury = function() return { GetGoldBalance = function() return host.gold end } end,
		IsBarbarian = function() return pid == 63 end,
		IsTurnActive = function() return host.turn_active end,
		GetDistricts = function() return { FindID = function(_, districtID)
			local d = host.districts[pid .. ":" .. districtID]
			if d == nil or d.gone then return nil end
			return {
				GetX = function() return d.x end,
				GetY = function() return d.y end,
				GetMaxDamage = function(_, layer)
					return layer == DefenseTypes.DISTRICT_GARRISON
						and (d.max_garrison or 200) or (d.max_wall or 100)
				end,
				GetDamage = function(_, layer) return layer == DefenseTypes.DISTRICT_GARRISON and d.damage or d.wall_damage end,
			}
		end } end,
	}
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return 41 end }
CityManager = {
	GetCity = function(player, id)
		return { GetName = function() return "Ostia" end, GetOriginalOwner = function() return 3 end }
	end,
}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))

local ledger = rawget(_G, "CivvisLedger")
assert(type(ledger) == "table", "CivvisLedger is not exported")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return nil
end
local function has(line, needle) return line ~= nil and line:find(needle, 1, true) ~= nil end
local function id(player, comp) return { playerID = player, componentID = comp, componentType = ComponentType.UNIT } end

-- Board: our archer 7 at (2,2), their warrior 900 at (4,2).
host.units["0:7"] = { player = 0, id = 7, kind = "UNIT_ARCHER", x = 2, y = 2, damage = 10, ranged = 25 }
host.units["63:900"] = { player = 63, id = 900, kind = "UNIT_WARRIOR", x = 4, y = 2, damage = 0 }
ledger.kinds["7"] = "UNIT_ARCHER"

-- 1. Strike preview.
host.preview = { att = { dmg = 0, str = 25 }, def = { dmg = 31, str = 20, wall = 0 } }
ledger.strike(UnitManager.GetUnit(0, 7), 7, "RANGE_ATTACK", 4, 2, 41)
local strike = lastEvent("strike")
check("strike event emitted", strike ~= nil, true)
check("strike carries the host preview", has(strike, '"damage_to_defender":31'), true)
check("ranged strike simulated as RANGED", host.lastSim.combatType, CombatTypes.RANGED)
check("preview aimed at the target plot", host.lastSim.x == 4 and host.lastSim.y == 2, true)

-- 2. Combat: the archer's shot lands for 34; the warrior does not die.
ledger.onCombatVisBegin({ attacker = id(0, 7), defender = id(63, 900) })
host.units["63:900"].damage = 34
ledger.onUnitDamageChanged(63, 900, 34)  -- first sighting: no previous, no delta recorded
ledger.onCombatVisEnd({ attacker = id(0, 7), defender = id(63, 900) })
local combat = lastEvent("combat")
check("combat event emitted", combat ~= nil, true)
check("damage to defender read back", has(combat, '"damage_to_defender":34'), true)
check("damage to attacker read back", has(combat, '"damage_to_attacker":0'), true)
check("defender not killed", has(combat, '"defender_killed":false'), true)
check("the strike's preview rides on the combat", has(combat, '"preview":{') and has(combat, '"damage_to_defender":31'), true)
check("ours flagged", has(combat, '"ours":true'), true)

-- 2b. How long the visualization held, and whose turn it ran in (G90: the AI
-- phase grew ~0.5 s per combat in its window).
local visClock = 10.0
UI.GetElapsedTime = function() return visClock end
host.turn_active = false
ledger.onCombatVisBegin({ attacker = id(0, 7), defender = id(63, 900) })
visClock = 10.35
ledger.onCombatVisEnd({ attacker = id(0, 7), defender = id(63, 900) })
combat = lastEvent("combat")
check("the visualization's duration is recorded", has(combat, '"vis_seconds":0.35'), true)
check("…and that it ran outside our turn", has(combat, '"our_turn":false'), true)
host.turn_active = true
ledger.onCombatVisBegin({ attacker = id(0, 7), defender = id(63, 900) })
visClock = 11.0
ledger.onCombatVisEnd({ attacker = id(0, 7), defender = id(63, 900) })
check("…or inside it", has(lastEvent("combat"), '"our_turn":true'), true)
-- At a 2x debug timescale the UI clock runs twice as fast, and the duration
-- is still REAL seconds, so it compares with games that ran at 1x.
local realClock = rawget(_G, "CivvisClock")
realClock.setScale(2)
visClock = 20.0
ledger.onCombatVisBegin({ attacker = id(0, 7), defender = id(63, 900) })
visClock = 20.7
ledger.onCombatVisEnd({ attacker = id(0, 7), defender = id(63, 900) })
check("at 2x, 0.7 UI seconds of visualization are 0.35 real", has(lastEvent("combat"), '"vis_seconds":0.35'), true)
realClock.scale, realClock.offset = 1, 0
UI.GetElapsedTime = nil
host.turn_active = nil

-- 3 + 4. Their warrior hits back and dies to our counter next combat; deltas recorded.
ledger.onCombatVisBegin({ attacker = id(63, 900), defender = id(0, 7) })
host.units["0:7"].damage = 45
ledger.onUnitDamageChanged(0, 7, 45)          -- previous unknown -> no delta
ledger.onUnitDamageChanged(0, 7, 52)          -- delta +7 while the combat is open
host.units["63:900"].gone = true
ledger.onCombatVisEnd({ attacker = id(63, 900), defender = id(0, 7) })
combat = lastEvent("combat")
check("defender killed detected when it no longer resolves (attacker here)", has(combat, '"attacker_killed":true'), true)
check("damage events recorded", has(combat, '"delta":7'), true)
check("against_us flagged", has(combat, '"against_us":true'), true)

-- 5. Our unit leaves the map: named with kind and treasury; theirs ignored.
local before = #LOG
ledger.onUnitRemoved(63, 900)
check("another player's unit is not our loss", #LOG, before)
ledger.onUnitRemoved(0, 7)
local lost = lastEvent("unit_lost")
check("unit_lost names the kind", has(lost, '"unit_kind":"UNIT_ARCHER"'), true)
check("unit_lost carries the treasury", has(lost, '"gold":120'), true)

-- 5a. Great Person activation consumes the physical unit, but is not a loss.
ledger.kinds["9"] = "UNIT_GREAT_SCIENTIST"
ledger.expected_gp_activation["9"] = 41
ledger.onUnitRemoved(0, 9)
local activated = lastEvent("unit_lost")
check("activated Great Person keeps the removal witness", activated ~= nil, true)
check("activated Great Person names its cause",
	has(activated, '"cause":"great_person_activation"'), true)

-- 5c. A Spy that starts travelling leaves the map and returns under a new id:
--     the removal right after our own travel request is not a loss; a Spy
--     removed with no request (caught, killed) still is.
ledger.kinds["11"] = "UNIT_SPY"
ledger.expected_spy_travel["11"] = 41
ledger.onUnitRemoved(0, 11)
local travelled = lastEvent("unit_lost")
check("a travelling Spy keeps the removal witness", has(travelled, '"unit":11'), true)
check("a travelling Spy names its cause", has(travelled, '"cause":"spy_travel"'), true)
check("the travel mark is spent", ledger.expected_spy_travel["11"], nil)
ledger.onUnitRemoved(0, 11)
check("a second removal of the same id is a loss again",
	has(lastEvent("unit_lost"), '"cause"'), false)
ledger.kinds["12"] = "UNIT_SPY"
ledger.expected_spy_travel["12"] = 30
ledger.onUnitRemoved(0, 12)
check("a stale travel mark does not excuse a later loss",
	has(lastEvent("unit_lost"), '"cause"'), false)

-- 5d. An upgraded soldier returns under a new id, and a Corps absorbs its
--     partner: neither is a loss. The mark holds for the turn it was made on,
--     and a refused request takes it back.
ledger.kinds["13"] = "UNIT_WARRIOR"
ledger.expectChange(13, "upgraded")
ledger.onUnitRemoved(0, 13)
check("an upgraded soldier names its cause", has(lastEvent("unit_lost"), '"cause":"upgraded"'), true)
ledger.onUnitRemoved(0, 13)
check("the upgrade mark is spent", has(lastEvent("unit_lost"), '"cause"'), false)
ledger.expectChange(14, "joined_formation")
ledger.onUnitRemoved(0, 14)
check("a Corps partner names its cause",
	has(lastEvent("unit_lost"), '"cause":"joined_formation"'), true)
ledger.expectChange(15, "upgraded")
ledger.expectChange(15, nil)
ledger.onUnitRemoved(0, 15)
check("a refused upgrade does not excuse a loss", has(lastEvent("unit_lost"), '"cause"'), false)
ledger.expectChange(16, "upgraded")
ledger.expected_change["16"].turn = 40
ledger.onUnitRemoved(0, 16)
check("yesterday's upgrade does not excuse a loss", has(lastEvent("unit_lost"), '"cause"'), false)

-- 5b. Our settler is TAKEN by the barbarians: the game's own word, ours only.
ledger.kinds["8"] = "UNIT_SETTLER"
before = #LOG
ledger.onUnitCaptured(63, 900, 63, 0)   -- we took theirs: not our loss
check("a unit we capture is not our loss", #LOG, before)
ledger.onUnitCaptured(0, 8, 0, 63)
local captured = lastEvent("unit_captured")
check("unit_captured names the kind", has(captured, '"unit_kind":"UNIT_SETTLER"'), true)
check("unit_captured names the captor", has(captured, '"captor":63'), true)
check("the captor is the barbarians", has(captured, '"captor_is_barbarian":true'), true)
ledger.onUnitCaptured(0, 8, 0, 3)
captured = lastEvent("unit_captured")
check("a major's capture is not barbarian", has(captured, '"captor_is_barbarian":false'), true)

-- 6. A city changes hands.
ledger.onCityOccupationChanged(0, 5)
local occ = lastEvent("city_occupation")
check("city_occupation emitted", has(occ, '"name":"Ostia"') and has(occ, '"ours_now":true'), true)

-- 7. No preview API: an honest nil, not a zero.
host.preview = nil
ledger.strike(UnitManager.GetUnit(0, 7) or unitObject(host.units["0:7"]), 7, "ATTACK", 4, 2, 41)
strike = lastEvent("strike")
check("absent preview is absent", has(strike, '"preview":'), false)

-- District defenders use the player's collection, as CityBannerManager does.
-- CityManager deliberately has no GetDistrict API in this fixture.
host.units["0:17"] = { player = 0, id = 17, kind = "UNIT_ARCHER", x = 2, y = 2, damage = 0 }
host.districts["1:42"] = { x = 4, y = 2, damage = 40, wall_damage = 15 }
local districtID = { playerID = 1, componentID = 42, componentType = ComponentType.DISTRICT }
local districtBefore = ledger.describe(districtID)
check("district resolves through player collection", districtBefore.gone, nil)
check("district coordinates read back", districtBefore.x, 4)
check("district garrison health read back", districtBefore.hp, 160)
check("district wall health read back", districtBefore.wall_hp, 85)
ledger.onCombatVisBegin({ attacker = id(0, 17), defender = districtID })
host.districts["1:42"].damage = 65
host.districts["1:42"].wall_damage = 35
ledger.onCombatVisEnd({ attacker = id(0, 17), defender = districtID })
combat = lastEvent("combat")
check("surviving district is not killed", has(combat, '"defender_killed":false'), true)
check("district damage read back", has(combat, '"damage_to_defender":25'), true)
check("district final garrison health", has(combat, '"defender_hp_end":135'), true)
check("district final wall health", has(combat, '"defender_wall_hp_end":65'), true)
host.districts["1:42"].gone = true
check("removed district remains distinguishable", ledger.describe(districtID).gone, true)

-- The captured Istanbul district in run 20260921T114215Z reported -190 HP
-- at CombatVisBegin and no longer resolved at End. Unknown health must not
-- become -190 damage or a fabricated zero-health measurement.
host.districts["1:42"] = {
	x = 4, y = 2, damage = 190, max_garrison = 0, wall_damage = 1, max_wall = 0,
}
local invalid = ledger.describe(districtID)
check("invalid garrison health is unknown", invalid.hp, nil)
check("invalid wall health is unknown", invalid.wall_hp, nil)
check("invalid health does not invent removal", invalid.gone, nil)
ledger.onCombatVisBegin({ attacker = id(0, 17), defender = districtID })
host.districts["1:42"].gone = true
ledger.onCombatVisEnd({ attacker = id(0, 17), defender = districtID })
combat = lastEvent("combat")
check("capture still records removal", has(combat, '"defender_killed":true'), true)
check("invalid capture health supplies no damage", has(combat, '"damage_to_defender":'), false)

host.districts["1:42"] = { x = 4, y = 2, damage = 40, wall_damage = 15 }
ledger.onCombatVisBegin({ attacker = id(0, 17), defender = districtID })
host.districts["1:42"].damage = 201
host.districts["1:42"].wall_damage = 101
ledger.onCombatVisEnd({ attacker = id(0, 17), defender = districtID })
combat = lastEvent("combat")
check("invalid final health supplies no damage", has(combat, '"damage_to_defender":'), false)
check("invalid final garrison health is omitted", has(combat, '"defender_hp_end":'), false)
check("invalid final wall health is omitted", has(combat, '"defender_wall_hp_end":'), false)
check("invalid final health does not invent a kill", has(combat, '"defender_killed":false'), true)

host.districts["1:42"] = { x = 4, y = 2, damage = 0, max_garrison = 0, wall_damage = 0, max_wall = 0 }
check("known zero garrison health is preserved", ledger.describe(districtID).hp, 0)
check("known zero wall health is preserved", ledger.describe(districtID).wall_hp, 0)
host.districts["1:42"] = { x = 4, y = 2, damage = -1, wall_damage = -1 }
check("negative garrison damage is not extra health", ledger.describe(districtID).hp, nil)
check("negative wall damage is not extra health", ledger.describe(districtID).wall_hp, nil)

-- Valid health can increase between animation callbacks; retain that observed
-- change instead of clamping every negative delta to zero.
host.districts["1:42"] = { x = 4, y = 2, damage = 65, wall_damage = 35 }
ledger.onCombatVisBegin({ attacker = id(0, 17), defender = districtID })
host.districts["1:42"].damage = 40
ledger.onCombatVisEnd({ attacker = id(0, 17), defender = districtID })
check("valid health increase remains observable", has(lastEvent("combat"), '"damage_to_defender":-25'), true)

-- Native strategic bombing at 183/186/189/194 supplies (-1,-1), not the
-- component identity of a killed district. Preserve uncertainty and never
-- synthesize damage or a kill from a failed lookup of that sentinel.
local anonymousID = { playerID = -1, componentID = -1, componentType = ComponentType.DISTRICT }
local anonymous = ledger.describe(anonymousID)
check("anonymous defender is unresolved, not removed", anonymous.gone, nil)
check("anonymous defender retains an explicit unknown marker", anonymous.unresolved, true)
ledger.onCombatVisBegin({ attacker = id(0, 17), defender = anonymousID })
ledger.onCombatVisEnd({ attacker = id(0, 17), defender = anonymousID })
combat = lastEvent("combat")
check("anonymous defender does not invent a kill", has(combat, '"defender_killed":false'), true)
check("anonymous defender does not invent damage", has(combat, '"damage_to_defender":'), false)
check("anonymous defender does not invent a target location", has(combat, '"id":-1,"player":-1,"type":"unknown","unresolved":true'), true)
check("negative unit identity is not a removed unit", ledger.describe(id(1, -1)).gone, nil)

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall combat-ledger checks passed")
