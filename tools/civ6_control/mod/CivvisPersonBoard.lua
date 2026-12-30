-- ★★ THE PERSON'S OWN BOARD (a hotseat game run with `--person-board`).
--
-- A CIVVIS seat writes the board it plays from (`tiles`, `state`) and the
-- mirror draws a game from it (`tools/follow.py`, `civvis play --mirror`).
-- The person's seat has no agent, so it wrote nothing: the only boards a
-- mirror of a person's game could show were the CIVVIS seats', which are the
-- other players' maps. This context writes the person's: the plots their seat
-- has revealed, their own cities and units, and of everyone else only what
-- stands in their sight. It is written under a run of its own
-- (`<game>-own<seat>`), so no CIVVIS seat's decider reads it and no reader of
-- a seat's `<game>-p<seat>` folder takes it for one.
--
-- It plays nothing: no order, no click, no key, no camera, no setting. It
-- reads the board and writes records (`Automation.Log`, the one channel out).
-- A failure anywhere in it is caught and the game plays on unmirrored.
--
-- What it may read, each from the shipped screens:
--  * whether the seat has revealed a plot and whether it is in sight now:
--    Base/Assets/UI/Choosers/EspionageChooser.lua:425-426
--    `local localPlayerVis:table = PlayersVisibility[Game.GetLocalPlayer()];`
--    `if localPlayerVis:IsRevealed(city:GetX(), city:GetY()) then`, and
--    Base/Assets/UI/Civ6Common.lua:115
--    `if (PlayersVisibility[eAttackingPlayer]:IsVisible(plotX, plotY)) then`;
--  * a unit of another player only on a plot in sight, and only if the seat
--    detects it: Base/Assets/UI/WorldInput.lua:1041 `pPlayerVis:IsVisible(
--    endPlot:GetX(), endPlot:GetY()) and pPlayerVis:IsUnitVisible(pUnit)`;
--  * a resource only once the seat can see it:
--    Base/Assets/UI/ToolTips/PlotToolTip.lua:316
--    `if(playerResources:IsResourceVisible(resourceHash)) then`;
--  * another player's city where its centre is revealed, as its banner is
--    shown (DLC/Expansion2/UI/CityBanners/CityBannerManager.lua:757-769,
--    quoted at `CivvisReligionState.visibleCity` in CivvisControlAgent.lua).
--
-- ★ OUT OF SIGHT, WHAT WAS LAST SEEN STANDS. A plot's owner, improvement,
-- district, wonder and road are read only while the plot is in sight; in the
-- fog the record keeps what was read then. A plot revealed but never seen in
-- sight by this context (the game was loaded with the fog already on it)
-- carries its ground only: the mirror shows less than the person's own map
-- until they see the plot again, never more.
--
-- When: at the person's turn begin and end, and at most every `EVERY`
-- seconds of their turn, each time only if something on their board changed.
-- Nothing is read during another seat's turn.
--
-- ★ TWO CLOCKS. A look is asked for by this context's update and by the
-- game's own "a series of gamecore events has been published"
-- (Base/Assets/UI/MinimapPanel.lua:1100 `Events.GameCoreEventPublishComplete.Add(
-- OnFlushChanges ); --This event is raised directly after a series of gamecore
-- events.`), whichever comes: the agent's note on its own context is that a
-- per-frame update did not run there ("What actually finishes a turn",
-- CivvisControlAgent.lua), and the watch's is that its update runs once the
-- context is shown (CivvisWatch.lua `arm`). The person moving a unit publishes
-- events, so the second clock alone still follows their turn. Either way a
-- look that took long makes the next one wait a hundred times as long.

local cfg = CivvisControlConfig or {};
local PREFIX = "CIVVISJSON ";
local GAME_RUN = tostring(cfg.RunTag or "unset");

