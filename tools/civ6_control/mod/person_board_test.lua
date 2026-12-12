-- The person's own board (`CivvisPersonBoard.lua`, `tools/civ6_hotseat.py
-- --person-board`) writes what the person's seat can see and nothing else,
-- and plays nothing. Checked here, against the script as it loads in the game:
--   1. unset, or with no person at the table, it registers nothing, writes
--      nothing and stays hidden;
--   2. it reads no global but the ones this file hands it, none of which can
--      issue an order, press a key or move the camera;
--   3. during another seat's turn it writes nothing;
--   4. the first board is every plot the seat has revealed and no other; a
--      plot in the fog carries its ground and nothing that stands on it;
--   5. of the other players it lists only whom the seat has met, their cities
--      only on revealed centres, their units only in sight and detected;
--      barbarians once, as hostiles;
--   6. a later board carries only the plots that changed, after the state of
--      the frame before and before its own;
--   7. a plot that leaves sight keeps what was last seen on it, whatever is
--      built there since;
--   8. a resource appears when the seat learns to see it;
--   9. nothing changed, nothing written, until a quiet turn says it is alive;
--  10. the game's "events published" asks for a look as the update does, and
--      neither sooner than the wait; a slow look lengthens the wait;
--  11. every record is one JSON object under the board's own run.
-- Run: lua5.1 tools/civ6_control/mod/person_board_test.lua
-- (`PERSON_BOARD_DUMP=<file>` also writes the game's log, for a mirror.)
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(name)
	local handle = assert(io.open(here .. "/" .. name, "r"))
	local text = handle:read("*a")
	handle:close()
	return text
end
local SOURCE = read("CivvisPersonBoard.lua")

-- Either Lua: 5.1 (the game's, and CI's) binds a chunk's globals with
-- `setfenv`, later ones when the chunk is loaded.
local function compile(text, name, env)
	if setfenv then
		local chunk = assert(loadstring(text, name))
		setfenv(chunk, env)
		return chunk
	end
	return assert(load(text, name, "t", env))
end

-- ---------------------------------------------------------------- JSON in

local function decode(text)
	local at = 1
	local value
	local function skip() at = text:find("%S", at) or #text + 1 end
	local function str()
		local out = {}
		at = at + 1
		while true do
			local ch = text:sub(at, at)
			assert(ch ~= "", "unterminated string")
			if ch == '"' then at = at + 1; return table.concat(out) end
			if ch == "\\" then at = at + 1; ch = text:sub(at, at) end
			out[#out + 1] = ch
			at = at + 1
		end
	end
	function value()
		skip()
		local ch = text:sub(at, at)
		if ch == "{" then
			local object = {}
			at = at + 1
			skip()
			if text:sub(at, at) == "}" then at = at + 1; return object end
			while true do
				skip()
				local key = str()
				skip()
				assert(text:sub(at, at) == ":", "no colon at " .. at)
				at = at + 1
				assert(object[key] == nil, "a key twice: " .. key)
				object[key] = value()
				skip()
				local sep = text:sub(at, at)
				at = at + 1
				if sep == "}" then return object end
				assert(sep == ",", "no comma at " .. at)
			end
		elseif ch == "[" then
			local list = {}
			at = at + 1
			skip()
			if text:sub(at, at) == "]" then at = at + 1; return list end
			while true do
				list[#list + 1] = value()
				skip()
				local sep = text:sub(at, at)
				at = at + 1
				if sep == "]" then return list end
				assert(sep == ",", "no comma at " .. at)
			end
		elseif ch == '"' then
			return str()
		end
		local word = text:match("^[%w%.%-%+]+", at)
		assert(word, "nothing to read at " .. at)
		at = at + #word
		if word == "true" then return true end
		if word == "false" then return false end
		if word == "null" then return nil end
		return assert(tonumber(word), "not a number: " .. word)
	end
	local result = value()
	skip()
	assert(at > #text, "text after the record")
	return result
end

-- ----------------------------------------------------------- a small game

local WIDTH, HEIGHT = 6, 4
local function key(x, y) return y * WIDTH + x end

local function rows(column, names)
	local out = {}
	for index, name in pairs(names) do out[index] = { [column] = name, Index = index } end
	return out
end

local function game(cfg)
	local world = {
		pid = 1, turn = 12, ui = 100, cost = 0, log = {}, asked = {}, handlers = {},
		hidden = nil, techs = {}, met = { [1] = true, [6] = true, [63] = true },
		plots = {}, revealed = {}, visible = {}, hiddenUnits = {},
	}
	for y = 0, HEIGHT - 1 do
		for x = 0, WIDTH - 1 do
			world.plots[key(x, y)] = { terrain = 0, feature = -1, resource = -1, owner = -1,
				improvement = -1, district = -1, wonder = -1, route = -1, continent = 0 }
			-- The seat has revealed columns 0-4 but for (0,3); 0-2 are in sight.
			world.revealed[key(x, y)] = x <= 4 and not (x == 0 and y == 3)
			world.visible[key(x, y)] = x <= 2 and world.revealed[key(x, y)]
		end
	end
	local function set(x, y, fields)
		for name, value in pairs(fields) do world.plots[key(x, y)][name] = value end
	end
	set(0, 0, { terrain = 2, water = true, continent = -1 })
	set(0, 1, { owner = 0, resource = 0 })
	set(1, 0, { owner = 0, feature = 0 })
	set(1, 1, { owner = 0, district = 0, complete = true, city = 65536, westOfRiver = true })
	set(1, 2, { owner = 0, district = 1, complete = false, city = 65536 })
	set(2, 1, { owner = 0, improvement = 0, city = 65536, route = 0 })
	set(2, 2, { resource = 1, terrain = 1 })
	-- In the fog: another player's land, farm, city and wonder.
	set(3, 1, { owner = 1, improvement = 0, pillaged = true })
	set(4, 1, { owner = 1, district = 0, complete = true })
	set(4, 2, { owner = 1, wonder = 7 })
	set(4, 3, { owner = 6, district = 0, complete = true })
	set(3, 3, { owner = 2, district = 0, complete = true })
	-- Never revealed.
	set(5, 2, { owner = 1, district = 0, complete = true, improvement = 0, resource = 0 })

	local function unit(id, kind, x, y, damage)
		return { id = id, kind = kind, x = x, y = y, damage = damage or 0 }
	end
	local function city(id, name, x, y, pop, owner)
		return { id = id, name = name, x = x, y = y, pop = pop, owner = owner }
	end
	world.players = {
		[0] = { civ = "CIVILIZATION_SUMERIA", leader = "LEADER_GILGAMESH", gold = 58.75,
			units = { unit(11, 0, 1, 1, 10) },
			cities = { city(65536, "LOC_CITY_URUK", 1, 1, 3, 0) } },
		[1] = { civ = "CIVILIZATION_AZTEC", leader = "LEADER_MONTEZUMA",
			units = { unit(21, 1, 2, 0), unit(22, 0, 3, 1), unit(23, 0, 2, 2) },
			cities = { city(131072, "LOC_CITY_TENOCHTITLAN", 4, 1, 7, 1),
				city(131073, "LOC_CITY_TEXCOCO", 5, 2, 4, 1) } },
		[2] = { civ = "CIVILIZATION_ROME", leader = "LEADER_TRAJAN", units = {},
			cities = { city(196608, "LOC_CITY_ROME", 3, 3, 5, 2) } },
		[6] = { civ = "CIVILIZATION_LISBON", units = { unit(41, 0, 2, 3) },
			cities = { city(393216, "LOC_CITY_LISBON", 4, 3, 2, 6) } },
		[63] = { civ = "CIVILIZATION_BARBARIAN", units = { unit(31, 0, 0, 2), unit(32, 0, 5, 0) },
			cities = {} },
	}
	-- On a plot in sight, and not detected.
	world.hiddenUnits[23] = true

	local function members(list, wrap)
		return function()
			local index = 0
			return function()
				index = index + 1
				if list[index] ~= nil then return index, wrap(list[index]) end
			end
		end
	end
	local function unitObject(u)
		return {
			GetID = function() return u.id end, GetX = function() return u.x end,
			GetY = function() return u.y end, GetUnitType = function() return u.kind end,
			GetDamage = function() return u.damage end,
			GetMovesRemaining = function() return 2 end, GetMaxMoves = function() return 2 end,
			GetFortifyTurns = function() return 0 end, IsEmbarked = function() return false end,
			source = u,
		}
	end
	local function cityObject(c)
		return {
			GetID = function() return c.id end, GetX = function() return c.x end,
			GetY = function() return c.y end, GetName = function() return c.name end,
			GetOwner = function() return c.owner end,
			GetPopulation = function() return c.pop end,
			IsCapital = function() return true end, IsOriginalCapital = function() return true end,
			GetOriginalOwner = function() return c.owner end,
			GetDistricts = function()
				local list = {}
				for index, plot in pairs(world.plots) do
					if plot.city == c.id and plot.district >= 0 then
						list[#list + 1] = { index = index, plot = plot }
					end
				end
				table.sort(list, function(a, b) return a.index < b.index end)
				return { Members = members(list, function(entry)
					return {
						GetType = function() return entry.plot.district end,
						GetX = function() return entry.index % WIDTH end,
						GetY = function() return math.floor(entry.index / WIDTH) end,
						IsComplete = function() return entry.plot.complete end,
						IsPillaged = function() return false end,
					}
				end) }
			end,
		}
	end
	local function playerObject(id)
		local p = world.players[id]
		if p == nil then return nil end
		return {
			GetID = function() return id end,
			GetUnits = function() return { Members = members(p.units, unitObject) } end,
			GetCities = function() return { Members = members(p.cities, cityObject) } end,
			GetResources = function()
				return { IsResourceVisible = function(_, hash) return hash == 100 or hash == 101 end }
			end,
			GetTechs = function()
				return { HasTech = function(_, index) return world.techs[index] == true end,
					GetScienceYield = function() return 8.98047 end }
			end,
			GetCulture = function()
				return { HasCivic = function() return false end,
					GetCultureYield = function() return 3 end }
			end,
			GetTreasury = function() return { GetGoldBalance = function() return p.gold end } end,
			GetReligion = function() return { GetFaithBalance = function() return 0 end } end,
			GetDiplomacy = function()
				return { HasMet = function(_, other) return world.met[other] == true end }
			end,
			IsFreeCities = function() return false end,
		}
	end
	local function plotObject(x, y)
		local plot = world.plots[key(x, y)]
		if plot == nil or x < 0 or x >= WIDTH then return nil end
		return {
			GetX = function() return x end, GetY = function() return y end,
			GetTerrainType = function() return plot.terrain end,
			GetFeatureType = function() return plot.feature end,
			GetResourceType = function() return plot.resource end,
			GetOwner = function() return plot.owner end,
			GetImprovementType = function() return plot.improvement end,
			IsImprovementPillaged = function() return plot.pillaged == true end,
			GetDistrictType = function() return plot.district end,
			GetWonderType = function() return plot.wonder end,
			GetRouteType = function() return plot.route end,
			GetContinentType = function() return plot.continent end,
			IsWater = function() return plot.water == true end,
			IsLake = function() return false end,
			IsImpassable = function() return false end,
			IsFreshWater = function() return plot.westOfRiver == true end,
			IsRiver = function() return plot.westOfRiver == true end,
			IsWOfRiver = function() return plot.westOfRiver == true end,
			IsNWOfRiver = function() return false end,
			IsNEOfRiver = function() return false end,
			source = plot,
		}
	end

	local allowed = { string = string, table = table, math = math, pairs = pairs, ipairs = ipairs,
		type = type, tostring = tostring, tonumber = tonumber, pcall = pcall, next = next }
	local function event(name)
		return { Add = function(handler) world.handlers[name] = handler end }
	end
	local sight = {
		IsRevealed = function(_, x, y) return world.revealed[key(x, y)] == true end,
		IsVisible = function(_, x, y) return world.visible[key(x, y)] == true end,
		IsUnitVisible = function(_, u) return not world.hiddenUnits[u.source.id] end,
	}
	local units = rows("UnitType", { [0] = "UNIT_WARRIOR", [1] = "UNIT_SCOUT" })
	units[0].Combat, units[1].Combat = 20, 10
	units.UNIT_WARRIOR, units.UNIT_SCOUT = units[0], units[1]
	local resources = rows("ResourceType", { [0] = "RESOURCE_WHEAT", [1] = "RESOURCE_IRON" })
	resources[0].Hash, resources[1].Hash = 100, 101
	resources[1].PrereqTech = "TECH_BRONZE_WORKING"
	local env = {
		CivvisControlConfig = cfg,
		Automation = { Log = function(line) world.log[#world.log + 1] = line end },
		UI = { GetElapsedTime = function() return world.ui end },
		Game = {
			GetLocalPlayer = function() return world.pid end,
			GetCurrentGameTurn = function() return world.turn end,
			GetMaxGameTurns = function() return 250 end,
		},
		Map = {
			-- Reading the board takes `cost` seconds of the screen's clock.
			GetGridSize = function()
				world.ui = world.ui + world.cost
				return WIDTH, HEIGHT
			end,
			GetPlot = function(x, y) return plotObject(x, y) end,
			GetAdjacentPlot = function(x, y, direction)
				-- Offset rows: the west neighbour is all this game's one river needs.
				if direction == "W" then return plotObject(x - 1, y) end
				return nil
			end,
		},
		DirectionTypes = { DIRECTION_WEST = "W", DIRECTION_NORTHWEST = "NW", DIRECTION_NORTHEAST = "NE" },
		PlayersVisibility = { [0] = sight },
		Players = setmetatable({}, { __index = function(_, id) return playerObject(id) end }),
		PlayerManager = {
			GetAliveMajorIDs = function() return { 0, 1, 2 } end,
			GetAliveMinors = function() return { playerObject(6), playerObject(63) } end,
			GetAliveBarbarianIDs = function() return { 63 } end,
			GetAliveIDs = function() return { 0, 1, 2, 6, 63 } end,
		},
		PlayerConfigurations = setmetatable({}, { __index = function(_, id)
			local p = world.players[id]
			return { GetCivilizationTypeName = function() return p.civ end,
				GetLeaderTypeName = function() return p.leader end }
		end }),
		GameInfo = {
			Terrains = rows("TerrainType", { [0] = "TERRAIN_GRASS", [1] = "TERRAIN_GRASS_HILLS",
				[2] = "TERRAIN_COAST" }),
			Features = rows("FeatureType", { [0] = "FEATURE_FOREST" }),
			Resources = resources,
			Improvements = rows("ImprovementType", { [0] = "IMPROVEMENT_FARM" }),
			Districts = rows("DistrictType", { [0] = "DISTRICT_CITY_CENTER", [1] = "DISTRICT_CAMPUS" }),
			Buildings = rows("BuildingType", { [7] = "BUILDING_STONEHENGE" }),
			Routes = rows("RouteType", { [0] = "ROUTE_ANCIENT_ROAD" }),
			Continents = rows("ContinentType", { [0] = "CONTINENT_AFRICA" }),
			Units = units,
			Technologies = { TECH_BRONZE_WORKING = { Index = 5 } },
			Civics = {},
			GameSpeeds = { [77] = { GameSpeedType = "GAMESPEED_ONLINE" } },
		},
		GameConfiguration = { GetGameSpeedType = function() return 77 end },
		MapConfiguration = { GetScript = function() return "Pangaea.lua" end },
		Cities = { GetPlotPurchaseCity = function(plot)
			local id = plot.source.city
			if id == nil then return nil end
			return { GetOwner = function() return plot.source.owner end, GetID = function() return id end }
		end },
		CityManager = { GetDistrictAt = function(x, y)
			local plot = world.plots[key(x, y)]
			if plot.district < 0 then return nil end
			return { IsComplete = function() return plot.complete end }
		end },
		Locale = { Lookup = function(name) return (name:gsub("^LOC_CITY_", "")) end },
		Events = {
			LocalPlayerTurnBegin = event("begin"), LocalPlayerTurnEnd = event("finish"),
			GameCoreEventPublishComplete = event("published"),
		},
		ContextPtr = {
			SetHide = function(_, hide) world.hidden = hide end,
			SetUpdate = function(_, handler) world.handlers.update = handler end,
		},
	}
	setmetatable(env, { __index = function(_, name)
		if allowed[name] ~= nil then return allowed[name] end
		world.asked[name] = true
		return nil
	end })
	compile(SOURCE, "CivvisPersonBoard.lua", env)()
	world.board = env.CivvisPersonBoard
	world.set = set
	-- The records written since the last call, decoded; the board's own run's
	-- apart from the game's.
	function world.take()
		local own, base = {}, {}
		for _, line in ipairs(world.log) do
			assert(line:sub(1, 11) == "CIVVISJSON ", "every line is a record: " .. line:sub(1, 30))
			local record = decode(line:sub(12))
			assert(record.ctx == "person", "the context names itself")
			if record.run == "t-own0" then
				own[#own + 1] = record
			else
				assert(record.run == "t", "a record under neither run: " .. tostring(record.run))
				base[#base + 1] = record
			end
		end
		if os.getenv("PERSON_BOARD_DUMP") and cfg.HotseatPersonBoard == true then
			local out = assert(io.open(os.getenv("PERSON_BOARD_DUMP"), "a"))
			for _, line in ipairs(world.log) do out:write(line:sub(12), "\n") end
			out:close()
		end
		world.log = {}
		return own, base
	end
	return world
end

local function kinds(records)
	local out = {}
	for index, record in ipairs(records) do out[index] = record.kind end
	return table.concat(out, ",")
end
local function plotAt(records, x, y)
	local found
	for _, record in ipairs(records) do
		if record.kind == "tiles" then
			for _, plot in ipairs(record.plots) do
				if plot.x == x and plot.y == y then found = plot end
			end
		end
	end
	return found
end
local function count(records, kind)
	local total = 0
	for _, record in ipairs(records) do
		if record.kind == kind then total = total + (kind == "tiles" and #record.plots or 1) end
	end
	return total
end
local function last(records, kind)
	local found
	for _, record in ipairs(records) do if record.kind == kind then found = record end end
	return found
end

local ON = { Hotseat = true, HotseatPersonBoard = true, HotseatHumanSeats = { 0 },
	HotseatSeats = { 1, 2 }, RunTag = "t" }

-- 1. Unset, or nobody's: nothing. ------------------------------------------
for _, cfg in ipairs({
	{ Hotseat = true, HotseatHumanSeats = { 0 }, RunTag = "t" },
	{ Hotseat = false, HotseatPersonBoard = true, HotseatHumanSeats = { 0 }, RunTag = "t" },
	{ Hotseat = true, HotseatPersonBoard = true, HotseatHumanSeats = {}, RunTag = "t" },
}) do
	local off = game(cfg)
	assert(#off.log == 0, "an install that did not ask writes nothing")
	assert(next(off.handlers) == nil, "and registers nothing")
	assert(off.hidden == true, "and stays hidden")
end

-- 2. Armed: only the globals handed to it. ----------------------------------
local w = game(ON)
local P = w.board
assert(w.hidden == false, "shown, so that it is updated")
assert(w.handlers.begin and w.handlers.finish and w.handlers.update and w.handlers.published,
	"both turn events and both clocks")
local own, base = w.take()
assert(#own == 0 and kinds(base) == "person_board_armed,person_board_flush", kinds(base))
assert(base[1].runs[1] == "t-own0" and base[1].seats[1] == 0, "the run it will write under")
assert(P.run(0) == "t-own0", "`install.hotseat_person_tag` is the same words")

-- 3. Another seat's turn: nothing. -------------------------------------------
w.pid = 1
w.handlers.begin()
w.ui = w.ui + 60
w.handlers.update(60)
w.handlers.published()
w.handlers.finish()
assert(#w.log == 0, "a CIVVIS seat's turn is not read")

-- 4. The person's turn: the first board. -------------------------------------
w.pid = 0
w.handlers.begin()
own, base = w.take()
assert(kinds(own) == "seat,tiles,state,person_board", kinds(own))
assert(kinds(base) == "person_board_flush", "one record releases the board's last")
local seat, tiles, state = own[1], own[2], own[3]
assert(seat.person_board == true and seat.local_player == 0 and seat.players == 3
	and seat.speed == "GAMESPEED_ONLINE" and seat.max_turns == 250
	and seat.civ == "CIVILIZATION_SUMERIA", "the seat a mirror reads its table from")
assert(tiles.delta == nil and tiles.frame == nil and tiles.turn == 12
	and tiles.width == WIDTH and tiles.height == HEIGHT, "a whole sweep, as the agent's")
assert(#tiles.plots == 19, "every revealed plot: 5 columns of 4 but (0,3), got " .. #tiles.plots)
for _, plot in ipairs(tiles.plots) do
	assert(plot.x <= 4 and not (plot.x == 0 and plot.y == 3), "an unrevealed plot crossed")
end
local centre = plotAt(own, 1, 1)
assert(centre.t == "TERRAIN_GRASS" and centre.o == 0 and centre.oc == 65536
	and centre.d == "DISTRICT_CITY_CENTER" and centre.dc == true and centre.vis == true
	and centre.rv == 1 and centre.ri == true and centre.ct == "CONTINENT_AFRICA", "the person's city centre")
assert(plotAt(own, 2, 1).rv == 8 and plotAt(own, 2, 1).im == "IMPROVEMENT_FARM"
	and plotAt(own, 2, 1).rt == "ROUTE_ANCIENT_ROAD", "the river's other bank, a farm, a road")
assert(plotAt(own, 1, 2).d == "DISTRICT_CAMPUS" and plotAt(own, 1, 2).dc == false,
	"a placed district is not a built one")
assert(plotAt(own, 0, 0).w == true and plotAt(own, 0, 0).lk == nil and plotAt(own, 0, 0).ct == nil,
	"the sea: a lake says so, as in the agent's board")
assert(plotAt(own, 0, 1).r == "RESOURCE_WHEAT" and plotAt(own, 1, 0).f == "FEATURE_FOREST", "ground")
assert(plotAt(own, 2, 2).r == nil and plotAt(own, 2, 2).t == "TERRAIN_GRASS_HILLS",
	"a resource the seat cannot see yet")
-- In the fog and never seen in sight: the ground only.
for _, at in ipairs({ { 3, 1 }, { 4, 1 }, { 4, 2 }, { 4, 3 }, { 3, 3 } }) do
	local fogged = plotAt(own, at[1], at[2])
	assert(fogged ~= nil and fogged.t == "TERRAIN_GRASS", "a revealed plot's ground")
	assert(fogged.vis == nil and fogged.o == nil and fogged.im == nil and fogged.p == nil
		and fogged.d == nil and fogged.dc == nil and fogged.wo == nil and fogged.oc == nil,
		"nothing that stands in the fog: " .. at[1] .. "," .. at[2])
end

-- 5. Whom and what the seat sees. --------------------------------------------
assert(state.turn == 12 and state.frame == 0 and state.person_board == true, "the board's state")
assert(#state.cities == 1 and state.cities[1].name == "URUK" and state.cities[1].pop == 3
	and #state.cities[1].districts == 2 and state.cities[1].districts[1].type == "DISTRICT_CITY_CENTER"
	and state.cities[1].districts[2].complete == false, "the person's city and its districts")
assert(#state.units == 1 and state.units[1].kind == "UNIT_WARRIOR" and state.units[1].hp == 90
	and state.units[1].combat == 20, "the person's unit")
assert(state.gold == 58 and state.science == 8.98, "whole gold, a yield to the thousandth")
assert(#state.rivals == 1 and state.rivals[1].player == 1
	and state.rivals[1].leader == "LEADER_MONTEZUMA", "the unmet player is not listed")
assert(#state.rivals[1].units == 1 and state.rivals[1].units[1].id == 21
	and state.rivals[1].units[1].kind == "UNIT_SCOUT",
	"their units: not the one in the fog, not the one undetected")
assert(#state.rivals[1].cities == 1 and state.rivals[1].cities[1].name == "TENOCHTITLAN"
	and state.rivals[1].cities[1].pop == 1 and state.rivals[1].cities[1].districts == nil,
	"their city on a revealed centre, its size unseen; not the one never revealed")
assert(#state.minors == 1 and state.minors[1].civ == "CIVILIZATION_LISBON"
	and #state.minors[1].units == 1 and #state.minors[1].cities == 1, "a city-state, not the barbarians")
assert(#state.hostiles == 1 and state.hostiles[1].id == 31 and state.hostiles[1].type == "UNIT_WARRIOR"
	and state.hostiles[1].player == 63 and state.hostiles[1].kind == nil,
	"the barbarian in sight, once, by type and player")

-- 9a. Nothing changed: nothing written. --------------------------------------
w.ui = w.ui + 3
w.handlers.update(3)
assert(#w.log == 0, "a look that finds nothing new writes nothing")

-- 6. A step: only what changed. ----------------------------------------------
w.players[0].units[1].x = 2            -- the warrior walks east...
w.visible[key(3, 1)] = true            -- ...and sees the farm in the fog,
w.revealed[key(5, 1)] = true           -- and one new plot at the edge.
w.ui = w.ui + 3
w.handlers.update(3)
own = w.take()
assert(kinds(own) == "tiles,state,person_board", kinds(own))
assert(own[1].delta == true and own[1].frame == 1 and #own[1].plots == 2, "the two plots that changed")
assert(own[2].frame == 1 and own[2].turn == 12 and own[2].units[1].x == 2, "then the state that closes it")
local farm = plotAt(own, 3, 1)
assert(farm.vis == true and farm.o == 1 and farm.im == "IMPROVEMENT_FARM" and farm.p == true,
	"in sight now: whose it is and what stands on it")
assert(plotAt(own, 5, 1).t == "TERRAIN_GRASS" and plotAt(own, 5, 1).vis == nil, "the new plot's ground")
assert(own[3].why == "tick" and own[3].plots == 2 and own[3].whole == false
	and own[3].revealed == 20, "what the look wrote")

-- 7. Out of sight again: what was last seen stands. ---------------------------
w.visible[key(3, 1)] = false
w.set(3, 1, { owner = 2, improvement = -1, pillaged = false, district = 1, complete = true })
w.ui = w.ui + 3
w.handlers.update(3)
own = w.take()
farm = plotAt(own, 3, 1)
assert(count(own, "tiles") == 1 and farm.vis == nil, "the one plot, in the fog")
assert(farm.o == 1 and farm.im == "IMPROVEMENT_FARM" and farm.p == true and farm.d == nil,
	"its last sight, not what was built since")
w.ui = w.ui + 3
w.handlers.update(3)
assert(#w.log == 0, "and a change in the fog is not a change on the board")

-- 8. A resource the seat learns to see. ---------------------------------------
w.techs[5] = true
w.ui = w.ui + 3
w.handlers.published()
own = w.take()
assert(count(own, "tiles") == 1 and plotAt(own, 2, 2).r == "RESOURCE_IRON",
	"iron, on the plot it was always on")

-- 10. Two clocks, one wait. ----------------------------------------------------
w.players[0].units[1].x = 1
w.ui = w.ui + 1
w.handlers.published()
w.handlers.update(1)
assert(#w.log == 0, "neither clock looks before the wait")
w.ui = w.ui + 2
w.handlers.published()
own = w.take()
assert(kinds(own) == "state,person_board" and own[1].units[1].x == 1,
	"the game's own events ask for the look; no plot changed, so no tiles")
-- A look that takes half a second is not repeated for fifty.
w.cost = 0.5
w.players[0].units[1].x = 2
w.ui = w.ui + 3
w.handlers.update(3)
w.cost = 0
own = w.take()
assert(kinds(own) == "state,person_board", kinds(own))
assert(math.abs(P.cost - 0.5) < 0.01 and math.abs(P.wait - 50) < 1, "cost " .. P.cost .. " wait " .. P.wait)
w.players[0].units[1].x = 1
w.ui = w.ui + 40
w.handlers.update(40)
assert(#w.log == 0, "the next look waits")
w.ui = w.ui + 15
w.handlers.update(15)
own = w.take()
assert(kinds(own) == "state,person_board" and P.wait == P.EVERY, "then looks, and the wait is short again")
-- A turn event does not wait.
w.players[0].units[1].x = 2
w.handlers.finish()
own = w.take()
assert(kinds(own) == "state,person_board" and own[2].why == "turn_end", "the turn's end is looked at")

-- 9b. A quiet turn says it is alive. -------------------------------------------
w.ui = w.ui + P.ALIVE + 1
w.handlers.update(1)
own, base = w.take()
assert(kinds(own) == "person_board_alive" and own[1].turn == 12, kinds(own))
w.ui = w.ui + 10
w.handlers.update(10)
assert(#w.log == 0, "once per quiet stretch")

-- The next turn: a new state though nothing moved; turn 20 sweeps the board.
w.turn = 13
w.handlers.begin()
own = w.take()
assert(kinds(own) == "state,person_board" and own[1].turn == 13 and own[1].frame == 0, kinds(own))
w.turn = 20
w.handlers.begin()
own = w.take()
assert(kinds(own) == "tiles,state,person_board" and own[1].delta == nil and #own[1].plots == 20,
	"a whole sweep every tenth turn: " .. kinds(own))
assert(plotAt(own, 3, 1).im == "IMPROVEMENT_FARM" and plotAt(own, 3, 1).vis == nil,
	"in which the fog still holds what was last seen")
assert(plotAt(own, 4, 1).o == nil, "and nothing never seen")

-- 2 (again). Nothing was asked of the game but what this file handed over.
assert(next(w.asked) == nil, "a global this file did not hand over: " .. tostring(next(w.asked)))

-- A read that fails is one board lost, said once, and the game plays on.
local broken = game(ON)
broken.take()
broken.pid = 0
broken.board.state = function() error("no such call") end
broken.handlers.begin()
broken.ui = broken.ui + 3
broken.handlers.update(3)
own, base = broken.take()
assert(#own == 0 and kinds(base) == "person_board_error,person_board_flush", kinds(base))
assert(base[1].where == "publish" and base[1].why:find("no such call"), "what went wrong")

-- 11. The encoder. --------------------------------------------------------------
assert(P.encode({ b = 1, a = { 1.5, "x\"y\\z", true }, c = {} }) == '{"a":[1.5,"x\\"y\\\\z",true],"b":1,"c":[]}')
assert(P.encode(8.98047) == "8.98" and P.encode(-3) == "-3" and P.encode(0 / 0) == "null")
assert(P.encode("line\nbreak") == '"line break"', "a control character cannot split a record")

print("person_board_test: ok")
