-- ★★ WATCHING THE CIVVIS SEATS PLAY (a hotseat game run with `--watch`).
--
-- Every other install hides a CIVVIS seat's turn (the cover) or lets it run at
-- the engine's pace, where a seat's whole turn is over in about a second and
-- its units all move at once. Under `HotseatWatch` the seat's agent issues one
-- action at a time (`CivvisPace` in CivvisControlAgent.lua) and this context
-- shows each of them, from the seat's own view (in hotseat the screen is
-- the playing seat's: its fog, its cities, its units):
--
--  * `Banner`: whose turn, as "Turn 23 · Hammurabi of Babylon · CIVVIS 2 (holy)".
--  * Before a frame's units move, what the frame decided that is not a unit's,
--    read off the board before and after it (`LuaEvents.CivvisWatchBatch`):
--    research, civic, government, policies, each city's production, a city
--    founded, a unit bought. One beat each, the camera on the city where there
--    is one, in the order a person plays a turn. While any is still showing,
--    `ExposedMembers.CivvisWatchBusy` holds the agent's next unit.
--  * A policy change is a `Card`: what went out and what came in, by name.
--  * Each unit action (`LuaEvents.CivvisWatchUnit`, sent `lead` seconds before
--    the agent issues it): a wide shot holds nearby moves together on AI tables.
--    The `Caption` names the action ("Archer fires on Barbarian Spearman",
--    "Settler heads for a spot 3 tiles away").
--  * `Ticker`: the seat's turn so far, newest last. ★ The only panel on screen
--    unless `HotseatWatchOneWindow` is off (`ONE_WINDOW`).
--  * The map's yield icons, on in every CIVVIS seat's turn (the operator,
--    2026-12-29), whatever the Map Options box says.
--  * `Round`: every seat's turn read the same way side by side, the person's
--    own turn included (research, civic, policies, production, cities, units
--    moved, new, lost), at the person's turn begin; with nobody at the Mac,
--    at the first seat's. The same lines go to the log (`watch_round`), where
--    `tools/hotseat_watch.py` prints them and a recording's chapters come from.
--
-- Nothing here takes a click or a key, issues an order or touches a setting:
-- it reads the board, moves the camera and draws text. A failure anywhere in
-- it is caught and the game plays on unwatched.

local cfg = CivvisControlConfig or {};
local PREFIX = "CIVVISJSON ";
local RUN = tostring(cfg.RunTag or "unset");

CivvisWatch = {
	queue = {},        -- beats still to show: { text, sub, x, y, hold, card }
	current = nil,     -- the beat on screen and its time left
	lines = {},        -- this seat's turn so far (the Ticker)
	before = {},       -- pid -> the board as a frame found it
	turnStart = {},    -- pid -> the board as its turn found it
	rounds = {},       -- turn -> pid -> that seat's turn, summed up
	shownRound = -1,   -- the last round put on screen
	roundLeft = 0,     -- seconds the Round panel has left
	clock = 0,
	seat = nil,        -- the CIVVIS seat whose turn is on screen
	mine = nil,        -- the person's turn: { pid, last board, seconds since read }
	pending = nil,     -- a frame whose board is still to be read (`settle`)
	MAX_LINES = 12,
};
local W = CivvisWatch;

function CivvisWatch.on()
	return cfg.HotseatWatch == true and cfg.Hotseat == true;
end

-- ------------------------------------------------------------------ the log