CivvisPersonBoard = {
	seats = {},      -- pid -> what that person's board has been told
	ticked = 0,      -- seconds of this context's updates (the clock, failing the game's)
	looked = nil,    -- the clock at the last look
	wait = 3,        -- seconds until the next: `EVERY`, or longer after a slow look
	EVERY = 3,       -- seconds between looks while a person plays
	ALIVE = 300,     -- seconds a turn nothing changes in goes unsaid
	SWEEP = 10,      -- turns between whole-board sweeps
	CHUNK = 150,     -- plots one `tiles` record carries
	said = {},       -- failures, said once each
};
local P = CivvisPersonBoard;

function CivvisPersonBoard.on()
	return cfg.HotseatPersonBoard == true and cfg.Hotseat == true;
end

-- The run a person's board is written under. `install.hotseat_person_tag` is
-- the same words on the harness's side.
function CivvisPersonBoard.run(pid)
	return GAME_RUN .. "-own" .. tostring(pid);
end

local function try(read, fallback)
	local ok, value = pcall(read);
	if ok and value ~= nil then return value; end
	return fallback;
end

-- ------------------------------------------------------------------ the log

-- A table with a first element, or with nothing in it, is a list; any other
-- is an object, its keys in order so that one board always reads the same.
function CivvisPersonBoard.encode(value)
	local kind = type(value);
	if kind == "number" then
		if value ~= value or value == math.huge or value == -math.huge then return "null"; end
		if value == math.floor(value) then return string.format("%d", value); end
		return ((string.format("%.3f", value):gsub("%.?0+$", "")):gsub("^%-0$", "0"));
	end
	if kind == "boolean" then return tostring(value); end
	if kind == "string" then
		return '"' .. value:gsub('\\', '\\\\'):gsub('"', '\\"'):gsub("[%z\1-\31]", " ") .. '"';
	end
	if kind ~= "table" then return "null"; end
	local parts = {};
	if value[1] ~= nil or next(value) == nil then
		for index = 1, #value do parts[index] = P.encode(value[index]); end
		return "[" .. table.concat(parts, ",") .. "]";
	end
	local keys = {};
	for key in pairs(value) do keys[#keys + 1] = tostring(key); end
	table.sort(keys);
	for _, key in ipairs(keys) do
		parts[#parts + 1] = P.encode(key) .. ':' .. P.encode(value[key]);
	end
	return "{" .. table.concat(parts, ",") .. "}";
end

function CivvisPersonBoard.emit(run, kind, fields)
	fields = fields or {};
	fields.kind, fields.ctx, fields.run = kind, "person", run;
	local ok, line = pcall(P.encode, fields);
	if not ok then return false; end
	if line:find("%", 1, true) then line = line:gsub("%%", "\\u0025"); end
	return (pcall(function() Automation.Log(PREFIX .. line); end));
end

-- The game holds its latest record back until another arrives (the cover's
-- `cover_flush`): this one releases a board's last record.
function CivvisPersonBoard.flush()
	P.emit(GAME_RUN, "person_board_flush");
end

function CivvisPersonBoard.fail(where, why)
	if P.said[where] then return; end
	P.said[where] = true;
	P.emit(GAME_RUN, "person_board_error", { where = where, why = tostring(why) });
	P.flush();
end

-- ---------------------------------------------------------------- the plots

local function typeName(tableName, column, index)
	if type(index) ~= "number" or index < 0 then return nil; end
	return try(function()
		local row = GameInfo[tableName][index];
		return row and row[column] or nil;
	end, nil);
end

-- A resource the seat can see, else nil. The engine's answer and the two
-- prerequisite columns both, as `visibleResourceName` in the agent has it: for
-- Oil the engine's answer alone, since James Young shows it without Refining.
-- Asked once per resource and look (`seat.resources`).
function CivvisPersonBoard.resource(seat, player, plot)
	local index = try(function() return plot:GetResourceType(); end, -1);
	if type(index) ~= "number" or index < 0 then return nil; end
	local known = seat.resources[index];
	if known == nil then
		known = try(function()
			local row = GameInfo.Resources[index];
			local resources = player:GetResources();
			if row == nil or resources == nil or not resources:IsResourceVisible(row.Hash) then
				return false;
			end
			if row.PrereqTech ~= nil and row.ResourceType ~= "RESOURCE_OIL" then
				local tech = GameInfo.Technologies[row.PrereqTech];
				if tech == nil or not player:GetTechs():HasTech(tech.Index) then return false; end
			end
			if row.PrereqCivic ~= nil then
				local civic = GameInfo.Civics[row.PrereqCivic];
				if civic == nil or not player:GetCulture():HasCivic(civic.Index) then return false; end
			end
			return row.ResourceType;
		end, false);
		seat.resources[index] = known;
	end
	return known or nil;
end

-- This plot's own three river edges and the three its neighbours hold, as
-- `riverMask` in the agent has them: 1 W, 2 NW, 4 NE, 8 E, 16 SE, 32 SW. All
-- six are edges of this revealed plot.
function CivvisPersonBoard.rivers(plot, x, y)
	local mask = 0;
	if try(function() return plot:IsWOfRiver(); end, false) then mask = mask + 1; end
	if try(function() return plot:IsNWOfRiver(); end, false) then mask = mask + 2; end
	if try(function() return plot:IsNEOfRiver(); end, false) then mask = mask + 4; end
	local function beside(direction)
		return try(function() return Map.GetAdjacentPlot(x, y, DirectionTypes[direction]); end, nil);
	end
	local west, northwest, northeast =
		beside("DIRECTION_WEST"), beside("DIRECTION_NORTHWEST"), beside("DIRECTION_NORTHEAST");
	if west ~= nil and try(function() return west:IsWOfRiver(); end, false) then mask = mask + 8; end
	if northwest ~= nil and try(function() return northwest:IsNWOfRiver(); end, false) then
		mask = mask + 16;
	end
	if northeast ~= nil and try(function() return northeast:IsNEOfRiver(); end, false) then
		mask = mask + 32;
	end
	return mask;
end

-- What stands on a plot, read only while it is in sight: its owner and the
-- owner's city (the seat's own plots), improvement, district, wonder, road.
-- The game's own numbers; `plot` names them when a record is written.
function CivvisPersonBoard.standing(pid, plot, x, y)
	local function number(read)
		local value = try(read, -1);
		return type(value) == "number" and value or -1;
	end
	local built = {
		owner = number(function() return plot:GetOwner(); end),
		improvement = number(function() return plot:GetImprovementType(); end),
		district = number(function() return plot:GetDistrictType(); end),
		wonder = number(function() return plot:GetWonderType(); end),
		route = number(function() return plot:GetRouteType(); end),
	};
	if built.improvement >= 0 then
		built.pillaged = try(function() return plot:IsImprovementPillaged(); end, false) == true;
	end
	if built.district >= 0 then
		-- A placed district is not a built one: false has to cross.
		built.complete = try(function()
			local standing = CityManager.GetDistrictAt(x, y);
			if standing == nil then return nil; end
			return standing:IsComplete() == true;
		end, nil);
	end
	if built.owner == pid then
		built.city = try(function()
			local city = Cities.GetPlotPurchaseCity(plot);
			if city ~= nil and city:GetOwner() == pid then return city:GetID(); end
		end, nil);
	end
	built.mark = table.concat({ built.owner, built.improvement, tostring(built.pillaged),
		built.district, tostring(built.complete), built.wonder, built.route,
		tostring(built.city) }, ":");
	return built;
end

-- One plot's record: the ground, whether it is in sight, and what stands on
-- it as last read in sight (`built`, nil for a plot never seen in sight).
function CivvisPersonBoard.plot(seat, player, plot, x, y, seen, built)
	local water = try(function() return plot:IsWater(); end, false);
	local record = {
		x = x, y = y,
		t = typeName("Terrains", "TerrainType", try(function() return plot:GetTerrainType(); end, -1)),
		f = typeName("Features", "FeatureType", try(function() return plot:GetFeatureType(); end, -1)),
		r = P.resource(seat, player, plot),
		w = water,
		lk = water and try(function() return plot:IsLake(); end, nil) or nil,
		i = try(function() return plot:IsImpassable(); end, false),
		fw = try(function() return plot:IsFreshWater(); end, false),
		rv = P.rivers(plot, x, y),
		ri = try(function() return plot:IsRiver(); end, false),
		ct = typeName("Continents", "ContinentType",
			try(function() return plot:GetContinentType(); end, -1)),
		vis = seen and true or nil,
	};
	if built ~= nil then
		record.o, record.oc = built.owner, built.city;
		record.im = typeName("Improvements", "ImprovementType", built.improvement);
		record.p = built.pillaged or nil;
		record.d = typeName("Districts", "DistrictType", built.district);
		record.dc = built.complete;
		record.wo = typeName("Buildings", "BuildingType", built.wonder);
		record.rt = typeName("Routes", "RouteType", built.route);
	end
	return record;
end

-- Every plot the seat has revealed whose record changed since it was last
-- told (`whole`: every revealed plot). Returns the records, the map's size
-- and how many plots the seat has revealed.
function CivvisPersonBoard.plots(pid, seat, player, whole)
	local width, height = 0, 0;
	pcall(function() width, height = Map.GetGridSize(); end);
	local changed, revealed = {}, 0;
	if type(width) ~= "number" or type(height) ~= "number" or width <= 0 or height <= 0 then
		return changed, 0, 0, 0;
	end
	local sight = PlayersVisibility[pid];
	seat.resources = {};
	for y = 0, height - 1 do
		for x = 0, width - 1 do
			if try(function() return sight:IsRevealed(x, y); end, false) == true then
				local plot = try(function() return Map.GetPlot(x, y); end, nil);
				if plot ~= nil then
					revealed = revealed + 1;
					local key = y * width + x;
					local told = seat.told[key];
					local seen = try(function() return sight:IsVisible(x, y); end, false) == true;
					local built = told and told.built or nil;
					if seen then built = P.standing(pid, plot, x, y); end
					-- The ground can change too (a wood felled, a resource the
					-- seat has just learnt to see): both are in the mark.
					local mark = (seen and "1" or "0") .. "|" .. (built and built.mark or "") .. "|"
						.. tostring(try(function() return plot:GetFeatureType(); end, -1)) .. "|"
						.. tostring(P.resource(seat, player, plot));
					if whole or told == nil or told.mark ~= mark then
						seat.told[key] = { mark = mark, built = built };
						changed[#changed + 1] = P.plot(seat, player, plot, x, y, seen, built);
					end
				end
			end
		end
	end
	return changed, width, height, revealed;
end

-- ------------------------------------------------------ cities and units

function CivvisPersonBoard.unit(unit, theirs)
	local name = try(function() return GameInfo.Units[unit:GetUnitType()].UnitType; end, "?");
	local row = try(function() return GameInfo.Units[name]; end, nil);
	local record = {
		id = try(function() return unit:GetID(); end, nil),
		x = unit:GetX(), y = unit:GetY(),
		hp = 100 - (try(function() return unit:GetDamage(); end, 0) or 0),
		moves = try(function() return unit:GetMovesRemaining(); end, -1),
		max_moves = try(function() return unit:GetMaxMoves(); end, nil),
		combat = row ~= nil and (row.Combat or 0) or 0,
		ranged = row ~= nil and (row.RangedCombat or 0) or 0,
		fortified = try(function() return (unit:GetFortifyTurns() or 0) > 0; end, false),
		embarked = try(function() return unit:IsEmbarked(); end, nil),
	};
	-- A barbarian's or a free city's unit names its type and its player
	-- (`hostiles` in the agent's board); every other unit names its kind.
	if theirs ~= nil then record.type, record.player = name, theirs; else record.kind = name; end
	return record;
end

function CivvisPersonBoard.city(seat, pid, city, owner)
	local x, y = city:GetX(), city:GetY();
	local id = try(function() return city:GetID(); end, -1);
	local record = {
		id = id, x = x, y = y,
		name = try(function() return Locale.Lookup(city:GetName()); end, ""),
		capital = try(function() return city:IsCapital(); end, false),
		original_capital = try(function() return city:IsOriginalCapital(); end, nil),
		original_owner = try(function() return city:GetOriginalOwner(); end, nil),
	};
	-- Another player's city says its size only while its centre is in sight;
	-- in the fog, the size last seen there (1 for a city never seen).
	local key = tostring(owner) .. ":" .. tostring(id);
	if owner == pid or try(function() return PlayersVisibility[pid]:IsVisible(x, y); end, false) == true then
		seat.sizes[key] = try(function() return city:GetPopulation(); end, 1);
	end
	record.pop = seat.sizes[key] or 1;
	if owner ~= pid then return record; end
	record.districts = {};
	pcall(function()
		for _, district in city:GetDistricts():Members() do
			record.districts[#record.districts + 1] = {
				type = typeName("Districts", "DistrictType", district:GetType()),
				x = district:GetX(), y = district:GetY(),
				complete = try(function() return district:IsComplete(); end, nil),
				pillaged = try(function() return district:IsPillaged(); end, false),
			};
		end
	end);
	return record;
end

-- A player's units the seat can see: on a plot in sight and detected.
function CivvisPersonBoard.unitsOf(pid, other, theirs)
	local units = {};
	pcall(function()
		local sight = PlayersVisibility[pid];
		for _, unit in other:GetUnits():Members() do
			pcall(function()
				if sight:IsVisible(unit:GetX(), unit:GetY()) == true and sight:IsUnitVisible(unit) == true then
					units[#units + 1] = P.unit(unit, theirs);
				end
			end);
		end
	end);
	return units;
end

-- A player's cities whose centre the seat has revealed.
function CivvisPersonBoard.citiesOf(seat, pid, other, owner)
	local cities = {};
	pcall(function()
		local sight = PlayersVisibility[pid];
		for _, city in other:GetCities():Members() do
			pcall(function()
				if sight:IsRevealed(city:GetX(), city:GetY()) == true then
					cities[#cities + 1] = P.city(seat, pid, city, owner);
				end
			end);
		end
	end);
	return cities;
end

-- The seat's own cities and units, and of everyone it has met what it sees.
function CivvisPersonBoard.state(pid, seat, player)
	local state = { person_board = true, cities = {}, units = {}, rivals = {}, minors = {}, hostiles = {} };
	pcall(function()
		for _, city in player:GetCities():Members() do
			pcall(function() state.cities[#state.cities + 1] = P.city(seat, pid, city, pid); end);
		end
	end);
	pcall(function()
		for _, unit in player:GetUnits():Members() do
			pcall(function() state.units[#state.units + 1] = P.unit(unit, nil); end);
		end
	end);
	state.gold = try(function() return math.floor(player:GetTreasury():GetGoldBalance()); end, nil);
	state.faith = try(function() return math.floor(player:GetReligion():GetFaithBalance()); end, nil);
	state.science = try(function() return player:GetTechs():GetScienceYield(); end, nil);
	state.culture = try(function() return player:GetCulture():GetCultureYield(); end, nil);
	local diplomacy = try(function() return player:GetDiplomacy(); end, nil);
	local function met(id)
		return diplomacy ~= nil and try(function() return diplomacy:HasMet(id); end, false) == true;
	end
	for _, id in ipairs(try(function() return PlayerManager.GetAliveMajorIDs(); end, {})) do
		if id ~= pid and met(id) then
			local other = Players[id];
			state.rivals[#state.rivals + 1] = {
				player = id,
				civ = try(function() return PlayerConfigurations[id]:GetCivilizationTypeName(); end, ""),
				leader = try(function() return PlayerConfigurations[id]:GetLeaderTypeName(); end, ""),
				cities = P.citiesOf(seat, pid, other, id),
				units = P.unitsOf(pid, other, nil),
			};
		end
	end
	for _, minor in ipairs(try(function() return PlayerManager.GetAliveMinors(); end, {})) do
		pcall(function()
			local id = minor:GetID();
			local civ = try(function() return PlayerConfigurations[id]:GetCivilizationTypeName(); end, "");
			-- The agent's rule: the list of minors holds the barbarians too.
			if not met(id) or civ == "CIVILIZATION_BARBARIAN" then return; end
			state.minors[#state.minors + 1] = {
				player = id, civ = civ,
				cities = P.citiesOf(seat, pid, minor, id),
				units = P.unitsOf(pid, minor, nil),
			};
		end);
	end
	-- Barbarians and free cities are met by nobody: what is in sight of them.
	local function hostile(id)
		for _, unit in ipairs(P.unitsOf(pid, Players[id], id)) do
			state.hostiles[#state.hostiles + 1] = unit;
		end
	end
	for _, id in ipairs(try(function() return PlayerManager.GetAliveBarbarianIDs(); end, {})) do
		pcall(hostile, id);
	end
	for _, id in ipairs(try(function() return PlayerManager.GetAliveIDs(); end, {})) do
		pcall(function()
			local other = Players[id];
			if other ~= nil and other.IsFreeCities ~= nil and other:IsFreeCities() == true then hostile(id); end
		end);
	end
	return state;
end

-- ------------------------------------------------------------ publishing

-- Dev Playtesting has the same observer standings as the test harness.
-- install.py supplies just the two sets of readers in that install. This
-- context has no agent, and a regular person's board has neither reader.
do
	local CivvisK = { readEra = try };
	-- INSERT mirror totals
	if CivvisK.mirrorStandings then
		local function empireReaders(pid)
			-- Returns the per-player reader and the table of suzerains.
			-- INSERT public totals
		end
		function P.devStandings(pid)
			local read, suzerains = empireReaders(pid);
			return CivvisK.mirrorStandings(pid, PlayerManager.GetAliveMajorIDs(), nil, {}, read, suzerains);
		end
	end
end

-- Seconds, by the screen's clock (the one the cover and the watch stamp their
-- records with: thousandths; `Automation.GetTime()` counts whole seconds, too
-- coarse to say what a look cost); failing that, by this context's updates.
function CivvisPersonBoard.now()
	local clock = try(function() return UI.GetElapsedTime(); end, nil);
	if type(clock) == "number" then return clock; end
	return P.ticked;
end

function CivvisPersonBoard.seat(pid)
	return {
		person_board = true, is_human = true, local_player = pid,
		players = try(function() return #PlayerManager.GetAliveMajorIDs(); end, -1),
		civ = try(function() return PlayerConfigurations[pid]:GetCivilizationTypeName(); end, "?"),
		leader = try(function() return PlayerConfigurations[pid]:GetLeaderTypeName(); end, "?"),
		speed = try(function()
			return GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType;
		end, "?"),
		map = try(function() return MapConfiguration.GetScript(); end, "?"),
		max_turns = try(function() return Game.GetMaxGameTurns(); end, -1),
	};
end

-- Tell the board what changed on it. Nothing changed: nothing is written,
-- unless the turn has gone `ALIVE` seconds unsaid (a reader takes a run that
-- says nothing for long as over). Returns whether a board was written.
function CivvisPersonBoard.publish(pid, why)
	local seat = P.seats[pid];
	local player = Players[pid];
	if seat == nil or player == nil then return false; end
	local turn = try(function() return Game.GetCurrentGameTurn(); end, nil);
	if type(turn) ~= "number" then return false; end
	local run = P.run(pid);
	local now = P.now();
	local whole = seat.swept == nil or (seat.swept ~= turn and turn % P.SWEEP == 0);
	local plots, width, height, revealed = P.plots(pid, seat, player, whole);
	if width <= 0 then return false; end
	local state = P.state(pid, seat, player);
	local mark = P.encode(state);
	local rows = P.devStandings and try(function() return P.devStandings(pid); end, nil);
	if rows then mark = mark .. P.encode(rows); end
	if #plots == 0 and mark == seat.mark and seat.turn == turn then
		if now - seat.wrote >= P.ALIVE then
			seat.wrote = now;
			P.emit(run, "person_board_alive", { turn = turn });
			P.flush();
		end
		return false;
	end
	if not seat.introduced then
		seat.introduced = true;
		P.emit(run, "seat", P.seat(pid));
	end
	if seat.turn == turn then seat.frame = seat.frame + 1; else seat.turn, seat.frame = turn, 0; end
	-- The plots first, then the state that closes the board: a reader takes
	-- the newest state and every plot written before it.
	local chunks = 0;
	for first = 1, #plots, P.CHUNK do
		local chunk = {};
		for index = first, math.min(first + P.CHUNK - 1, #plots) do chunk[#chunk + 1] = plots[index]; end
		chunks = chunks + 1;
		P.emit(run, "tiles", {
			turn = turn, width = width, height = height, chunk = chunks, plots = chunk,
			-- Absent on a whole sweep, as the agent's is.
			delta = (not whole) and true or nil,
			frame = (not whole) and seat.frame or nil,
		});
	end
	if whole then seat.swept = turn; end
	state.turn, state.frame = turn, seat.frame;
	if rows then
		P.emit(run, "mirror_standings", { turn = turn, frame = seat.frame, local_player = pid, rows = rows });
	end
	P.emit(run, "state", state);
	seat.mark, seat.wrote = mark, now;
	P.emit(run, "person_board", {
		turn = turn, frame = seat.frame, why = why, whole = whole, plots = #plots,
		-- None revealed is a board nobody can draw: the sight could not be read.
		revealed = revealed, cities = #state.cities, units = #state.units,
		-- What the last look cost and how long the next waits (`look`).
		seconds = P.cost, wait = P.wait,
	});
	P.flush();
	return true;
end

-- The person whose turn it is, or nil during any other seat's.
function CivvisPersonBoard.playing()
	local pid = try(function() return Game.GetLocalPlayer(); end, nil);
	if pid ~= nil and P.seats[pid] ~= nil then return pid; end
	return nil;
end

function CivvisPersonBoard.look(why)
	local pid = P.playing();
	if pid == nil then return false; end
	local began = P.now();
	P.looked = began;
	local ok, wrote = pcall(P.publish, pid, why);
	-- A look is the game's time: one that took long is not repeated soon.
	P.cost = math.max(0, P.now() - began);
	P.wait = math.max(P.EVERY, P.cost * 100);
	if not ok then P.fail("publish", wrote); return false; end
	return wrote;
end

-- Either clock: a look, if the last was `wait` seconds ago or more.
function CivvisPersonBoard.due()
	local now = P.now();
	if P.looked ~= nil and now - P.looked < P.wait then return false; end
	P.looked = now;
	return P.look("tick");
end

function CivvisPersonBoard.tick(dt)
	P.ticked = P.ticked + (tonumber(dt) or 0);
	P.due();
end

-- ------------------------------------------------------------- arming

function CivvisPersonBoard.arm()
	if not P.on() then
		pcall(function() ContextPtr:SetHide(true); end);
		return false;
	end
	local seats = {};
	for _, pid in ipairs(cfg.HotseatHumanSeats or {}) do
		if type(pid) == "number" then
			P.seats[pid] = { told = {}, sizes = {}, resources = {}, frame = 0, wrote = P.now() };
			seats[#seats + 1] = pid;
		end
	end
	if #seats == 0 then
		pcall(function() ContextPtr:SetHide(true); end);
		return false;
	end
	local function guarded(handler)
		return function(...) pcall(handler, ...); end;
	end
	pcall(function() Events.LocalPlayerTurnBegin.Add(guarded(function() P.look("turn_begin"); end)); end);
	pcall(function() Events.LocalPlayerTurnEnd.Add(guarded(function() P.look("turn_end"); end)); end);
	pcall(function() ContextPtr:SetUpdate(guarded(P.tick)); end);
	pcall(function() Events.GameCoreEventPublishComplete.Add(guarded(P.due)); end);
	-- A context added with AddUserInterfaces is loaded hidden (InGame.lua:351-352),
	-- and a hidden context is not updated. Nothing is drawn in this one.
	pcall(function() ContextPtr:SetHide(false); end);
	local runs = {};
	for index, pid in ipairs(seats) do runs[index] = P.run(pid); end
	P.emit(GAME_RUN, "person_board_armed", { seats = seats, runs = runs, every = P.EVERY });
	P.flush();
	return true;
end

CivvisPersonBoard.arm();