function CivvisWatch.field(value)
	local kind = type(value);
	if kind == "number" then
		if value ~= value or value == math.huge or value == -math.huge then return "null"; end
		return (string.format("%.3f", value):gsub("%.?0+$", ""));
	end
	if kind == "boolean" then return tostring(value); end
	if kind == "table" then
		local parts = {};
		for _, item in ipairs(value) do parts[#parts + 1] = W.field(item); end
		return "[" .. table.concat(parts, ",") .. "]";
	end
	if value == nil then return "null"; end
	local text = tostring(value):gsub('\\', '\\\\'):gsub('"', '\\"'):gsub("[%z\1-\31]", " ");
	return '"' .. text .. '"';
end

function CivvisWatch.report(kind, fields)
	local parts = { string.format('"kind":"%s","ctx":"watch","run":"%s"', kind, RUN) };
	-- The game's own clock, so a recording can place the record on its frames
	-- (the relay's stamp is one per read pass).
	local okClock, ui = pcall(function() return UI.GetElapsedTime(); end);
	if okClock and type(ui) == "number" then parts[#parts + 1] = '"ui":' .. W.field(ui); end
	for _, pair in ipairs(fields or {}) do
		if pair ~= nil then
			parts[#parts + 1] = string.format('"%s":%s', pair[1], W.field(pair[2]));
		end
	end
	local line = PREFIX .. "{" .. table.concat(parts, ",") .. "}";
	if line:find("%", 1, true) then line = line:gsub("%%", "\\u0025"); end
	pcall(function() Automation.Log(line); end);
	-- The game holds its latest record back until another arrives (the cover's
	-- `cover_flush`): this one releases it.
	pcall(function()
		Automation.Log(PREFIX .. string.format('{"kind":"watch_flush","ctx":"watch","run":"%s"}', RUN));
	end);
end

-- ---------------------------------------------------------------- the names

function CivvisWatch.lookup(key)
	if key == nil or key == "" then return ""; end
	local ok, text = pcall(function() return Locale.Lookup(key); end);
	if ok and type(text) == "string" and text ~= "" then return text; end
	return tostring(key);
end

-- A row of a GameInfo table by index, type name or hash (GameInfo answers all three).
function CivvisWatch.info(tableName, key)
	if key == nil or key == -1 then return nil; end
	local row = nil;
	pcall(function() row = GameInfo[tableName][key]; end);
	return row;
end

function CivvisWatch.infoName(tableName, key)
	local row = W.info(tableName, key);
	if row == nil or row.Name == nil then return nil; end
	return W.lookup(row.Name);
end

-- What a build queue's hash names: a unit, a building, a district or a project.
function CivvisWatch.productionName(hash)
	if hash == nil or hash == 0 or hash == -1 then return nil; end
	for _, tableName in ipairs({ "Units", "Buildings", "Districts", "Projects" }) do
		local name = W.infoName(tableName, hash);
		if name ~= nil then return name; end
	end
	return nil;
end

function CivvisWatch.seatName(pid)
	local config = nil;
	pcall(function() config = PlayerConfigurations[pid]; end);
	local leader, civ, player = "", "", "";
	if config ~= nil then
		pcall(function() leader = W.lookup(config:GetLeaderName()); end);
		pcall(function() civ = W.lookup(config:GetCivilizationShortDescription()); end);
		pcall(function() player = tostring(config:GetPlayerName() or ""); end);
	end
	local names = cfg.HotseatNames or {};
	local seat = names[tostring(pid)] or names[pid];
	if seat == nil or seat == "" then seat = player; end
	return leader, civ, seat;
end

function CivvisWatch.shortName(pid)
	if W.isPerson(pid) then
		local name = tostring(cfg.HotseatPersonName or "");
		return name ~= "" and name or "You";
	end
	local leader, civ, seat = W.seatName(pid);
	if civ ~= "" then return civ; end
	if leader ~= "" then return leader; end
	return seat ~= "" and seat or ("Seat " .. tostring(pid));
end

local function listed(list, pid)
	for _, seat in ipairs(list or {}) do
		if tonumber(seat) == tonumber(pid) then return true; end
	end
	return false;
end

function CivvisWatch.isPerson(pid)
	return listed(cfg.HotseatHumanSeats, pid);
end

function CivvisWatch.isCivvis(pid)
	return listed(cfg.HotseatSeats, pid);
end

function CivvisWatch.unitName(pid, unitId)
	local name = nil;
	pcall(function()
		local unit = Players[pid]:GetUnits():FindID(unitId);
		name = W.infoName("Units", unit:GetUnitType());
	end);
	return name or "Unit";
end

-- What stands on a plot, as the caption names a target.
function CivvisWatch.targetName(pid, x, y)
	if x == nil or y == nil or x < 0 or y < 0 then return nil; end
	local name = nil;
	pcall(function()
		local city = Cities.GetCityInPlot(x, y);
		if city ~= nil then name = W.lookup(city:GetName()); end
	end);
	if name ~= nil then return name; end
	pcall(function()
		for _, unit in ipairs(Units.GetUnitsInPlotLayerID(x, y, MapLayers.ANY) or {}) do
			local owner = unit:GetOwner();
			if owner ~= pid then
				local unitName = W.infoName("Units", unit:GetUnitType()) or "unit";
				local barbarian = false;
				pcall(function() barbarian = Players[owner]:IsBarbarian() == true; end);
				if barbarian then
					name = "Barbarian " .. unitName;
				else
					local _, civ = W.seatName(owner);
					name = civ ~= "" and (civ .. " " .. unitName) or unitName;
				end
				return;
			end
		end
	end);
	return name;
end

function CivvisWatch.distance(x1, y1, x2, y2)
	local d = nil;
	pcall(function() d = Map.GetPlotDistance(x1, y1, x2, y2); end);
	if type(d) ~= "number" then
		d = math.max(math.abs((x1 or 0) - (x2 or 0)), math.abs((y1 or 0) - (y2 or 0)));
	end
	return d;
end

-- A unit order as a person would say it. Verbs are the order grammar's
-- (`civvis_orders`); an unknown one is read out as it is spelt.
CivvisWatch.VERBS = {
	FORTIFY = "fortifies", SKIP_TURN = "holds its ground", SKIP = "holds its ground",
	SLEEP = "sleeps", ALERT = "stands guard", HEAL = "heals", WAKE = "wakes", FOUND_CITY = "founds a city",
	PILLAGE = "pillages", EXPLORE = "explores", UPGRADE = "upgrades", DELETE = "is disbanded",
	SWAP = "swaps places", CAPTURE = "captures", SPREAD_RELIGION = "spreads its religion",
	TOURISM_BOMB = "plays a concert", REBASE = "rebases", PATROL = "patrols",
	EMBARK = "embarks", DISEMBARK = "lands", CLEAR = "clears the land", HARVEST = "harvests",
	REMOVE_FEATURE = "clears the land", BUILD_IMPROVEMENT = "builds an improvement",
	BUILD = "builds an improvement", REPAIR = "repairs", TRADE_ROUTE = "starts a trade route",
	MAKE_TRADE_ROUTE = "starts a trade route", ACTIVATE = "is activated",
	GREAT_PERSON = "is activated", EVANGELIZE = "evangelizes a belief", RETIRE = "retires",
	CONDEMN = "condemns a heretic", PROMOTE = "is promoted", COASTAL_RAID = "raids the coast",
	WMD_STRIKE = "launches a strike", AIR_ATTACK = "strikes", DEPLOY = "deploys",
	FORM_CORPS = "forms a corps", FORM_ARMY = "forms an army", ENTER_FORMATION = "joins a formation",
	ACTIVATE_GREAT_PERSON = "is activated", CLEAR_CONTAMINATION = "clears the fallout",
	TELEPORT_TO_CITY = "moves to another city",
}

-- The agent's `CivvisPace.QUIET`: shown in passing.
CivvisWatch.QUIET = { FORTIFY = true, SKIP_TURN = true, SKIP = true, SLEEP = true, ALERT = true,
	HEAL = true, WAKE = true };

function CivvisWatch.say(pid, unitId, verb, ux, uy, tx, ty)
	local unit = W.unitName(pid, unitId);
	verb = tostring(verb or "");
	local target = W.targetName(pid, tx, ty);
	if verb == "MOVE_TO" then
		local far = (ux ~= nil and tx ~= nil and tx >= 0) and W.distance(ux, uy, tx, ty) or nil;
		if target ~= nil then return unit .. " heads for " .. target; end
		if far ~= nil and far > 0 then
			return unit .. " moves " .. far .. (far == 1 and " tile" or " tiles");
		end
		return unit .. " moves";
	end
	if verb == "ATTACK" then return unit .. " attacks " .. (target or "the enemy"); end
	if verb == "RANGE_ATTACK" then return unit .. " fires on " .. (target or "the enemy"); end
	-- `IMPROVE:IMPROVEMENT_FARM`: the order names what is built.
	local order, what = verb:match("^([A-Z_]+):(IMPROVEMENT_[A-Z0-9_]+)$");
	if order == "IMPROVE" or order == "REMOVE_IMPROVEMENT" then
		local name = W.infoName("Improvements", what)
			or string.lower((what:gsub("^IMPROVEMENT_", ""):gsub("_", " ")));
		return unit .. (order == "IMPROVE" and " builds " or " removes ")
			.. (name:match("^[AEIOUaeiou]") and "an " or "a ") .. name;
	end
	local said = W.VERBS[verb] or W.VERBS[verb:match("^([A-Z_]+):") or ""];
	if said == nil then said = string.lower((verb:gsub("_", " "))); end
	return unit .. " " .. said;
end

-- ------------------------------------------------------------- the board

-- Everything a turn can change that is not a unit's order, for one player.
function CivvisWatch.snapshot(pid)
	local player = nil;
	pcall(function() player = Players[pid]; end);
	if player == nil then return nil; end
	local s = { research = -1, civic = -1, gov = -1, slots = {}, cities = {}, units = {} };
	pcall(function() s.research = player:GetTechs():GetResearchingTech(); end);
	pcall(function() s.civic = player:GetCulture():GetProgressingCivic(); end);
	pcall(function() s.gov = player:GetCulture():GetCurrentGovernment(); end);
	pcall(function()
		local culture = player:GetCulture();
		for i = 0, culture:GetNumPolicySlots() - 1 do s.slots[#s.slots + 1] = culture:GetSlotPolicy(i); end
	end);
	pcall(function()
		for _, city in player:GetCities():Members() do
			local entry = { name = W.lookup(city:GetName()), x = city:GetX(), y = city:GetY(), build = 0 };
			pcall(function() entry.build = city:GetBuildQueue():GetCurrentProductionTypeHash(); end);
			s.cities[city:GetID()] = entry;
		end
	end);
	pcall(function()
		for _, unit in player:GetUnits():Members() do
			s.units[unit:GetID()] = { kind = unit:GetUnitType(), x = unit:GetX(), y = unit:GetY() };
		end
	end);
	-- Diplomacy and faith, read the same way: who it is at war with, its envoys
	-- in each city-state, its pantheon and religion, its gold and faith.
	s.wars, s.envoys = {}, {};
	pcall(function()
		local diplomacy = player:GetDiplomacy();
		for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
			if other ~= pid and diplomacy:IsAtWarWith(other) then s.wars[other] = true; end
		end
	end);
	pcall(function()
		for _, cs in ipairs(PlayerManager.GetAliveMinorIDs()) do
			local n = Players[cs]:GetInfluence():GetTokensReceived(pid);
			if type(n) == "number" and n > 0 then s.envoys[cs] = n; end
		end
	end);
	pcall(function() s.pantheon = player:GetReligion():GetPantheon(); end);
	pcall(function() s.religion = player:GetReligion():GetReligionTypeCreated(); end);
	pcall(function() s.gold = player:GetTreasury():GetGoldBalance(); end);
	pcall(function() s.faith = player:GetReligion():GetFaithBalance(); end);
	return s;
end

-- What changed between two boards in diplomacy and faith, as beat texts.
function CivvisWatch.diplomacyChanges(a, b)
	local said = {};
	local function civ(other)
		local _, name = W.seatName(other);
		return name ~= "" and name or ("player " .. tostring(other));
	end
	local others = {};
	for other in pairs(b.wars or {}) do others[#others + 1] = other; end
	table.sort(others);
	for _, other in ipairs(others) do
		if not (a.wars or {})[other] then said[#said + 1] = "Declares war on " .. civ(other); end
	end
	others = {};
	for other in pairs(a.wars or {}) do others[#others + 1] = other; end
	table.sort(others);
	for _, other in ipairs(others) do
		if not (b.wars or {})[other] then said[#said + 1] = "Makes peace with " .. civ(other); end
	end
	others = {};
	for cs in pairs(b.envoys or {}) do others[#others + 1] = cs; end
	table.sort(others);
	for _, cs in ipairs(others) do
		local more = (b.envoys[cs] or 0) - ((a.envoys or {})[cs] or 0);
		if more > 0 then
			said[#said + 1] = string.format("Sends %s to %s", more == 1 and "an envoy" or (more .. " envoys"), civ(cs));
		end
	end
	if b.pantheon ~= nil and b.pantheon ~= a.pantheon and b.pantheon >= 0 then
		said[#said + 1] = "Founds a pantheon: " .. (W.infoName("Beliefs", b.pantheon) or "a belief");
	end
	if b.religion ~= nil and b.religion ~= a.religion and b.religion >= 0 then
		said[#said + 1] = "Founds a religion: " .. (W.infoName("Religions", b.religion) or "a religion");
	end
	for _, pair in ipairs({ { "gold", "gold" }, { "faith", "faith" } }) do
		local was, now = a[pair[1]], b[pair[1]];
		if type(was) == "number" and type(now) == "number" and was - now >= 1 then
			said[#said + 1] = string.format("Spends %d %s", math.floor(was - now + 0.5), pair[2]);
		end
	end
	return said;
end

-- The policies one board has and the other has not, by name.
local function policyNames(slots, other)
	local count = {};
	for _, id in ipairs(other or {}) do count[id] = (count[id] or 0) + 1; end
	local names = {};
	for _, id in ipairs(slots or {}) do
		if id ~= nil and id >= 0 then
			if (count[id] or 0) > 0 then
				count[id] = count[id] - 1;
			else
				names[#names + 1] = W.infoName("Policies", id) or ("policy " .. tostring(id));
			end
		end
	end
	table.sort(names);
	return names;
end

-- What changed between two boards of the same player, as beats in the order a
-- person plays a turn: the choices first, then the cities, then what was bought.
function CivvisWatch.changes(pid, a, b)
	local beats = {};
	if a == nil or b == nil then return beats; end
	local function add(text, x, y, card)
		beats[#beats + 1] = { text = text, x = x, y = y, card = card };
	end
	if b.research ~= a.research and b.research ~= nil and b.research >= 0 then
		add("Research: " .. (W.infoName("Technologies", b.research) or "a technology"));
	end
	if b.civic ~= a.civic and b.civic ~= nil and b.civic >= 0 then
		add("Civic: " .. (W.infoName("Civics", b.civic) or "a civic"));
	end
	if b.gov ~= a.gov and b.gov ~= nil and b.gov >= 0 then
		local was = W.infoName("Governments", a.gov);
		local now = W.infoName("Governments", b.gov) or "a new government";
		add("New government: " .. now, nil, nil, {
			title = "Government", out = { was or "none" }, into = { now } });
	end
	local out, into = policyNames(a.slots, b.slots), policyNames(b.slots, a.slots);
	if #out > 0 or #into > 0 then
		local text = "Policies: ";
		if #out > 0 and #into > 0 then
			text = text .. "out " .. table.concat(out, ", ") .. "; in " .. table.concat(into, ", ");
		elseif #into > 0 then
			text = text .. "slots " .. table.concat(into, ", ");
		else
			text = text .. "takes out " .. table.concat(out, ", ");
		end
		add(text, nil, nil, { title = "Policies", out = out, into = into });
	end
	local ids = {};
	for id in pairs(b.cities) do ids[#ids + 1] = id; end
	table.sort(ids);
	for _, id in ipairs(ids) do
		local city, was = b.cities[id], a.cities[id];
		if was == nil then
			add("Founds " .. city.name, city.x, city.y);
		end
		if city.build ~= nil and city.build ~= 0 and (was == nil or was.build ~= city.build) then
			local item = W.productionName(city.build);
			if item ~= nil then add(city.name .. " builds " .. item, city.x, city.y); end
		end
	end
	local fresh = {};
	for id, unit in pairs(b.units) do
		if a.units[id] == nil then fresh[#fresh + 1] = { id = id, unit = unit }; end
	end
	table.sort(fresh, function(p, q) return p.id < q.id; end);
	for _, item in ipairs(fresh) do
		add("New " .. (W.infoName("Units", item.unit.kind) or "unit"), item.unit.x, item.unit.y);
	end
	for _, line in ipairs(W.diplomacyChanges(a, b)) do add(line); end
	return beats;
end

function CivvisWatch.spends(kind)
	local row = W.info("Units", kind);
	local name = tostring(row ~= nil and row.UnitType or "");
	return name == "UNIT_SETTLER" or name == "UNIT_BUILDER" or name == "UNIT_MILITARY_ENGINEER"
		or name == "UNIT_MISSIONARY" or name == "UNIT_APOSTLE" or name == "UNIT_TRADER";
end

-- Units that moved or were lost between two boards: the person's own moves,
-- which no agent announces, said the way a CIVVIS unit's are.
function CivvisWatch.moves(pid, a, b)
	local said = {};
	if a == nil or b == nil then return said; end
	local ids = {};
	for id in pairs(a.units) do ids[#ids + 1] = id; end
	table.sort(ids);
	for _, id in ipairs(ids) do
		local was, now = a.units[id], b.units[id];
		local name = W.infoName("Units", was.kind) or "Unit";
		if now == nil then
			-- A Settler that founds and a Builder that spends its last charge go
			-- by design; the city and the improvement are said elsewhere.
			if not W.spends(was.kind) then
				said[#said + 1] = { text = name .. " is gone", x = was.x, y = was.y };
			end
		elseif now.x ~= was.x or now.y ~= was.y then
			local target = W.targetName(pid, now.x, now.y);
			local far = W.distance(was.x, was.y, now.x, now.y);
			said[#said + 1] = { text = target ~= nil and (name .. " reaches " .. target)
				or (name .. " moves " .. far .. (far == 1 and " tile" or " tiles")), x = now.x, y = now.y };
		end
	end
	return said;
end

-- One seat's whole turn, summed up the same way for a person and for CIVVIS.
function CivvisWatch.summary(pid, turn, a, b)
	local s = { pid = pid, turn = turn, name = W.shortName(pid), person = W.isPerson(pid),
		moved = 0, new = 0, lost = 0, used = 0, founded = {}, builds = {}, out = {}, into = {} };
	if a == nil or b == nil then return s; end
	s.research = W.infoName("Technologies", b.research);
	s.civic = W.infoName("Civics", b.civic);
	if b.gov ~= a.gov then s.gov = W.infoName("Governments", b.gov); end
	s.out, s.into = policyNames(a.slots, b.slots), policyNames(b.slots, a.slots);
	for id, unit in pairs(b.units) do
		local was = a.units[id];
		if was == nil then
			s.new = s.new + 1;
		elseif was.x ~= unit.x or was.y ~= unit.y then
			s.moved = s.moved + 1;
		end
	end
	for id in pairs(a.units) do
		-- A Settler that founds, a Builder's last charge: used, not lost.
		if b.units[id] == nil then
			if W.spends(a.units[id].kind) then s.used = s.used + 1; else s.lost = s.lost + 1; end
		end
	end
	local ids = {};
	for id in pairs(b.cities) do ids[#ids + 1] = id; end
	table.sort(ids);
	for _, id in ipairs(ids) do
		local city, was = b.cities[id], a.cities[id];
		if was == nil then s.founded[#s.founded + 1] = city.name; end
		if city.build ~= nil and city.build ~= 0 and (was == nil or was.build ~= city.build) then
			local item = W.productionName(city.build);
			if item ~= nil then s.builds[#s.builds + 1] = city.name .. ": " .. item; end
		end
	end
	s.diplomacy = W.diplomacyChanges(a, b);
	return s;
end

-- One line of the Round panel.
function CivvisWatch.summaryLine(s)
	local parts = {};
	if s.research ~= nil then parts[#parts + 1] = "researching " .. s.research; end
	if s.civic ~= nil then parts[#parts + 1] = "civic " .. s.civic; end
	if s.gov ~= nil then parts[#parts + 1] = "government " .. s.gov; end
	if #s.into > 0 or #s.out > 0 then
		parts[#parts + 1] = "policies in: " .. (#s.into > 0 and table.concat(s.into, ", ") or "none")
			.. (#s.out > 0 and ("; out: " .. table.concat(s.out, ", ")) or "");
	end
	if #s.founded > 0 then parts[#parts + 1] = "founded " .. table.concat(s.founded, ", "); end
	if #s.builds > 0 then parts[#parts + 1] = "builds " .. table.concat(s.builds, ", "); end
	for _, line in ipairs(s.diplomacy or {}) do parts[#parts + 1] = string.lower(string.sub(line, 1, 1)) .. string.sub(line, 2); end
	local units = string.format("units: %d moved, %d new, %d lost", s.moved, s.new, s.lost);
	if s.used > 0 then units = units .. string.format(", %d used", s.used); end
	parts[#parts + 1] = units;
	return s.name .. ": " .. table.concat(parts, " · ");
end

-- ------------------------------------------------------------- the screen

-- ONE CIVVIS WINDOW (the operator, 2026-12-29: "show one and only one civvis
-- window while running civ games"): the list on the right is the only panel. Its
-- head says whose turn it is, and every action, city choice and policy change is
-- a line in it, so nothing the other panels said is lost. `--watch-all-panels`
-- brings the banner, the caption, the card and the round panel back.
local ONE_WINDOW = cfg.HotseatWatchOneWindow == true;
local function show(name, on)
	if ONE_WINDOW and name ~= "Ticker" then on = false; end
	pcall(function() Controls[name]:SetHide(not on); end);
end
local function text(name, value)
	pcall(function() Controls[name]:SetText(value or ""); end);
end

-- A box sized to its text, so a short round or a short turn so far covers no
-- more of the map than it needs (the first live table's round panel was a
-- fixed 300 high for three lines).
local function fit(box, back, label, top, bottom, low, high)
	pcall(function()
		local h = top + Controls[label]:GetSizeY() + bottom;
		h = math.max(low, math.min(high, h));
		Controls[box]:SetSizeY(h);
		Controls[back]:SetSizeY(h);
	end);
end

-- The card's two columns side by side: as tall as the longer one (a one-name
-- change was a 240-high card with one line in it, live 12-03).
local function fitCard()
	pcall(function()
		local h = math.max(Controls.CardOut:GetSizeY(), Controls.CardIn:GetSizeY());
		h = math.max(140, math.min(420, 88 + h + 28));
		Controls.Card:SetSizeY(h);
		Controls.CardBack:SetSizeY(h);
	end);
end

-- A column with no names says why: a policy put in an empty slot took nothing
-- out, and one taken out left its slot empty.
function CivvisWatch.cardColumn(names, none)
	if names ~= nil and #names > 0 then return table.concat(names, "[NEWLINE]"); end
	return none;
end

-- No change to a person's camera. On a recorded AI table, use the inner
-- 11 x 7 plots for movement, leaving the edges for the ticker and minimap.
-- CameraManager.lua:48 passes zoom to LookAtPlot. Leave its normal pan on.
local regional = W.on() and type(cfg.HotseatHumanSeats) == "table" and #cfg.HotseatHumanSeats == 0;
local WIDE = 0.84;
local function across(x, origin)
	local d = x - origin;
	if W.wrapWidth then d = (d + W.wrapWidth / 2) % W.wrapWidth - W.wrapWidth / 2; end
	return d;
end

local function inside(cx, cy, x, y)
	return math.abs(across(x, cx)) <= 5 and math.abs(y - cy) <= 3;
end

local function readWrap()
	if W.wrapWidth == nil then
		pcall(function()
			local width = Map.GetGridSize();
			W.wrapWidth = width > 1 and Map.GetPlotDistance(0, 0, width - 1, 0) == 1 and width or false;
		end);
	end
end

-- Consecutive city choices and purchases are already known. Frame the
-- ones that fit together without changing the order or length of a beat.
local function beatCenter(beat)
	if not regional or not beat.x or not beat.y or #W.queue == 0 then return; end
	readWrap();
	local left, right, low, high = 0, 0, beat.y, beat.y;
	for _, nextBeat in ipairs(W.queue) do
		if nextBeat.pid ~= beat.pid or nextBeat.turn ~= beat.turn or not nextBeat.x or not nextBeat.y
				or nextBeat.x < 0 or nextBeat.y < 0 then break; end
		local d = across(nextBeat.x, beat.x);
		local l, r = math.min(left, d), math.max(right, d);
		local b, t = math.min(low, nextBeat.y), math.max(high, nextBeat.y);
		if r - l > 10 or t - b > 6 then break; end
		left, right, low, high = l, r, b, t;
	end
	local x = beat.x + math.floor((left + right) / 2);
	if W.wrapWidth then x = x % W.wrapWidth; end
	return x, math.floor((low + high) / 2);
end

function CivvisWatch.look(x, y, tx, ty, cx, cy)
	if x == nil or y == nil or x < 0 or y < 0 then return false; end
	if not regional then return pcall(function() UI.LookAtPlot(x, y); end); end
	readWrap();
	if not tx or not ty or tx < 0 or ty < 0 then tx, ty = x, y; end
	local dx, dy = across(tx, x), ty - y;
	-- Very long journeys start on the unit. onGo follows the destination.
	if math.abs(dx) > 10 or math.abs(dy) > 6 then tx, ty, dx, dy = x, y, 0, 0; end
	local function covers(ax, ay)
		return ax and ay and inside(ax, ay, x, y) and inside(ax, ay, tx, ty);
	end
	-- The game can pan on its own at combat or when a unit is selected.
	-- Read back the focus before trusting an old aim (Automation_ObserverCamera.lua:381).
	local view = W.view;
	if view and covers(view.x, view.y) then
		local ok, ax, ay, zoom = pcall(function()
			local wx, wy = UI.GetMapLookAtWorldTarget();
			local px, py = UI.GetPlotCoordFromWorld(wx, wy);
			return px, py, UI.GetMapZoom();
		end);
		if not ok or not ax or not ay or (covers(ax, ay) and (not zoom or math.abs(zoom - WIDE) <= 0.06)) then
			return true;
		end
	end
	-- The unit may already have moved since the batch was planned.
	if not covers(cx, cy) then
		cx, cy = x + math.floor(dx / 2), y + math.floor(dy / 2);
		if W.wrapWidth then cx = cx % W.wrapWidth; end
	end
	local ok = pcall(function() UI.LookAtPlot(cx, cy, WIDE); end);
	if ok then
		W.view = { x = cx, y = cy };
		W.report("watch_camera", { { "pid", W.localPlayer() }, { "turn", W.turn() },
			{ "center", { cx, cy } }, { "zoom", WIDE } });
	else
		W.view = nil;
		return pcall(function() UI.LookAtPlot(x, y); end);
	end
	return true;
end

-- A deal can give way to a research popup while units are already queued.
-- Leave both screens to the game's usual handlers. Only the watched seat
-- waits, for at most four seconds in all this turn, even if a screen sticks.
-- Expansion2/UI/Replacements/InGame.xml names these three contexts.
local mapScreens = { "/InGame/DiplomacyActionView", "/InGame/DiplomacyDealView",
	"/InGame/TechCivicCompletedPopup" };
local MAX_COVER_SECONDS = 4;
local function screenVisible(path)
	local screen = ContextPtr:LookUpControl(path);
	return screen ~= nil and screen:IsHidden() == false;
end
local function mapCovered(dt)
	if W.coverSeconds == nil or W.coverSeconds >= MAX_COVER_SECONDS then return false; end
	for _, path in ipairs(mapScreens) do
		local ok, visible = pcall(screenVisible, path);
		if ok and visible then
			W.coverSeconds = math.min(MAX_COVER_SECONDS, W.coverSeconds + dt);
			return W.coverSeconds < MAX_COVER_SECONDS;
		end
	end
	return false;
end

function CivvisWatch.publishBusy()
	local busy = W.covered == true or W.current ~= nil or #W.queue > 0 or W.pending ~= nil;
	pcall(function() ExposedMembers.CivvisWatchBusy = busy; end);
	-- The agent trusts the flag only while this frame clock moves (`CivvisPace.busy`).
	pcall(function() ExposedMembers.CivvisWatchSeen = UI.GetElapsedTime(); end);
	return busy;
end

function CivvisWatch.addLine(line)
	W.lines[#W.lines + 1] = "- " .. line;
	while #W.lines > W.MAX_LINES do table.remove(W.lines, 1); end
	local lines = table.concat(W.lines, "[NEWLINE]");
	text("TickerText", W.player ~= nil and (W.player .. "[NEWLINE]" .. lines) or lines);
	fit("Ticker", "TickerBack", "TickerText", 34, 12, 60, 420);
	show("Ticker", true);
end

function CivvisWatch.caption(main, sub)
	text("CaptionText", main);
	text("CaptionSub", sub or "");
	show("Caption", true);
end

-- How long a beat stays: the pace of an action, a card twice that.
function CivvisWatch.hold(card)
	local base = tonumber(cfg.HotseatWatchBeatSeconds)
		or math.max(0.8, math.min(2.2, tonumber(cfg.HotseatWatchPace) or 1.5));
	return card and math.max(2.5, base * 2) or base;
end

function CivvisWatch.startBeat(beat)
	W.current = { beat = beat, left = beat.hold or W.hold(beat.card ~= nil) };
	if beat.card ~= nil then
		text("CardTitle", beat.card.title .. " · " .. W.shortName(beat.pid));
		local into = beat.card.into or {};
		text("CardOut", W.cardColumn(beat.card.out,
			#into > 1 and "(" .. #into .. " empty slots)" or "(an empty slot)"));
		text("CardIn", W.cardColumn(into, "(left empty)"));
		fitCard();
		show("Card", true);
	end
	W.caption(beat.text, W.shortName(beat.pid));
	W.look(beat.x, beat.y, nil, nil, beatCenter(beat));
	W.addLine(beat.text);
	W.report("watch_beat", { { "pid", beat.pid }, { "turn", beat.turn }, { "text", beat.text },
		beat.card ~= nil and { "card", beat.card.title } or nil });
end

-- The person's turn, read once a second (`HotseatWatchMine`, on unless false):
-- what they did, listed in the Ticker in the words a CIVVIS seat's turn gets,
-- and logged as `watch_beat` with `mine`, so a turn reads the same for both.
function CivvisWatch.readMine(dt)
	local m = W.mine;
	if m == nil then return; end
	m.since = m.since + dt;
	if m.since < 1 then return; end
	m.since = 0;
	local now = W.snapshot(m.pid);
	if now == nil then return; end
	local lines = {};
	for _, beat in ipairs(W.changes(m.pid, m.last, now)) do lines[#lines + 1] = beat.text; end
	for _, move in ipairs(W.moves(m.pid, m.last, now)) do lines[#lines + 1] = move.text; end
	m.last = now;
	for _, line in ipairs(lines) do
		W.addLine(line);
		W.report("watch_beat", { { "pid", m.pid }, { "turn", W.turn() }, { "text", line }, { "mine", true } });
	end
end

-- A seat change goes back to the "Default" lens (SelectedUnit.lua:407-422),
-- which drops the yield icons even with "Show Yield Icons" ticked: ticked in one
-- seat's turn of Series 5 Game 8, they were gone in the next seat's. So the layer
-- is looked at twice a second and put back. The person's own turn is left alone.
local YIELDS_EVERY = 0.5;
function CivvisWatch.showYields(dt)
	W.yieldsIn = (W.yieldsIn or 0) - dt;
	if W.seat == nil or W.yieldsIn > 0 then return; end
	W.yieldsIn = YIELDS_EVERY;
	local layer = UILens.CreateLensLayerHash("Yield_Icons");
	if not UILens.IsLayerOn(layer) then UILens.ToggleLayerOn(layer); end
end

function CivvisWatch.tick(dt)
	dt = math.max(0, math.min(tonumber(dt) or 0, 0.5));
	W.clock = W.clock + dt;
	pcall(W.showYields, dt);
	pcall(W.readMine, dt);
	pcall(W.settle, false);
	if W.roundLeft > 0 then
		W.roundLeft = W.roundLeft - dt;
		if W.roundLeft <= 0 then show("Round", false); end
	end
	-- Keep reading the board above. Reserve each caption's dwell for the map.
	local wasCovered = W.covered;
	W.covered = mapCovered(dt);
	if W.covered then W.publishBusy(); return; end
	if wasCovered and W.coverSeconds < MAX_COVER_SECONDS and W.view then
		-- A popup during a unit's lead may have moved the camera.
		W.look(W.view.x, W.view.y);
	end
	if W.current ~= nil then
		W.current.left = W.current.left - dt;
		if W.current.left > 0 then W.publishBusy(); return; end
		if W.current.beat.card ~= nil then show("Card", false); end
		W.current = nil;
	end
	local beat = table.remove(W.queue, 1);
	if beat ~= nil then W.startBeat(beat); end
	W.publishBusy();
end

-- ------------------------------------------------------------- the agent's

-- `CivvisPace.batch`: the board before a frame, then what the frame changed.
-- What a frame sent lands a moment later: the game applies a request on its
-- own next update, so the board read the instant the frame ends still shows
-- the old research, the old production, the city not yet founded (measured on
-- the first live table: every frame's beats came out empty). The board is read
-- `HotseatWatchSettle` seconds after the frame (0.6), and once more as long
-- again if nothing had landed yet. The units wait meanwhile (busy), so the
-- frame's choices are still shown before the first unit moves.
function CivvisWatch.onBatch(pid, phase, turn)
	if phase == "before" then
		if W.pending ~= nil then W.settle(true); end
		if W.before[pid] == nil then W.before[pid] = W.snapshot(pid); end
		return;
	end
	local before = W.before[pid];
	W.before[pid] = nil;
	if before == nil then return; end
	local wait = math.max(0, tonumber(cfg.HotseatWatchSettle) or 0.6);
	W.pending = { pid = pid, turn = turn, before = before, due = W.clock + wait, wait = wait, tries = 0 };
	-- Busy from this moment: the agent's next tick must already see it.
	W.publishBusy();
end

-- Reads the board a frame left (at once with `force`) and queues its beats.
function CivvisWatch.settle(force)
	local p = W.pending;
	if p == nil then return; end
	if not force and W.clock < p.due then return; end
	local beats = W.changes(p.pid, p.before, W.snapshot(p.pid));
	if #beats == 0 and not force and p.tries < 1 then
		p.tries = p.tries + 1;
		p.due = W.clock + p.wait;
		return;
	end
	W.pending = nil;
	for _, beat in ipairs(beats) do
		beat.pid, beat.turn = p.pid, p.turn;
		W.queue[#W.queue + 1] = beat;
	end
end

-- `CivvisPace.holds`: this unit acts next. Put its move in view.
function CivvisWatch.onUnit(pid, unitId, verb, ux, uy, tx, ty, _, nth, planned, cx, cy)
	local line = W.say(pid, unitId, verb, ux, uy, tx, ty);
	local sub = W.shortName(pid);
	if tonumber(nth) ~= nil and tonumber(planned) ~= nil and tonumber(planned) > 0 then
		sub = sub .. string.format(" · action %d of %d", tonumber(nth), math.max(tonumber(nth), tonumber(planned)));
	end
	-- A unit that only stands (fortifies, holds, sleeps, heals) is listed,
	-- not looked at: the camera stays on the action before it.
	if not W.QUIET[tostring(verb)] then
		W.caption(line, sub);
		W.look(ux, uy, tx, ty, cx, cy);
	end
	W.addLine(line);
	-- The plot it starts from is `from`: `at` is the clock key of the cover's
	-- records, which the recording's calibration reads.
	W.report("watch_action", { { "pid", pid }, { "turn", W.turn() }, { "unit", unitId }, { "verb", verb },
		{ "from", { ux, uy } }, { "to", { tx, ty } }, { "text", line } });
end

-- Keep the same shot through an in-view walk. Follow a destination beyond
-- its edge, retaining the original halfway pan on a table with a person.
function CivvisWatch.onGo(pid, unitId, verb, tx, ty)
	if tostring(verb) ~= "MOVE_TO" or tx == nil or tx < 0 or ty == nil or ty < 0 then return; end
	if regional and W.view then
		if not inside(W.view.x, W.view.y, tx, ty) then W.look(tx, ty); end
		return;
	end
	local unit = nil;
	pcall(function() unit = Players[pid]:GetUnits():FindID(unitId); end);
	if unit == nil then return; end
	local ux, uy = unit:GetX(), unit:GetY();
	if W.distance(ux, uy, tx, ty) >= 4 then
		W.look(math.floor((ux + tx) / 2 + 0.5), math.floor((uy + ty) / 2 + 0.5));
	end
end

-- ------------------------------------------------------------- turns

function CivvisWatch.localPlayer()
	local pid = -1;
	pcall(function() pid = Game.GetLocalPlayer(); end);
	return tonumber(pid) or -1;
end

function CivvisWatch.turn()
	local turn = -1;
	pcall(function() turn = Game.GetCurrentGameTurn(); end);
	return tonumber(turn) or -1;
end

function CivvisWatch.firstSeat()
	local first = nil;
	for _, seat in ipairs(cfg.HotseatSeats or {}) do
		if first == nil or tonumber(seat) < first then first = tonumber(seat); end
	end
	return first;
end

-- The Round panel for a finished turn: every seat that played it, in seat order.
function CivvisWatch.showRound(turn)
	local round = W.rounds[turn];
	if round == nil or W.shownRound == turn or cfg.HotseatWatchRound == false then return false; end
	local pids = {};
	for pid in pairs(round) do pids[#pids + 1] = pid; end
	if #pids == 0 then return false; end
	table.sort(pids);
	local lines = {};
	for _, pid in ipairs(pids) do lines[#lines + 1] = W.summaryLine(round[pid]); end
	W.shownRound = turn;
	text("RoundTitle", "Turn " .. tostring(turn) .. " · every seat side by side");
	text("RoundText", table.concat(lines, "[NEWLINE][NEWLINE]"));
	fit("Round", "RoundBack", "RoundText", 48, 16, 90, 460);
	show("Round", true);
	W.roundLeft = tonumber(cfg.HotseatWatchRoundSeconds)
		or ((cfg.HotseatHumanSeats ~= nil and #cfg.HotseatHumanSeats > 0) and 12 or 8);
	W.report("watch_round", { { "turn", turn }, { "seats", #pids }, { "lines", lines } });
	return true;
end

function CivvisWatch.onTurnBegin()
	W.view = nil;
	W.coverSeconds, W.covered = nil, false;
	local pid, turn = W.localPlayer(), W.turn();
	W.mine = nil;
	W.turnStart[pid] = W.snapshot(pid);
	W.queue, W.current, W.lines, W.pending = {}, nil, {}, nil;
	W.player = nil;
	W.publishBusy();
	show("Card", false);
	show("Caption", false);
	if W.isCivvis(pid) then
		W.seat = pid;
		if regional then W.coverSeconds = 0; end
		local leader, civ, seat = W.seatName(pid);
		local agents = cfg.HotseatSeatAgents or {};
		local agent = agents[tostring(pid)] or agents[pid];
		local who = leader ~= "" and (civ ~= "" and (leader .. " of " .. civ) or leader) or civ;
		local banner = "Turn " .. tostring(turn) .. " · " .. who .. " · " .. tostring(seat)
			.. ((agent ~= nil and agent ~= "") and (" (" .. agent .. ")") or "");
		text("BannerText", banner);
		pcall(function()
			local primary = UI.GetPlayerColors(pid);
			if primary ~= nil then Controls.BannerStripe:SetColor(primary); end
		end);
		show("Banner", true);
		text("TickerHead", "Turn " .. tostring(turn) .. " · " .. (ONE_WINDOW and who or W.shortName(pid)));
		-- The list says which CIVVIS player it is when the banner does not.
		if ONE_WINDOW then
			W.player = tostring(seat) .. ((agent ~= nil and agent ~= "") and (" (" .. agent .. ")") or "");
		end
		text("TickerText", W.player);
		fit("Ticker", "TickerBack", "TickerText", 34, 12, 60, 420);
		show("Ticker", true);
		W.report("watch_seat_begin", { { "pid", pid }, { "turn", turn }, { "banner", banner } });
		-- Nobody at the Mac: the last round goes up as the first seat starts.
		if (cfg.HotseatHumanSeats == nil or #cfg.HotseatHumanSeats == 0) and pid == W.firstSeat() then
			W.showRound(turn - 1);
		end
	else
		W.seat = nil;
		show("Banner", false);
		show("Ticker", false);
		if W.isPerson(pid) and cfg.HotseatWatchMine ~= false then
			W.mine = { pid = pid, last = W.turnStart[pid], since = 0 };
			text("TickerHead", "Turn " .. tostring(turn) .. " · " .. W.shortName(pid));
			text("TickerText", "");
		end
		-- The person's turn: what everyone did in the last one, theirs included.
		-- In seat order the CIVVIS seats after them finished the same turn last.
		if W.isPerson(pid) then
			W.showRound(turn - 1);
		end
	end
end

function CivvisWatch.onTurnEnd()
	W.view = nil;
	local covered = W.coverSeconds;
	W.coverSeconds, W.covered = nil, false;
	local pid, turn = W.localPlayer(), W.turn();
	pcall(W.settle, true);   -- a frame's beats still to read are on the record
	-- The person's last second, then no more reading.
	if W.mine ~= nil and W.mine.pid == pid then
		W.mine.since = 1;
		pcall(W.readMine, 0);
		W.mine = nil;
	end
	local start = W.turnStart[pid];
	if start ~= nil then
		local s = W.summary(pid, turn, start, W.snapshot(pid));
		W.rounds[turn] = W.rounds[turn] or {};
		W.rounds[turn][pid] = s;
		W.report("watch_seat_turn", { { "pid", pid }, { "turn", turn }, { "name", s.name },
			{ "person", s.person }, { "gov", s.gov },
			{ "line", W.summaryLine(s) }, { "moved", s.moved }, { "new", s.new }, { "lost", s.lost }, { "used", s.used },
			{ "research", s.research }, { "civic", s.civic }, { "policies_in", s.into },
			{ "policies_out", s.out }, { "founded", s.founded }, { "builds", s.builds },
			{ "diplomacy", s.diplomacy or {} },
			covered and covered > 0 and { "covered_seconds", covered } or nil });
		W.turnStart[pid] = nil;
	end
	-- Forget old rounds: two are all the panel ever shows.
	for old in pairs(W.rounds) do
		if old < turn - 2 then W.rounds[old] = nil; end
	end
	-- Beats the turn ended before showing (a long turn of many cities) are
	-- still on the record, marked `unshown`.
	for _, beat in ipairs(W.queue) do
		-- (`card` last: a nil in the middle of the list would end `ipairs` there)
		W.report("watch_beat", { { "pid", beat.pid }, { "turn", beat.turn }, { "text", beat.text },
			{ "unshown", true }, beat.card ~= nil and { "card", beat.card.title } or nil });
	end
	W.queue, W.current, W.before[pid] = {}, nil, nil;
	W.publishBusy();
	show("Card", false);
	show("Caption", false);
end

-- ------------------------------------------------------------- arming

function CivvisWatch.arm()
	if not W.on() then
		pcall(function() ContextPtr:SetHide(true); end);
		return false;
	end
	local function guarded(handler)
		return function(...) pcall(handler, ...); end;
	end
	pcall(function() Events.LocalPlayerTurnBegin.Add(guarded(W.onTurnBegin)); end);
	pcall(function() Events.LocalPlayerTurnEnd.Add(guarded(W.onTurnEnd)); end);
	pcall(function() LuaEvents.CivvisWatchBatch.Add(guarded(W.onBatch)); end);
	pcall(function() LuaEvents.CivvisWatchUnit.Add(guarded(W.onUnit)); end);
	pcall(function() LuaEvents.CivvisWatchGo.Add(guarded(W.onGo)); end);
	pcall(function() ContextPtr:SetUpdate(guarded(W.tick)); end);
	pcall(function() ContextPtr:SetShutdown(guarded(function()
		pcall(function() ExposedMembers.CivvisWatchBusy = false; end);
	end)); end);
	-- A context added with AddUserInterfaces is loaded hidden (InGame.lua:351-352).
	pcall(function() ContextPtr:SetHide(false); end);
	W.publishBusy();
	W.report("watch_armed", { { "pace", tonumber(cfg.HotseatWatchPace) or 1.5 },
		{ "budget", tonumber(cfg.HotseatWatchBudget) or 75 },
		{ "round", cfg.HotseatWatchRound ~= false }, { "seats", cfg.HotseatSeats or {} },
		{ "people", cfg.HotseatHumanSeats or {} } });
	return true;
end

CivvisWatch.arm();
