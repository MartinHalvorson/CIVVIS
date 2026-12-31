-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal: see order_queue_test.lua. A full
-- collection first leaves nothing marked. Harmless under the real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

-- Hot seat `--watch` (tools/civ6_hotseat.py): a CIVVIS seat's turn played one
-- action at a time, the camera on each, every action named on screen.
--
-- ⚠ Both halves are the SHIPPED scripts, not re-implementations:
--   A. CivvisControlAgent.lua (`CivvisPace`), loaded on order_queue_test's fake
--      host with the launcher's watch keys, its own `applyOrders`,
--      `CivvisQueue.drain` and `settleTurn` driven against a clock the test
--      moves. Checked: every unit's first order goes out of the drain, not of
--      applyOrders, one unit at a time; each is named (`CivvisWatchUnit`)
--      `lead` seconds before it goes; the next unit waits for the last walk's
--      settle event or the walk cap, a strike or a stand-still action only
--      for its dwell; the overlay's busy flag holds the queue, bounded, and is
--      ignored once the overlay's frame clock stops; a refused paced first
--      order refuses the rest of its unit's orders by name; the pace's ticks
--      are not stall ticks and the turn does not end while the pace lingers;
--      and without the key (or with the person-facing install's) nothing of
--      this exists.
--   B. CivvisWatch.lua, loaded in an environment of its own with the game's
--      UI and board mocked: what a frame changed (research, civic, government,
--      a policy swap as a card, a founded city, production, a new unit, war,
--      peace, envoys, spending) as beats in order; the words of a unit action;
--      the beats shown one after another with the busy flag up until the last
--      ends; the Banner and the Round panel; the person's own turn narrated;
--      the log records parsed as JSON; and an install without the key that
--      registers nothing.
--   C. The two together, on one LuaEvents and one ExposedMembers: the agent's
--      own events reach the overlay's handlers and the overlay's busy flag
--      holds the agent's next unit.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_watch_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

-- The standard library as it is before any fake is installed: part B's
-- environment reads only this, never part A's stub-returning globals.
local BASE = {}
for k, v in pairs(_G) do BASE[k] = v end

-- The agent echoes every record it writes with `print`; this test's own
-- lines are the only ones on its output.
local say = print
local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		say(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		say(string.format("ok   %s = %s", name, tostring(got)))
	end
end

-- ------------------------------------------------------------ a JSON reader
-- Strict enough to refuse what Python's json.loads refuses (control
-- characters in strings, bad escapes, trailing text, bare words).
local NULL = setmetatable({}, { __tostring = function() return "null" end })
local function jsonDecode(s)
	local pos = 1
	local function ws() pos = s:find("[^ \t\r\n]", pos) or (#s + 1) end
	local ESC = { ['"'] = '"', ["\\"] = "\\", ["/"] = "/", b = "\b", f = "\f", n = "\n", r = "\r", t = "\t" }
	local function str()
		local out = {}
		pos = pos + 1
		while true do
			local c = s:sub(pos, pos)
			if c == "" then error("unterminated string") end
			if c == '"' then pos = pos + 1; return table.concat(out) end
			if c == "\\" then
				local e = s:sub(pos + 1, pos + 1)
				if ESC[e] then
					out[#out + 1] = ESC[e]; pos = pos + 2
				elseif e == "u" and s:sub(pos + 2, pos + 5):match("^%x%x%x%x$") then
					out[#out + 1] = "?"; pos = pos + 6
				else
					error("bad escape at " .. pos)
				end
			elseif c:byte() < 32 then
				error("control character in a string at " .. pos)
			else
				out[#out + 1] = c; pos = pos + 1
			end
		end
	end
	local value
	local function number()
		local start = pos
		if s:sub(pos, pos) == "-" then pos = pos + 1 end
		local c = s:sub(pos, pos)
		if c == "0" then
			pos = pos + 1
		elseif c ~= "" and c:match("[1-9]") then
			pos = s:find("[^0-9]", pos) or (#s + 1)
		else
			error("bad value at " .. start)
		end
		if s:sub(pos, pos) == "." then
			if not s:sub(pos + 1, pos + 1):match("^%d$") then error("bad fraction at " .. pos) end
			pos = s:find("[^0-9]", pos + 1) or (#s + 1)
		end
		local e = s:sub(pos, pos)
		if e == "e" or e == "E" then
			pos = pos + 1
			if s:sub(pos, pos):match("^[-+]$") then pos = pos + 1 end
			if not s:sub(pos, pos):match("^%d$") then error("bad exponent at " .. pos) end
			pos = s:find("[^0-9]", pos) or (#s + 1)
		end
		return tonumber(s:sub(start, pos - 1))
	end
	function value()
		ws()
		local c = s:sub(pos, pos)
		if c == "{" then
			local obj = {}
			pos = pos + 1; ws()
			if s:sub(pos, pos) == "}" then pos = pos + 1; return obj end
			while true do
				ws()
				if s:sub(pos, pos) ~= '"' then error("a key expected at " .. pos) end
				local k = str(); ws()
				if s:sub(pos, pos) ~= ":" then error("a colon expected at " .. pos) end
				pos = pos + 1
				obj[k] = value(); ws()
				local d = s:sub(pos, pos); pos = pos + 1
				if d == "}" then return obj end
				if d ~= "," then error("a comma expected at " .. (pos - 1)) end
			end
		elseif c == "[" then
			local arr = { n = 0 }
			pos = pos + 1; ws()
			if s:sub(pos, pos) == "]" then pos = pos + 1; return arr end
			while true do
				arr.n = arr.n + 1
				arr[arr.n] = value(); ws()
				local d = s:sub(pos, pos); pos = pos + 1
				if d == "]" then return arr end
				if d ~= "," then error("a comma expected at " .. (pos - 1)) end
			end
		elseif c == '"' then
			return str()
		elseif s:find("^true", pos) then
			pos = pos + 4; return true
		elseif s:find("^false", pos) then
			pos = pos + 5; return false
		elseif s:find("^null", pos) then
			pos = pos + 4; return NULL
		end
		return number()
	end
	local v = value(); ws()
	if pos <= #s then error("trailing text at " .. pos) end
	return v
end
-- The reader reads what it should and refuses what it should.
check("json: an object reads", (jsonDecode('{"a":[1,-2.5,"x\\"y"],"b":null,"c":true}') or {}).c, true)
check("json: a tab in a string is refused", pcall(jsonDecode, '{"a":"x\ty"}'), false)
check("json: trailing text is refused", pcall(jsonDecode, '{"a":1}x'), false)
check("json: a bare word is refused", pcall(jsonDecode, '{"a":inf}'), false)

-- ======================================================================
-- A. THE AGENT: `CivvisPace` in CivvisControlAgent.lua
-- ======================================================================

print = function() end

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = {
	CivvisApplyOrders = true, CivvisQueue = true, CivvisResolveActions = true,
	CivvisApplyOrder = true, CivvisPace = true, CivvisSettleTurn = true, CivvisFrames = true,
	CivvisClock = true,
}
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
ActivityTypes = { ACTIVITY_OPERATION = "operation" }
UnitCommandTypes = {}
Map = {
	GetPlotDistance = function(x1, y1, x2, y2)
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end,
	GetPlot = function() return nil end,
}
GameInfo = setmetatable({}, { __index = function(_, k)
	if k == "UnitOperations" or k == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	if k == "Units" then
		return setmetatable({}, { __index = function(_, name)
			if name == "UNIT_SETTLER" then return { UnitType = name, Combat = 0, RangedCombat = 0 } end
			if name == "UNIT_ARCHER" then return { UnitType = name, Combat = 15, RangedCombat = 25 } end
			return { UnitType = name, Combat = 20, RangedCombat = 0 }
		end })
	end
	return stub()
end })
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

-- The clock the pace reads (`CivvisClock.now` = `UI.GetElapsedTime`, scale 1).
local NOW = 100
-- What the overlay would share with the agent, and what the agent raises.
ExposedMembers = {}
local FIRED = {}
local HANDLERS = {}
LuaEvents = setmetatable({}, { __index = function(t, name)
	local event = setmetatable({
		Add = function(handler)
			-- Only the watch's own events are dispatched (part C); the agent's
			-- other listeners are registered and never called here.
			if string.sub(name, 1, 11) == "CivvisWatch" then
				HANDLERS[name] = HANDLERS[name] or {}
				table.insert(HANDLERS[name], handler)
			end
		end,
		Remove = function() end,
	}, { __call = function(_, ...)
		FIRED[#FIRED + 1] = { name = name, n = select("#", ...), ... }
		for _, handler in ipairs(HANDLERS[name] or {}) do handler(...) end
	end })
	rawset(t, name, event)
	return event
end })

-- ---------------------------------------------------------------- fake host
local host = { units = {}, ops = {}, commands = {}, allow_cancel = false, defer_cancel = false,
	refuse = {}, contacts = {}, governor_requests = {}, cities = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetX = function() return u.x end,
		GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves end,
		GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end,
		GetDamage = function() return 0 end,
		GetGreatPerson = function() return nil end,
		GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return u.formation or 1 end,
		GetAttacksRemaining = function() return u.attacks or 1 end,
		IsEmbarked = function() return u.embarked == true end,
		GetActivityType = function() return u.activity end,
	}
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
	GetActivityType = function(unit)
		return host.units[unit.GetID()].activity
	end,
	CanStartOperation = function(unit, hash)
		local id = unit.GetID()
		if host.refuse[id] and host.refuse[id][hash] then return false end
		return true
	end,
	RequestOperation = function(unit, hash, params)
		local u = host.units[unit.GetID()]
		host.ops[#host.ops + 1] = { id = u.id, op = hash, at = NOW,
			x = params and params.x or nil, y = params and params.y or nil }
		if hash == "UNITOPERATION_MOVE_TO" then
			u.pendingX, u.pendingY = params.x, params.y
		end
	end,
	CanStartCommand = function(_, hash)
		return hash == "UNITCOMMAND_CANCEL" and host.allow_cancel
	end,
	RequestCommand = function(unit, hash)
		host.commands[#host.commands + 1] = { id = unit.GetID(), command = hash }
		if hash == "UNITCOMMAND_CANCEL" and not host.defer_cancel then
			host.units[unit.GetID()].activity = nil
		end
	end,
}
PlayerOperations = { PARAM_GOVERNOR_TYPE = "governor_type", PARAM_PLAYER_ONE = "player_one",
	PARAM_CITY_DEST = "city_dest", ASSIGN_GOVERNOR = "assign_governor" }
CityManager = { GetCity = function(owner, id) return host.cities[id] and { owner = owner, id = id } or nil end }
UI = {
	RequestPlayerOperation = function(pid, operation, params)
		host.governor_requests[#host.governor_requests + 1] = { pid = pid, operation = operation, params = params }
	end,
	GetElapsedTime = function() return NOW end,
}
function host.arrive(id)
	local u = host.units[id]
	if u.pendingX ~= nil then
		u.x, u.y = u.pendingX, u.pendingY
		u.pendingX, u.pendingY = nil, nil
		u.moves = math.max(0, (u.moves or 0) - 1)
	end
end
local function members(list)
	return function()
		local i = 0
		return function()
			i = i + 1
			if list[i] == nil then return nil end
			return i, list[i]
		end
	end
end
local player = setmetatable({
	GetGovernors = function()
		return { HasGovernor = function() return false end, GetGovernor = function() return nil end }
	end,
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do
			if not u.gone then objs[#objs + 1] = unitObject(u) end
		end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function() return { Members = members({}) } end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	return setmetatable({
		IsBarbarian = function() return true end,
		GetUnits = function()
			local objs = {}
			for _, u in ipairs(host.contacts) do objs[#objs + 1] = unitObject(u) end
			return { Members = members(objs) }
		end,
		GetCities = function() return { Members = members({}) } end,
	}, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end,
                  GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end, IsRevealed = function() return true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return 7 end }

-- The launcher's `--watch` keys (tools/civ6_hotseat.py `hotseat_config`), as
-- a CIVVIS seat's context gets them (install.py `hotseat_seat_config`).
local WATCH = { Hotseat = true, HotseatSeat = 0, Rehost = false, CivvisDecides = true,
	HotseatWatch = true, HotseatWatchPace = 1.5, HotseatWatchBudget = 75, HotseatWatchMinPace = 0.35,
	HotseatWatchRound = true, OrderQueueMaxTicks = 45, RunTag = "watch-test-p0" }

local function loadAgent(config)
	CivvisControlConfig = config
	local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
	assert(chunk, "could not load agent: " .. tostring(err))
	local ran, runtime_err = pcall(chunk)
	assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))
	local resolve = rawget(_G, "CivvisResolveActions")
	assert(type(resolve) == "function", "CivvisResolveActions is not exported")
	resolve()
	return rawget(_G, "CivvisApplyOrders"), rawget(_G, "CivvisQueue"), rawget(_G, "CivvisPace")
end

local applyOrders, queue, pace = loadAgent(WATCH)
assert(type(applyOrders) == "function", "CivvisApplyOrders is not exported")
assert(type(queue) == "table", "CivvisQueue is not exported")
assert(type(pace) == "table", "CivvisPace is not a global table")
check("watch: the pace is on under the launcher's keys", pace.on, true)

local function ops(id)
	local out = {}
	for _, o in ipairs(host.ops) do
		if id == nil or o.id == id then out[#out + 1] = o.op end
	end
	return table.concat(out, ",")
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return nil
end
local function fired(name)
	local out = {}
	for _, f in ipairs(FIRED) do
		if f.name == name then out[#out + 1] = f end
	end
	return out
end
-- The units named (`CivvisWatchUnit`) and sent (`CivvisWatchGo`), in order.
local function named()
	local out = {}
	for _, f in ipairs(fired("CivvisWatchUnit")) do out[#out + 1] = tostring(f[2]) end
	return table.concat(out, ",")
end
local function sent()
	local out = {}
	for _, f in ipairs(fired("CivvisWatchGo")) do out[#out + 1] = tostring(f[2]) end
	return table.concat(out, ",")
end
local function row(subject, verb, x, y)
	return { kind = "unit", subject = subject, verb = verb, x = x, y = y }
end
local function drainAt(t, times)
	NOW = t
	for _ = 1, times or 1 do queue.drain(player, PID, 7) end
end
local function reset()
	host.units, host.ops, host.commands, host.refuse, host.contacts = {}, {}, {}, {}, {}
	host.governor_requests, host.cities = {}, {}
	host.allow_cancel, host.defer_cancel = false, false
	NOW = 100
	ExposedMembers.CivvisWatchBusy, ExposedMembers.CivvisWatchSeen = nil, nil
	queue.reset(7)
	-- As `beginTurn` does.
	pace.reset(-1)
	FIRED, LOG = {}, {}
end
local function warrior(id, x, y)
	host.units[id] = { id = id, kind = "UNIT_WARRIOR", x = x, y = y, moves = 2 }
end

-- A1. Two units: neither first order leaves applyOrders; the drain names the
-- first, sends it `lead` later, and names the second only once the first
-- unit's walk has settled.
reset()
warrior(10, 1, 1)
warrior(11, 5, 5)
applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 1), row(11, "MOVE_TO", 6, 5) })
check("A1 applyOrders issues no unit's first order itself", ops(), "")
check("A1 both first orders wait in the queue", queue.pendingCount(), 2)
local batches = fired("CivvisWatchBatch")
check("A1 the frame is announced before and after", #batches, 2)
check("A1 …before first", batches[1] and batches[1][2], "before")
check("A1 …then after", batches[2] and batches[2][2], "after")
check("A1 …for this seat and turn", batches[1] and (batches[1][1] .. ":" .. batches[1][3]), "0:7")
check("A1 the planned unit rows are counted", pace.planned, 2)
check("A1 nothing is named before the drain", named(), "")
drainAt(100)
check("A1 the first unit is named on the first drain", named(), "10")
local aim = fired("CivvisWatchUnit")[1] or {}
check("A1 …with its seat", aim[1], PID)
check("A1 …its verb", aim[3], "MOVE_TO")
check("A1 …where it stands", (aim[4] or "?") .. "," .. (aim[5] or "?"), "1,1")
check("A1 …where it goes", (aim[6] or "?") .. "," .. (aim[7] or "?"), "2,1")
check("A1 …its row kind", aim[8], "unit")
check("A1 …as action 1", aim[9], 1)
check("A1 …of the 2 planned", aim[10], 2)
check("A1 nothing goes out the tick it is named", ops(), "")
check("A1 a held tick is the pace's", pace.spare(), true)
check("A1 …and says so once", pace.spare(), false)
check("A1 the lead is 0.6 s at a 1.5 s pace", pace.lead(), 0.6)
drainAt(100.55, 3)
check("A1 not before its lead has passed", ops(), "")
drainAt(100.61)
check("A1 the first unit's order goes out after the lead", ops(10), "UNITOPERATION_MOVE_TO")
check("A1 …said as sent", sent(), "10")
check("A1 …and the second unit is not sent with it", ops(11), "")
check("A1 …nor named yet", named(), "10")
drainAt(101.0, 3)
check("A1 the second waits out the first action's dwell", named(), "10")
drainAt(101.6, 3)
check("A1 past the dwell it still waits for the first walk", named(), "10")
pace.settle(5, 10)
drainAt(101.6)
check("A1 another player's unit settling releases nothing", named(), "10")
pace.settle(PID, 10)
drainAt(101.6)
check("A1 the first walk settled: the second unit is named", named(), "10,11")
check("A1 …as action 2", (fired("CivvisWatchUnit")[2] or {})[9], 2)
check("A1 …and still not sent", ops(11), "")
drainAt(102.21)
check("A1 its order goes out a lead later", ops(11), "UNITOPERATION_MOVE_TO")
check("A1 one order per unit, in turn", ops(), "UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
check("A1 the first went out before the second",
	host.ops[1] and host.ops[1].id == 10 and host.ops[2] and host.ops[2].id == 11, true)

-- A2. A walk the host never reports settled holds the next unit only for the
-- walk cap (`HotseatWatchWalkSeconds`, 3 s).
reset()
warrior(20, 1, 1)
warrior(21, 5, 5)
applyOrders(player, PID, 7, { row(20, "MOVE_TO", 2, 1), row(21, "MOVE_TO", 6, 5) })
drainAt(100)
drainAt(100.61)
check("A2 the first unit is sent", ops(20), "UNITOPERATION_MOVE_TO")
drainAt(103.55, 2)
check("A2 no settle event: the next unit waits for the walk cap", named(), "20")
drainAt(103.62)
check("A2 …and is named at it", named(), "20,21")

-- A3. The overlay's busy flag holds even the naming; a flag never cleared is
-- trusted only `HotseatWatchBusyMax` (20 s); and a flag whose overlay frame
-- clock (`CivvisWatchSeen`) has stopped for more than 2 s is not trusted.
reset()
warrior(30, 1, 1)
ExposedMembers.CivvisWatchBusy = true
applyOrders(player, PID, 7, { row(30, "MOVE_TO", 2, 1) })
drainAt(100)
drainAt(105, 3)
check("A3 busy, no frame clock: nothing is named", named(), "")
check("A3 …the turn lingers for it", pace.lingers(), true)
check("A3 …and the held tick is the pace's", pace.spare(), true)
ExposedMembers.CivvisWatchBusy = false
drainAt(105)
check("A3 the flag cleared: the unit is named", named(), "30")
check("A3 a cleared flag lingers only for the lead", pace.lingers(), true)

reset()
warrior(31, 1, 1)
ExposedMembers.CivvisWatchBusy = true
applyOrders(player, PID, 7, { row(31, "MOVE_TO", 2, 1) })
drainAt(100)
drainAt(119.9)
check("A3 a flag never cleared holds just under 20 s", named(), "")
drainAt(120.05)
check("A3 …and nothing past it", named(), "31")

reset()
warrior(32, 1, 1)
ExposedMembers.CivvisWatchBusy = true
applyOrders(player, PID, 7, { row(32, "MOVE_TO", 2, 1) })
for t = 100, 110, 0.5 do
	ExposedMembers.CivvisWatchSeen = t -- the overlay's frames keep coming
	drainAt(t)
end
check("A3 a busy overlay whose frame clock moves holds the unit", named(), "")
ExposedMembers.CivvisWatchSeen = 110
drainAt(111.9)
check("A3 …1.9 s after its last frame it still holds", named(), "")
drainAt(112.1)
check("A3 …2.1 s after, the stopped overlay holds nothing", named(), "32")

-- A4. A paced first order the host refuses takes the rest of its unit's
-- orders with it, by name, as when applyOrders issues it at once.
reset()
warrior(40, 5, 5)
host.refuse[40] = { UNITOPERATION_MOVE_TO = true }
applyOrders(player, PID, 7, { row(40, "MOVE_TO", 6, 5), row(40, "ATTACK", 7, 5), row(40, "FORTIFY") })
check("A4 the refused walk is still the queue's to issue", ops(40), "")
check("A4 …its unit's three orders queued", queue.count, 3)
drainAt(100)
drainAt(100.61)
check("A4 the drain asked and the host refused", ops(40), "")
check("A4 the unit's follow-ups are dropped", queue.pendingCount(), 0)
local drained = lastEvent("orders_queue") or ""
check("A4 …named queue_prior_refused, both of them",
	drained:find('"queue_prior_refused":2', 1, true) ~= nil, true)
drainAt(110, 5)
check("A4 the attack never runs", ops(40), "")
-- order_queue_test 3b: a refused first order says which unit, as it does
-- when applyOrders issues it.
check("A4 the refused first order is on the log with its unit",
	((lastEvent("order_refused") or ""):find('"unit":40', 1, true)) ~= nil, true)

-- A4b. A first walk the host settles on its origin is named a no-op and its
-- follow-up refused three ticks on, as when applyOrders issues it
-- (order_queue_test, unit 145): the watch changes when, not what.
reset()
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(_, destination)
	return { plots = { 1, destination }, turns = { 0, 1 } }
end
host.units[145] = { id = 145, kind = "UNIT_TANK", x = 5, y = 5, moves = 5 }
applyOrders(player, PID, 7, { row(145, "MOVE_TO", 6, 5), row(145, "ATTACK", 7, 5) })
drainAt(100)
drainAt(100.61)
check("A4b the walk goes out", ops(145), "UNITOPERATION_MOVE_TO")
queue.noteUnitEvent(PID, PID, 145)
drainAt(100.7)
check("A4b a settled walk still on its origin is named a no-op",
	((lastEvent("move_noop") or ""):find('"unit":145', 1, true)) ~= nil, true)
drainAt(100.8, 3)
check("A4b …its attack refused three ticks on, not at the grace", queue.pendingCount(), 0)
check("A4b …by the grace's name",
	((lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true)) ~= nil, true)
check("A4b the attack never ran from the wrong plot", ops(145), "UNITOPERATION_MOVE_TO")
UnitManager.GetMoveToPathEx, Map.GetPlotIndex = nil, nil

-- Series 5 Game 9: all 69 refused walks or attacks followed by another
-- unit in the same uninterrupted shot waited out the three-second cap.
-- No landing can arrive if the request never went to the game.
do
	local cap, request = CivvisBoard.capToTurn, UnitManager.RequestOperation
	local function pair(verb)
		reset()
		queue.unitOrderAt = 99
		warrior(42, 5, 5)
		warrior(43, 8, 8)
		applyOrders(player, PID, 7, { row(42, verb or "MOVE_TO", 6, 5), row(43, "MOVE_TO", 9, 8) })
		drainAt(100)
		drainAt(100.61)
	end
	CivvisBoard.capToTurn = function(unit, ...)
		if unit:GetID() == 42 then return false, "no_path" end
		return cap(unit, ...)
	end
	pair()
	CivvisBoard.capToTurn = cap
	check("A4c a blocked walk still has its caption", named(), "42")
	check("A4c no request reached the host", ops(42), "")
	check("A4c the refusal is recorded", queue.stats.refusals.move_no_path, 1)
	drainAt(101.50)
	check("A4c keep the caption through its dwell", named(), "42")
	drainAt(101.52)
	check("A4c the next unit follows the dwell without a landing", named(), "42,43")
	check("A4c the new unit still gets a lead", ops(), "")
	drainAt(102.13)
	check("A4c the second walk goes out once", ops(43), "UNITOPERATION_MOVE_TO")

	local preview = CivvisLedger.refuseLethalPreview
	CivvisLedger.refuseLethalPreview = function() return "lethal_host_preview" end
	pair("ATTACK")
	CivvisLedger.refuseLethalPreview = preview
	check("A4c the lethal attack stays refused", queue.stats.refusals.lethal_host_preview, 1)
	drainAt(101.52)
	check("A4c no animation wait for the declined attack", named(), "42,43")

	-- A failed call can still have sent the move. Keep its landing wait.
	UnitManager.RequestOperation = function(unit, hash, params)
		request(unit, hash, params)
		error("lost the response after dispatch")
	end
	pair()
	UnitManager.RequestOperation = request
	check("A4c the host saw the uncertain order", ops(42), "UNITOPERATION_MOVE_TO")
	drainAt(101.52)
	check("A4c wait when dispatch was attempted", named(), "42")
	pace.settle(PID, 42)
	drainAt(101.55)
	check("A4c a real arrival still releases the camera", named(), "42,43")
end

-- A5. A unit's follow-up is paced too: named, then sent; a stand-still
-- follow-up (`CivvisPace.QUIET`) with the short lead (0.2 s) and half the
-- floor's dwell (0.175 s).
reset()
warrior(50, 1, 1)
applyOrders(player, PID, 7, { row(50, "MOVE_TO", 2, 1), row(50, "FORTIFY") })
drainAt(100)
drainAt(100.61)
check("A5 the walk goes out", ops(50), "UNITOPERATION_MOVE_TO")
host.arrive(50)
pace.settle(PID, 50)
drainAt(101.6, 4)
check("A5 the arrived unit's follow-up is named", named(), "50,50")
check("A5 …as the stand-still it is", (fired("CivvisWatchUnit")[2] or {})[3], "FORTIFY")
check("A5 …action 2", (fired("CivvisWatchUnit")[2] or {})[9], 2)
check("A5 …not sent on that tick", ops(50), "UNITOPERATION_MOVE_TO")
drainAt(101.75)
check("A5 a stand-still is not sent before its 0.2 s lead", ops(50), "UNITOPERATION_MOVE_TO")
drainAt(101.81)
check("A5 …and is after it", ops(50), "UNITOPERATION_MOVE_TO,UNITOPERATION_FORTIFY")
NOW = 101.95
check("A5 its dwell lingers", pace.lingers(), true)
NOW = 102.0
check("A5 …for half the floor only", pace.lingers(), false)

-- A6. Stand-still actions do not wait for a walk that never happened.
reset()
warrior(60, 1, 1)
warrior(61, 5, 5)
applyOrders(player, PID, 7, { row(60, "FORTIFY"), row(61, "SKIP_TURN") })
drainAt(100)
drainAt(100.21)
check("A6 a stand-still first order goes out 0.2 s after it is named", ops(60), "UNITOPERATION_FORTIFY")
drainAt(100.39)
check("A6 the next unit is named 0.175 s on, no walk waited for", named(), "60,61")

-- A7. A strike gets its dwell (at least 1.2 s), and no walk wait after it.
reset()
host.units[70] = { id = 70, kind = "UNIT_ARCHER", x = 2, y = 1, moves = 2 }
warrior(71, 5, 5)
applyOrders(player, PID, 7, { row(70, "RANGE_ATTACK", 4, 1), row(71, "MOVE_TO", 6, 5) })
drainAt(100)
check("A7 the archer is named first", named(), "70")
drainAt(100.61)
check("A7 …and sent", sent(), "70")
drainAt(101.7, 2)
check("A7 its shot is watched for 1.2 s", named(), "70")
drainAt(101.82)
check("A7 …then the next unit, with no walk to wait for", named(), "70,71")

-- A8. A melee attack may advance: it is waited for like a walk.
reset()
warrior(80, 1, 1)
warrior(81, 5, 5)
applyOrders(player, PID, 7, { row(80, "ATTACK", 2, 1), row(81, "MOVE_TO", 6, 5) })
drainAt(100)
drainAt(100.61)
check("A8 the attacker is sent", sent(), "80")
drainAt(102.0, 2)
check("A8 the next unit waits for the attack to settle", named(), "80")
pace.settle(PID, 80)
drainAt(102.0)
check("A8 …and is named once it has", named(), "80,81")

-- A9. The pace of one action: `HotseatWatchPace`, shortened to keep a seat's
-- turn near `HotseatWatchBudget`, never under `HotseatWatchMinPace`; counted
-- over every frame of one turn, afresh for the next.
reset()
pace.batch(PID, 9, "before", { row(1, "MOVE_TO", 1, 1), row(2, "MOVE_TO", 1, 1),
	{ kind = "research", subject = "TECH_ARCHERY" }, { kind = "city", subject = 1, verb = "BUILD" } })
check("A9 only unit rows are planned actions", pace.planned, 2)
check("A9 a short turn plays at the full pace", pace.step(), 1.5)
local many = {}
for i = 1, 98 do many[i] = row(i, "MOVE_TO", 1, 1) end
pace.batch(PID, 9, "before", many)
check("A9 a replan frame of the same turn adds to the plan", pace.planned, 100)
check("A9 100 actions share the 75 s budget", pace.step(), 0.75)
check("A9 …and the lead shrinks with them", math.floor(pace.lead() * 1000 + 0.5), 450)
local lots = {}
for i = 1, 900 do lots[i] = row(i, "MOVE_TO", 1, 1) end
pace.batch(PID, 9, "before", lots)
check("A9 a huge turn never goes under the floor", pace.step(), 0.35)
pace.batch(PID, 10, "before", { row(1, "MOVE_TO", 1, 1) })
check("A9 the next turn is planned afresh", pace.planned, 1)
check("A9 …at the full pace", pace.step(), 1.5)

-- A10. The rows the queue must not pace: the host-only escort shadow and the
-- rows a bridge hold already refuses (`_civvis_*_hold`).
check("A10 a plain unit row is paced", pace.routes(row(1, "MOVE_TO", 1, 1)), true)
check("A10 an escort shadow is not",
	pace.routes({ kind = "unit", subject = 1, verb = "MOVE_TO", _civvis_escort_shadow = true }), false)
check("A10 a held row is not",
	pace.routes({ kind = "unit", subject = 1, verb = "MOVE_TO", _civvis_settler_scout_guard_hold = true }), false)
check("A10 a marker that is not a hold is",
	pace.routes({ kind = "unit", subject = 1, verb = "MOVE_TO", _civvis_strike_group = true }), true)

-- A11. `settleTurn`: ticks the pace held are not stall ticks (45 here, the
-- hotseat cap), and the turn does not end while the pace lingers.
do
	local settle = rawget(_G, "CivvisSettleTurn")
	local frames = rawget(_G, "CivvisFrames")
	local awaiting
	for i = 1, 400 do
		local name, value = debug.getupvalue(settle, i)
		if name == nil then break end
		if name == "awaiting" then awaiting = value; break end
	end
	assert(type(awaiting) == "table", "settleTurn has no `awaiting` upvalue")
	reset()
	warrior(90, 1, 1)
	warrior(91, 5, 5)
	applyOrders(player, PID, 7, { row(90, "MOVE_TO", 2, 1), row(91, "MOVE_TO", 6, 5) })
	awaiting.turn, awaiting.done = 7, true
	frames.settled = true
	local fallback = function() error("the fallback must not play") end
	ExposedMembers.CivvisWatchBusy = true -- the overlay is showing what the frame decided
	local ended = false
	for _ = 1, 120 do -- 120 ticks, 12 s: well past 45 ticks, inside the 20 s busy bound
		NOW = NOW + 0.1
		if settle(player, PID, 7, fallback) then ended = true end
	end
	check("A11 120 ticks held by the overlay do not end the turn", ended, false)
	check("A11 …nor give the queue up", queue.pendingCount(), 2)
	check("A11 …which counted none of them as stalled", queue.ticks <= 1, true)
	check("A11 …and named no stall", lastEvent("orders_queue"), nil)
	ExposedMembers.CivvisWatchBusy = false
	local lastSent, endedAt = nil, nil
	for _ = 1, 400 do
		NOW = NOW + 0.05
		local before = #host.ops
		if settle(player, PID, 7, fallback) then endedAt = NOW; break end
		if #host.ops > before then lastSent = NOW end
		for id, u in pairs(host.units) do
			if u.pendingX ~= nil then host.arrive(id); pace.settle(PID, id) end
		end
	end
	check("A11 the overlay done, both orders go out", ops(), "UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
	check("A11 …and the turn ends", endedAt ~= nil, true)
	check("A11 …not before the last action's dwell (0.9 s)",
		endedAt ~= nil and lastSent ~= nil and endedAt - lastSent >= 0.9 - 1e-6, true)
	-- The queue empty, the overlay showing again: the turn waits for it.
	ExposedMembers.CivvisWatchBusy = true
	check("A11 the drained turn waits while the overlay shows", settle(player, PID, 7, fallback), false)
	ExposedMembers.CivvisWatchBusy = false
	check("A11 …and ends when it is done", settle(player, PID, 7, fallback), true)
	awaiting.turn, awaiting.done = -1, false
end

-- A12. `spare` and `lingers` with nothing to pace.
reset()
check("A12 an idle pace spares no tick", pace.spare(), false)
check("A12 …and lingers for nothing", pace.lingers(), false)

-- Kept for part C: one recorded CivvisWatchUnit, raised by the agent itself.
reset()
warrior(10, 1, 1)
warrior(11, 5, 5)
applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 1), row(11, "MOVE_TO", 6, 5) })
drainAt(100)
local AGENT_AIM = fired("CivvisWatchUnit")[1]
local AGENT_SOURCE = assert(io.open(here .. "/CivvisControlAgent.lua")):read("*a")

-- ======================================================================
-- B. THE OVERLAY: CivvisWatch.lua
-- ======================================================================

local NAMES = {
	LOC_TECH_ARCHERY = "Archery", LOC_TECH_POTTERY = "Pottery", LOC_CIVIC_CRAFTSMANSHIP = "Craftsmanship",
	LOC_GOV_CHIEFDOM = "Chiefdom", LOC_GOV_AUTOCRACY = "Autocracy",
	LOC_POLICY_AGOGE = "Agoge", LOC_POLICY_URBAN = "Urban Planning", LOC_POLICY_GOD_KING = "God King",
	LOC_POLICY_DISCIPLINE = "Discipline",
	LOC_UNIT_WARRIOR = "Warrior", LOC_UNIT_SETTLER = "Settler", LOC_UNIT_ARCHER = "Archer",
	LOC_UNIT_SPEARMAN = "Spearman", LOC_UNIT_SLINGER = "Slinger", LOC_UNIT_BUILDER = "Builder",
	LOC_BUILDING_MONUMENT = "Monument", LOC_IMPROVEMENT_FARM = "Farm", LOC_BELIEF_GOD_OF_THE_FORGE = "God of the Forge",
	LOC_CITY_ROME = "Rome", LOC_CITY_ANTIUM = "Antium", LOC_CITY_BABYLON = "Babylon",
	LOC_LEADER_TRAJAN = "Trajan", LOC_LEADER_HAMMURABI = "Hammurabi", LOC_LEADER_SALADIN = "Saladin",
	LOC_CIV_ROME = "Rome", LOC_CIV_BABYLON = "Babylon", LOC_CIV_ARABIA = "Arabia", LOC_CIV_GENEVA = "Geneva",
}
local UNIT = { WARRIOR = 100, SETTLER = 101, ARCHER = 102, SPEARMAN = 103, SLINGER = 5555, BUILDER = 104 }
local INFO = {
	Technologies = { [4] = { Name = "LOC_TECH_POTTERY" }, [5] = { Name = "LOC_TECH_ARCHERY" } },
	Civics = { [3] = { Name = "LOC_CIVIC_CRAFTSMANSHIP" } },
	Governments = { [0] = { Name = "LOC_GOV_CHIEFDOM" }, [1] = { Name = "LOC_GOV_AUTOCRACY" } },
	Policies = { [10] = { Name = "LOC_POLICY_AGOGE" }, [11] = { Name = "LOC_POLICY_URBAN" },
		[12] = { Name = "LOC_POLICY_GOD_KING" }, [13] = { Name = "LOC_POLICY_DISCIPLINE" } },
	Units = {
		[UNIT.WARRIOR] = { Name = "LOC_UNIT_WARRIOR", UnitType = "UNIT_WARRIOR" },
		[UNIT.SETTLER] = { Name = "LOC_UNIT_SETTLER", UnitType = "UNIT_SETTLER" },
		[UNIT.ARCHER] = { Name = "LOC_UNIT_ARCHER", UnitType = "UNIT_ARCHER" },
		[UNIT.SPEARMAN] = { Name = "LOC_UNIT_SPEARMAN", UnitType = "UNIT_SPEARMAN" },
		[UNIT.SLINGER] = { Name = "LOC_UNIT_SLINGER", UnitType = "UNIT_SLINGER" },
		[UNIT.BUILDER] = { Name = "LOC_UNIT_BUILDER", UnitType = "UNIT_BUILDER" },
	},
	Buildings = { [7777] = { Name = "LOC_BUILDING_MONUMENT" } },
	Districts = {}, Projects = {},
	Improvements = { IMPROVEMENT_FARM = { Name = "LOC_IMPROVEMENT_FARM" } },
	Beliefs = { [2] = { Name = "LOC_BELIEF_GOD_OF_THE_FORGE" } },
	Religions = {},
}

-- The board, per player: what the mocked host answers.
local function newWorld()
	local world = { players = {}, configs = {}, cityAt = {}, unitsAt = {}, turn = 5, localPid = 1,
		majors = { 0, 1, 2 }, minors = {}, looks = {}, clock = 0 }
	return world
end
local function seat(world, pid, fields)
	local st = { research = 4, civic = -1, gov = 0, slots = { 10, 11, -1 }, cities = {}, units = {},
		wars = {}, tokens = {}, gold = 100, faith = 20, pantheon = -1, religion = -1 }
	for k, v in pairs(fields or {}) do st[k] = v end
	world.players[pid] = st
	return st
end
local function iterate(list, wrap)
	return function()
		local i = 0
		return function()
			i = i + 1
			if list[i] == nil then return nil end
			return i, wrap(list[i])
		end
	end
end
local function watchUnitObject(u, owner)
	return { GetID = function() return u.id end, GetUnitType = function() return u.kind end,
		GetX = function() return u.x end, GetY = function() return u.y end,
		GetOwner = function() return owner end }
end
local function cityObject(c)
	return { GetName = function() return c.name end, GetX = function() return c.x end,
		GetY = function() return c.y end, GetID = function() return c.id end,
		GetBuildQueue = function() return { GetCurrentProductionTypeHash = function() return c.build end } end }
end
local function watchPlayer(world, pid)
	local st = world.players[pid]
	if st == nil then return nil end
	return {
		GetTechs = function() return { GetResearchingTech = function() return st.research end } end,
		GetCulture = function() return {
			GetProgressingCivic = function() return st.civic end,
			GetCurrentGovernment = function() return st.gov end,
			GetNumPolicySlots = function() return #st.slots end,
			GetSlotPolicy = function(_, i) return st.slots[i + 1] end,
		} end,
		GetCities = function() return { Members = iterate(st.cities, cityObject) } end,
		GetUnits = function()
			return { Members = iterate(st.units, function(u) return watchUnitObject(u, pid) end),
				FindID = function(_, id)
					for _, u in ipairs(st.units) do
						if u.id == id then return watchUnitObject(u, pid) end
					end
					return nil
				end }
		end,
		GetDiplomacy = function() return { IsAtWarWith = function(_, other) return st.wars[other] == true end } end,
		GetInfluence = function() return { GetTokensReceived = function(_, from) return st.tokens[from] or 0 end } end,
		GetReligion = function() return {
			GetPantheon = function() return st.pantheon end,
			GetReligionTypeCreated = function() return st.religion end,
			GetFaithBalance = function() return st.faith end,
		} end,
		GetTreasury = function() return { GetGoldBalance = function() return st.gold end } end,
		IsBarbarian = function() return st.barbarian == true end,
	}
end

-- Load CivvisWatch.lua in an environment of its own. `shared` (part C) lends
-- it the agent's LuaEvents, ExposedMembers and clock.
local function loadWatch(config, world, shared)
	shared = shared or {}
	local ui = { text = {}, hidden = {}, color = nil }
	local reg = { events = {}, luaEvents = {} }
	local logs = {}
	local ctx = { hidden = nil }
	local env = setmetatable({}, { __index = BASE })
	env.CivvisControlConfig = config
	env.Controls = setmetatable({}, { __index = function(t, name)
		local control = {
			SetText = function(_, value) ui.text[name] = value end,
			SetHide = function(_, hide) ui.hidden[name] = hide end,
			SetColor = function(_, color) ui.color = color end,
			-- A label is 18 high a line ([NEWLINE] separated).
			GetSizeY = function()
				local value = ui.text[name] or ""
				local lines = 1
				for _ in value:gmatch("%[NEWLINE%]") do lines = lines + 1 end
				return 18 * lines
			end,
			SetSizeY = function(_, h) ui.size = ui.size or {}; ui.size[name] = h end,
		}
		rawset(t, name, control)
		return control
	end })
	env.Automation = { Log = function(line) logs[#logs + 1] = line end }
	env.Locale = { Lookup = function(key) return NAMES[key] or key end }
	env.GameInfo = INFO
	env.Players = setmetatable({}, { __index = function(_, pid) return watchPlayer(world, pid) end })
	env.PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
		local c = world.configs[pid]
		if c == nil then return nil end
		return { GetLeaderName = function() return c.leader end,
			GetCivilizationShortDescription = function() return c.civ end,
			GetPlayerName = function() return c.name end }
	end })
	env.PlayerManager = { GetAliveMajorIDs = function() return world.majors end,
		GetAliveMinorIDs = function() return world.minors end }
	env.Cities = { GetCityInPlot = function(x, y)
		local c = world.cityAt[x .. "," .. y]
		return c and cityObject(c) or nil
	end }
	env.MapLayers = { ANY = 0 }
	env.Units = { GetUnitsInPlotLayerID = function(x, y)
		local out = {}
		for _, entry in ipairs(world.unitsAt[x .. "," .. y] or {}) do
			out[#out + 1] = watchUnitObject(entry.unit, entry.owner)
		end
		return out
	end }
	env.Map = { GetPlotDistance = function(x1, y1, x2, y2)
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end }
	env.UI = { LookAtPlot = function(x, y) world.looks[#world.looks + 1] = x .. "," .. y end,
		GetElapsedTime = shared.clock or function() return world.clock end,
		GetPlayerColors = function() return 4278255360 end }
	env.ExposedMembers = shared.exposed or {}
	env.Game = { GetLocalPlayer = function() return world.localPid end,
		GetCurrentGameTurn = function() return world.turn end }
	local function adder(store, name)
		return { Add = function(handler) store[name] = handler end }
	end
	env.Events = { LocalPlayerTurnBegin = adder(reg.events, "LocalPlayerTurnBegin"),
		LocalPlayerTurnEnd = adder(reg.events, "LocalPlayerTurnEnd") }
	env.LuaEvents = shared.luaEvents or setmetatable({}, { __index = function(t, name)
		local event = adder(reg.luaEvents, name)
		rawset(t, name, event)
		return event
	end })
	env.UILens = { CreateLensLayerHash = function(name) return "layer " .. name end,
		IsLayerOn = function(layer) return world.layers ~= nil and world.layers[layer] == true end,
		ToggleLayerOn = function(layer)
			world.layers = world.layers or {}
			world.layers[layer] = true
			world.layersOn = (world.layersOn or 0) + 1
		end }
	env.ContextPtr = {
		SetHide = function(_, hide) ctx.hidden = hide end,
		SetUpdate = function(_, handler) ctx.update = handler end,
		SetShutdown = function(_, handler) ctx.shutdown = handler end,
	}
	local chunk, err = loadfile(here .. "/CivvisWatch.lua")
	assert(chunk, "could not load CivvisWatch.lua: " .. tostring(err))
	setfenv(chunk, env)
	local ran, runtime_err = pcall(chunk)
	assert(ran, "CivvisWatch.lua raised at chunk load: " .. tostring(runtime_err))
	return { W = env.CivvisWatch, ui = ui, reg = reg, logs = logs, ctx = ctx, env = env }
end

-- The log records of one kind, parsed. A record that does not parse fails.
local function records(logs, kind)
	local out = {}
	for _, line in ipairs(logs) do
		local body = line:match("^CIVVISJSON (.*)$")
		if body ~= nil and body:find('"kind":"' .. kind .. '"', 1, true) then
			local ok, value = pcall(jsonDecode, body)
			if ok then
				out[#out + 1] = value
			else
				failures = failures + 1
				say("FAIL " .. kind .. " record is not JSON (" .. tostring(value) .. "): " .. body)
			end
		end
	end
	return out
end

-- The launcher's keys for the overlay (install.py writes the run's prelude):
-- a person at seat 0, CIVVIS at 1 and 2.
local PEOPLE = { Hotseat = true, HotseatWatch = true, HotseatWatchPace = 1.5, HotseatWatchBudget = 75,
	HotseatWatchRound = true, HotseatSeats = { 1, 2 }, HotseatHumanSeats = { 0 },
	HotseatNames = { ["1"] = "CIVVIS jack 1", ["2"] = "CIVVIS jack 2" },
	HotseatSeatAgents = { ["1"] = "holy" }, HotseatPersonName = "Ada", RunTag = "watch-test" }
local function peopleWorld()
	local world = newWorld()
	world.configs[0] = { leader = "LOC_LEADER_TRAJAN", civ = "LOC_CIV_ROME", name = "Ada" }
	world.configs[1] = { leader = "LOC_LEADER_HAMMURABI", civ = "LOC_CIV_BABYLON", name = "Player 2" }
	world.configs[2] = { leader = "LOC_LEADER_SALADIN", civ = "LOC_CIV_ARABIA", name = "Player 3" }
	world.configs[20] = { leader = "", civ = "LOC_CIV_GENEVA", name = "" }
	seat(world, 0)
	seat(world, 1)
	seat(world, 2)
	return world
end

-- B1. changes(): what a frame decided, as beats, in the order a person plays.
do
	local world = peopleWorld()
	local w = loadWatch(PEOPLE, world)
	local W = w.W
	check("B1 the overlay is armed under the launcher's keys", type(W), "table")
	local function board(fields)
		local s = { research = 4, civic = -1, gov = 0, slots = { 10, 11, -1 }, cities = {}, units = {} }
		for k, v in pairs(fields or {}) do s[k] = v end
		return s
	end
	local function texts(beats)
		local out = {}
		for _, b in ipairs(beats) do out[#out + 1] = b.text end
		return table.concat(out, " | ")
	end
	-- A policy swap: a card with the names that went out and came in.
	local swap = W.changes(1, board({ slots = { 10, 11, -1 } }), board({ slots = { 12, 11, -1 } }))
	check("B1 a policy swap is one beat", #swap, 1)
	check("B1 …named both ways", swap[1] and swap[1].text, "Policies: out Agoge; in God King")
	check("B1 …as a Policies card", swap[1] and swap[1].card and swap[1].card.title, "Policies")
	check("B1 …the card's out", swap[1] and table.concat(swap[1].card.out, ","), "Agoge")
	check("B1 …the card's in", swap[1] and table.concat(swap[1].card.into, ","), "God King")
	check("B1 the same cards in other slots are no change",
		#W.changes(1, board({ slots = { 10, 11 } }), board({ slots = { 11, 10 } })), 0)
	local dup = W.changes(1, board({ slots = { 10, 10, 11 } }), board({ slots = { 10, 11, 13 } }))
	check("B1 one of two copies of a card swapped out is one out",
		dup[1] and table.concat(dup[1].card.out, ","), "Agoge")
	check("B1 …for the one that came in", dup[1] and table.concat(dup[1].card.into, ","), "Discipline")
	local slotted = W.changes(1, board({ slots = { -1, -1 } }), board({ slots = { 10, -1 } }))
	check("B1 a card in an empty slot is slotted, nothing out", slotted[1] and slotted[1].text,
		"Policies: slots Agoge")
	check("B1 …its card has no out", slotted[1] and #slotted[1].card.out, 0)
	local emptied = W.changes(1, board({ slots = { 10, -1 } }), board({ slots = { -1, -1 } }))
	check("B1 a card taken out for an empty slot", emptied[1] and emptied[1].text, "Policies: takes out Agoge")
	check("B1 empty slots alone are no change",
		#W.changes(1, board({ slots = { -1, -1 } }), board({ slots = { -1, -1, -1 } })), 0)
	-- Research, civic, government.
	check("B1 research", texts(W.changes(1, board({ research = 4 }), board({ research = 5 }))), "Research: Archery")
	check("B1 no research chosen is no beat", #W.changes(1, board({ research = 4 }), board({ research = -1 })), 0)
	check("B1 civic", texts(W.changes(1, board({ civic = -1 }), board({ civic = 3 }))), "Civic: Craftsmanship")
	local gov = W.changes(1, board({ gov = 0 }), board({ gov = 1 }))
	check("B1 government", gov[1] and gov[1].text, "New government: Autocracy")
	check("B1 …as a card from the old one",
		gov[1] and gov[1].card and (gov[1].card.title .. ":" .. gov[1].card.out[1] .. ">" .. gov[1].card.into[1]),
		"Government:Chiefdom>Autocracy")
	-- A founded city: where it is, and what it builds; then production changes.
	local founded = W.changes(1, board(), board({ cities = { [65536] = { name = "Rome", x = 7, y = 9, build = 7777 } } }))
	check("B1 a founded city and its first build", texts(founded), "Founds Rome | Rome builds Monument")
	check("B1 …the camera on the city", founded[1] and (founded[1].x .. "," .. founded[1].y), "7,9")
	check("B1 …for its build too", founded[2] and (founded[2].x .. "," .. founded[2].y), "7,9")
	local before = board({ cities = { [1] = { name = "Rome", x = 7, y = 9, build = 7777 } } })
	check("B1 a production change", texts(W.changes(1, before,
		board({ cities = { [1] = { name = "Rome", x = 7, y = 9, build = UNIT.SLINGER } } }))), "Rome builds Slinger")
	check("B1 the same build is no beat", #W.changes(1, before,
		board({ cities = { [1] = { name = "Rome", x = 7, y = 9, build = 7777 } } })), 0)
	check("B1 an empty queue is no beat", #W.changes(1, before,
		board({ cities = { [1] = { name = "Rome", x = 7, y = 9, build = 0 } } })), 0)
	-- A unit bought.
	local bought = W.changes(1, board({ units = { [7] = { kind = UNIT.WARRIOR, x = 1, y = 1 } } }),
		board({ units = { [7] = { kind = UNIT.WARRIOR, x = 2, y = 1 }, [9] = { kind = UNIT.ARCHER, x = 3, y = 4 } } }))
	check("B1 a new unit (not a moved one)", texts(bought), "New Archer")
	check("B1 …where it stands", bought[1] and (bought[1].x .. "," .. bought[1].y), "3,4")
	-- Diplomacy and faith, last.
	local dip = W.changes(1, board({ wars = { [2] = true }, envoys = { [20] = 1 }, gold = 300, faith = 50, pantheon = -1 }),
		board({ wars = { [0] = true }, envoys = { [20] = 3 }, gold = 120, faith = 50, pantheon = 2 }))
	check("B1 war, peace, envoys, a pantheon and spending", texts(dip),
		"Declares war on Rome | Makes peace with Arabia | Sends 2 envoys to Geneva"
		.. " | Founds a pantheon: God of the Forge | Spends 180 gold")
	check("B1 one envoy is said so", texts(W.changes(1, board({ envoys = {} }), board({ envoys = { [20] = 1 } }))),
		"Sends an envoy to Geneva")
	check("B1 income is not spending", #W.changes(1, board({ gold = 100 }), board({ gold = 140 })), 0)
	-- Everything at once, in order.
	local all = W.changes(1,
		board({ research = 4, civic = -1, gov = 0, slots = { 10, 11 }, gold = 200,
			cities = { [1] = { name = "Rome", x = 7, y = 9, build = 7777 } }, units = {} }),
		board({ research = 5, civic = 3, gov = 1, slots = { 12, 11 }, gold = 150,
			cities = { [1] = { name = "Rome", x = 7, y = 9, build = UNIT.SLINGER },
				[2] = { name = "Antium", x = 3, y = 3, build = 0 } },
			units = { [5] = { kind = UNIT.SPEARMAN, x = 7, y = 9 } } }))
	check("B1 the beats come as a person plays a turn", texts(all),
		"Research: Archery | Civic: Craftsmanship | New government: Autocracy"
		.. " | Policies: out Agoge; in God King | Rome builds Slinger | Founds Antium | New Spearman | Spends 50 gold")
end

-- B2. say(): a unit action as a person would say it.
do
	local world = peopleWorld()
	world.players[1].units = { { id = 7, kind = UNIT.WARRIOR, x = 1, y = 1 }, { id = 8, kind = UNIT.ARCHER, x = 4, y = 4 } }
	world.cityAt["9,9"] = { id = 3, name = "LOC_CITY_BABYLON", x = 9, y = 9, build = 0 }
	world.players[63] = { barbarian = true, units = {}, cities = {} }
	world.unitsAt["2,1"] = { { owner = 63, unit = { id = 900, kind = UNIT.SPEARMAN, x = 2, y = 1 } } }
	world.unitsAt["5,4"] = { { owner = 1, unit = { id = 8, kind = UNIT.ARCHER, x = 5, y = 4 } },
		{ owner = 2, unit = { id = 901, kind = UNIT.SPEARMAN, x = 5, y = 4 } } }
	local W = loadWatch(PEOPLE, world).W
	check("B2 a walk to a city", W.say(1, 7, "MOVE_TO", 1, 1, 9, 9), "Warrior heads for Babylon")
	check("B2 a walk of 3 tiles", W.say(1, 7, "MOVE_TO", 1, 1, 4, 1), "Warrior moves 3 tiles")
	check("B2 a walk of 1 tile", W.say(1, 7, "MOVE_TO", 1, 1, 1, 2), "Warrior moves 1 tile")
	check("B2 an attack on a barbarian", W.say(1, 7, "ATTACK", 1, 1, 2, 1), "Warrior attacks Barbarian Spearman")
	check("B2 a shot at a rival, not at its own unit on the plot", W.say(1, 8, "RANGE_ATTACK", 4, 4, 5, 4),
		"Archer fires on Arabia Spearman")
	check("B2 an attack on an empty plot", W.say(1, 7, "ATTACK", 1, 1, 3, 3), "Warrior attacks the enemy")
	check("B2 a stand-still", W.say(1, 7, "FORTIFY", 1, 1, -1, -1), "Warrior fortifies")
	check("B2 a wake", W.say(1, 7, "WAKE", 1, 1, -1, -1), "Warrior wakes")
	check("B2 an improvement by its name", W.say(1, 7, "IMPROVE:IMPROVEMENT_FARM", 1, 1, 1, 1), "Warrior builds a Farm")
	check("B2 …or as spelt when the game has no name for it",
		W.say(1, 7, "IMPROVE:IMPROVEMENT_OIL_WELL", 1, 1, 1, 1), "Warrior builds an oil well")
	check("B2 an improvement taken down", W.say(1, 7, "REMOVE_IMPROVEMENT:IMPROVEMENT_FARM", 1, 1, 1, 1),
		"Warrior removes a Farm")
	check("B2 an order with a choice in it", W.say(1, 7, "PROMOTE:PROMOTION_X", 1, 1, -1, -1), "Warrior is promoted")
	check("B2 a verb it has no words for is read as spelt", W.say(1, 7, "LAUNCH_INQUISITION", 1, 1, -1, -1),
		"Warrior launch inquisition")
	check("B2 a unit it cannot find", W.say(1, 999, "FORTIFY", 1, 1, -1, -1), "Unit fortifies")
end

-- B3. The beats of a frame are shown one after another, a card held twice
-- as long, and the busy flag is up from the frame's end until the last beat
-- has gone; the overlay's frame clock goes out with it.
do
	local world = peopleWorld()
	world.localPid = 1
	world.clock = 50
	local w = loadWatch(PEOPLE, world)
	local W, ui = w.W, w.ui
	world.players[1].units = { { id = 7, kind = UNIT.WARRIOR, x = 1, y = 1 } }
	W.onBatch(1, "before", 5)
	world.players[1].research = 5
	world.players[1].slots = { 12, 11, -1 }
	world.players[1].units[2] = { id = 9, kind = UNIT.ARCHER, x = 3, y = 4 }
	W.onBatch(1, "after", 5)
	check("B3 the frame's board is read later, not at once", #W.queue, 0)
	check("B3 …it is pending", W.pending ~= nil, true)
	check("B3 busy from the frame's end", w.env.ExposedMembers.CivvisWatchBusy, true)
	check("B3 …with the overlay's frame clock", w.env.ExposedMembers.CivvisWatchSeen, 50)
	local shown = {}
	local cardSeen, cardHiddenAfter = false, nil
	local t = 0
	while t < 20 do
		world.clock = 50 + t
		w.ctx.update(0.1)
		t = t + 0.1
		local caption = ui.text.CaptionText
		if caption ~= nil and shown[#shown] ~= caption then shown[#shown + 1] = caption end
		if ui.hidden.Card == false then cardSeen = true end
		if cardSeen and cardHiddenAfter == nil and ui.hidden.Card == true then cardHiddenAfter = t end
		if w.env.ExposedMembers.CivvisWatchBusy == false then break end
	end
	check("B3 the beats are shown in order", table.concat(shown, " | "),
		"Research: Archery | Policies: out Agoge; in God King | New Archer")
	check("B3 the policy card was put up", cardSeen, true)
	check("B3 …with what went out", ui.text.CardOut, "Agoge")
	check("B3 …and what came in", ui.text.CardIn, "God King")
	check("B3 …named for the seat", ui.text.CardTitle, "Policies · Babylon")
	check("B3 …as tall as its one line, at the least (140)", ui.size and ui.size.Card, 140)
	check("B3 …its back with it", ui.size and ui.size.CardBack, 140)
	check("B3 …and taken down when its beat ended", cardHiddenAfter ~= nil, true)
	-- Read at 0.6 s, then 1.5 s, 3.0 s for the card, 1.5 s: busy until about 6.6 s.
	check("B3 busy until the last beat ended (about 6.6 s)", t > 6.4 and t < 7.0, true)
	check("B3 the flag is down after it", w.env.ExposedMembers.CivvisWatchBusy, false)
	check("B3 the frame clock is still published", w.env.ExposedMembers.CivvisWatchSeen, world.clock)
	check("B3 the camera went to the new unit", world.looks[#world.looks], "3,4")
	check("B3 the Ticker is as tall as its three lines (34 + 3 x 18 + 12)", ui.size and ui.size.Ticker, 100)
	check("B3 …its back with it", ui.size and ui.size.TickerBack, 100)
	check("B3 each beat is in the Ticker", ui.text.TickerText,
		"- Research: Archery[NEWLINE]- Policies: out Agoge; in God King[NEWLINE]- New Archer")
	local beats = records(w.logs, "watch_beat")
	check("B3 each beat is logged", #beats, 3)
	check("B3 …the card one says so", beats[2] and beats[2].card, "Policies")
	check("B3 …with its seat and turn", beats[1] and (beats[1].pid .. ":" .. beats[1].turn), "1:5")
	check("B3 …on the game's own clock (the board read 0.6 s after the frame)",
		beats[1] ~= nil and beats[1].ui >= 50.5 and beats[1].ui <= 50.8, true)
	-- A turn that ends before its beats are shown still puts them on the record.
	do
		local n0 = #records(w.logs, "watch_beat")
		W.turnStart[1] = W.snapshot(1)
		W.queue = { { text = "late one", pid = 1, turn = 5 }, { text = "late two", pid = 1, turn = 5 } }
		W.onTurnEnd()
		local after = records(w.logs, "watch_beat")
		check("B3b unshown beats are logged at the turn's end", #after - n0, 2)
		check("B3b …marked unshown", after[#after] and after[#after].unshown, true)
		check("B3b …in order", after[n0 + 1] and after[n0 + 1].text, "late one")
		check("B3b the queue is empty after", #W.queue, 0)
		local turns = records(w.logs, "watch_seat_turn")
		check("B3b the seat's turn names the seat", turns[#turns] and turns[#turns].name, "Babylon")
	end
	-- B3c. A frame whose orders land late: nothing at the first read (0.6 s),
	-- the research by the second (1.2 s), still before any unit.
	do
		W.queue, W.current = {}, nil
		world.players[1].research = 5
		W.onBatch(1, "before", 6)
		W.onBatch(1, "after", 6)
		local base = W.clock
		local function run(seconds)
			local stop = W.clock + seconds
			while W.clock < stop - 1e-9 do w.ctx.update(0.1) end
		end
		run(0.7)
		check("B3c nothing yet at the first read: read again", W.pending ~= nil, true)
		check("B3c …still busy", w.env.ExposedMembers.CivvisWatchBusy, true)
		world.players[1].research = 4
		run(0.8)
		check("B3c the second read finds it", W.pending, nil)
		check("B3c …and shows it", ui.text.CaptionText, "Research: Pottery")
		W.queue, W.current = {}, nil
		W.onBatch(1, "before", 6)
		W.onBatch(1, "after", 6)
		run(1.6)
		check("B3c a frame that changed nothing is let go after the second read", W.pending, nil)
		w.ctx.update(0.1)
		check("B3c …and holds the agent no longer", w.env.ExposedMembers.CivvisWatchBusy, false)
		W.onBatch(1, "before", 6)
		W.onBatch(1, "after", 6)
		world.players[1].research = 5
		W.onTurnEnd()
		check("B3c the turn's end reads a pending frame at once", W.pending, nil)
		local b = records(w.logs, "watch_beat")
		check("B3c …its beat on the record, unshown", b[#b] and (b[#b].text .. ":" .. tostring(b[#b].unshown)),
			"Research: Archery:true")
		local _ = base
	end
	-- A frame clock jump does not skip beats: one tick is at most half a second.
	W.queue = { { text = "one", pid = 1, turn = 5 }, { text = "two", pid = 1, turn = 5 } }
	w.ctx.update(30)
	check("B3 a long frame starts one beat", ui.text.CaptionText, "one")
	w.ctx.update(30)
	check("B3 …and does not skip it", ui.text.CaptionText, "one")
end

-- B4. A unit action: the caption and the camera, unless it only stands.
do
	local world = peopleWorld()
	world.players[1].units = { { id = 7, kind = UNIT.WARRIOR, x = 1, y = 1 } }
	local w = loadWatch(PEOPLE, world)
	local W, ui = w.W, w.ui
	W.onUnit(1, 7, "MOVE_TO", 1, 1, 4, 1, "unit", 3, 10)
	check("B4 the caption names the action", ui.text.CaptionText, "Warrior moves 3 tiles")
	check("B4 …the seat and its place in the turn", ui.text.CaptionSub, "Babylon · action 3 of 10")
	check("B4 the camera goes to the unit", world.looks[#world.looks], "1,1")
	local looks = #world.looks
	W.onUnit(1, 7, "FORTIFY", 1, 1, -1, -1, "unit", 4, 10)
	check("B4 a stand-still leaves the caption on the last action", ui.text.CaptionText, "Warrior moves 3 tiles")
	check("B4 …and the camera where it was", #world.looks, looks)
	check("B4 …but is in the Ticker", ui.text.TickerText, "- Warrior moves 3 tiles[NEWLINE]- Warrior fortifies")
	local actions = records(w.logs, "watch_action")
	check("B4 both actions are logged", #actions, 2)
	check("B4 …with the unit", actions[1] and actions[1].unit, 7)
	check("B4 …its plot", actions[1] and (actions[1].from[1] .. "," .. actions[1].from[2]), "1,1")
	check("B4 …its target", actions[1] and (actions[1].to[1] .. "," .. actions[1].to[2]), "4,1")
	check("B4 …and the words", actions[2] and actions[2].text, "Warrior fortifies")
	-- More actions than the Ticker keeps: the newest stay.
	for i = 1, 20 do W.addLine("line " .. i) end
	check("B4 the Ticker keeps the newest twelve", #W.lines, 12)
	check("B4 …ending with the last", W.lines[12], "- line 20")
end

-- B3d. A card column with no names says why, and the card is as tall as its
-- longer column (live 12-03: a blank OUT under a 240-high card).
do
	local world = peopleWorld()
	local w = loadWatch(PEOPLE, world)
	local W, ui = w.W, w.ui
	W.startBeat({ text = "Policies: slots Discipline, God King", pid = 1, turn = 5,
		card = { title = "Policies", out = {}, into = { "Discipline", "God King" } } })
	check("B3d policies put in empty slots: OUT says so", ui.text.CardOut, "(2 empty slots)")
	check("B3d …IN names them", ui.text.CardIn, "Discipline[NEWLINE]God King")
	check("B3d …the card fits the longer column (88 + 2 x 18 + 28)", ui.size and ui.size.Card, 152)
	W.current = nil
	W.startBeat({ text = "Policies: slots Discipline", pid = 1, turn = 5,
		card = { title = "Policies", out = {}, into = { "Discipline" } } })
	check("B3d one policy in an empty slot", ui.text.CardOut, "(an empty slot)")
	W.current = nil
	W.startBeat({ text = "Policies: takes out Agoge", pid = 1, turn = 5,
		card = { title = "Policies", out = { "Agoge" }, into = {} } })
	check("B3d a policy taken out: IN says the slot is left empty", ui.text.CardIn, "(left empty)")
	check("B3d …OUT names it", ui.text.CardOut, "Agoge")
	W.current = nil
	local many = {}
	for i = 1, 30 do many[i] = "Policy " .. i end
	W.startBeat({ text = "Policies: slots many", pid = 1, turn = 5,
		card = { title = "Policies", out = {}, into = many } })
	check("B3d a very long change is capped at 420", ui.size and ui.size.Card, 420)
	W.current = nil
	W.startBeat({ text = "New government: Oligarchy", pid = 1, turn = 5,
		card = { title = "Government", out = { "Chiefdom" }, into = { "Oligarchy" } } })
	check("B3d a government card names both", ui.text.CardOut .. ">" .. ui.text.CardIn, "Chiefdom>Oligarchy")
	check("B3d …and is the least height again", ui.size and ui.size.Card, 140)
end

-- B5. Whose turn: the Banner for a CIVVIS seat, nothing over a person's, and
-- at the person's turn the Round panel with every seat's last turn, theirs
-- included.
do
	local world = peopleWorld()
	world.clock = 0
	local w = loadWatch(PEOPLE, world)
	local W, ui = w.W, w.ui
	local function play(pid, turn, change)
		world.localPid, world.turn = pid, turn
		w.reg.events.LocalPlayerTurnBegin()
		if change then change(world.players[pid]) end
		w.reg.events.LocalPlayerTurnEnd()
	end
	world.players[0].units = { { id = 1, kind = UNIT.WARRIOR, x = 1, y = 1 } }
	world.players[1].units = { { id = 2, kind = UNIT.WARRIOR, x = 5, y = 5 }, { id = 3, kind = UNIT.SETTLER, x = 6, y = 6 } }
	play(0, 5, function(st) st.units[1].x = 2; st.research = 5 end)
	world.localPid, world.turn = 1, 5
	w.reg.events.LocalPlayerTurnBegin()
	check("B5 a CIVVIS seat's turn has the Banner", ui.hidden.Banner, false)
	check("B5 …saying turn, leader, civ, seat and agent", ui.text.BannerText,
		"Turn 5 · Hammurabi of Babylon · CIVVIS jack 1 (holy)")
	check("B5 …in the seat's colour", ui.color, 4278255360)
	check("B5 …and its Ticker", ui.hidden.Ticker, false)
	check("B5 …headed with the seat", ui.text.TickerHead, "Turn 5 · Babylon")
	check("B5 no caption is left over", ui.hidden.Caption, true)
	local begun = records(w.logs, "watch_seat_begin")
	check("B5 the seat's turn is logged", begun[1] and begun[1].banner, ui.text.BannerText)
	local st = world.players[1]
	st.units[1].x = 6
	st.units[2] = nil
	st.cities[1] = { id = 1, name = "LOC_CITY_BABYLON", x = 6, y = 6, build = 7777 }
	st.slots = { 12, 11, -1 }
	st.wars = { [2] = true }
	w.reg.events.LocalPlayerTurnEnd()
	play(2, 5, nil)
	check("B5 no round goes up at a CIVVIS seat's turn with a person at the table", ui.hidden.Round, nil)
	-- The person's next turn: what everyone did in the last one.
	world.localPid, world.turn = 0, 6
	w.reg.events.LocalPlayerTurnBegin()
	check("B5 the person's turn has no Banner", ui.hidden.Banner, true)
	check("B5 …nor the CIVVIS Ticker", ui.hidden.Ticker, true)
	check("B5 the Round goes up at the person's turn", ui.hidden.Round, false)
	check("B5 …for the turn before", ui.text.RoundTitle, "Turn 5 · every seat side by side")
	local lines = {}
	for line in (ui.text.RoundText .. "[NEWLINE][NEWLINE]"):gmatch("(.-)%[NEWLINE%]%[NEWLINE%]") do
		lines[#lines + 1] = line
	end
	check("B5 …a line per seat, the person's included", #lines, 3)
	check("B5 …the person's first, by their name", lines[1],
		"Ada: researching Archery · units: 1 moved, 0 new, 0 lost")
	check("B5 …the CIVVIS seat's turn read the same way", lines[2],
		"Babylon: researching Pottery · policies in: God King; out: Agoge · founded Babylon"
		.. " · builds Babylon: Monument · declares war on Arabia · units: 1 moved, 0 new, 0 lost, 1 used")
	check("B5 …and the seat that did nothing", lines[3], "Arabia: researching Pottery · units: 0 moved, 0 new, 0 lost")
	-- Three seats, a blank line between: 5 lines, 48 + 90 + 16 high.
	check("B5 the round panel is as tall as its lines", w.ui.size and w.ui.size.Round, 154)
	local round = records(w.logs, "watch_round")
	check("B5 the round is logged", #round, 1)
	check("B5 …its turn", round[1] and round[1].turn, 5)
	check("B5 …its seats", round[1] and round[1].seats, 3)
	check("B5 …the same lines", round[1] and round[1].lines and round[1].lines[2], lines[2])
	local turns = records(w.logs, "watch_seat_turn")
	check("B5 every seat's turn is logged", #turns, 3)
	local babylon = turns[2] or {}
	check("B5 …the person's marked", turns[1] and turns[1].person, true)
	check("B5 …a CIVVIS seat's not", babylon.person, false)
	check("B5 …with its counts (moved/new/lost/used: the founding Settler is used, not lost)",
		(babylon.moved or "?") .. "/" .. (babylon.new or "?") .. "/" .. (babylon.lost or "?") .. "/" .. (babylon.used or "?"),
		"1/0/0/1")
	check("B5 …its policies", babylon.policies_in and babylon.policies_in[1], "God King")
	check("B5 …its city", babylon.founded and babylon.founded[1], "Babylon")
	check("B5 …its diplomacy", babylon.diplomacy and babylon.diplomacy[1], "Declares war on Arabia")
	check("B5 …and its line", babylon.line, lines[2])
	-- The Round stays its 12 s with a person at the table, then goes.
	for _ = 1, 23 do w.ctx.update(0.5) end
	check("B5 the round is still up at 11.5 s", ui.hidden.Round, false)
	w.ctx.update(0.5)
	check("B5 …and gone at 12 s", ui.hidden.Round, true)
	-- Each round goes up once.
	w.reg.events.LocalPlayerTurnBegin()
	check("B5 a round is not put up twice", #records(w.logs, "watch_round"), 1)
end

-- B6. Nobody at the Mac: the round goes up as the first CIVVIS seat begins.
do
	local config = {}
	for k, v in pairs(PEOPLE) do config[k] = v end
	config.HotseatHumanSeats = {}
	config.HotseatSeats = { 2, 1 }
	local world = peopleWorld()
	local w = loadWatch(config, world)
	local ui = w.ui
	for _, pid in ipairs({ 1, 2 }) do
		world.localPid, world.turn = pid, 5
		w.reg.events.LocalPlayerTurnBegin()
		w.reg.events.LocalPlayerTurnEnd()
	end
	check("B6 no round during the turn", ui.hidden.Round, nil)
	world.localPid, world.turn = 2, 6
	w.reg.events.LocalPlayerTurnBegin()
	check("B6 not at a later seat's turn begin", ui.hidden.Round, nil)
	world.localPid, world.turn = 1, 6
	w.reg.events.LocalPlayerTurnBegin()
	check("B6 at the first seat's turn begin", ui.hidden.Round, false)
	check("B6 …for the turn before", ui.text.RoundTitle, "Turn 5 · every seat side by side")
	check("B6 …8 s with nobody to read it longer", w.W.roundLeft, 8)
	-- `--no-watch-round`.
	config.HotseatWatchRound = false
	local quiet = loadWatch(config, peopleWorld())
	for _, pid in ipairs({ 1, 2 }) do
		quiet.env.Game.GetLocalPlayer = function() return pid end
		quiet.reg.events.LocalPlayerTurnBegin()
		quiet.reg.events.LocalPlayerTurnEnd()
	end
	quiet.env.Game.GetCurrentGameTurn = function() return 6 end
	quiet.env.Game.GetLocalPlayer = function() return 1 end
	quiet.reg.events.LocalPlayerTurnBegin()
	check("B6 --no-watch-round: no round", quiet.ui.hidden.Round, nil)
	check("B6 …and none logged", #records(quiet.logs, "watch_round"), 0)
end

-- B7. The person's own turn, narrated once a second in the same words.
do
	local world = peopleWorld()
	world.players[0].units = { { id = 1, kind = UNIT.WARRIOR, x = 1, y = 1 },
		{ id = 2, kind = UNIT.SETTLER, x = 4, y = 4 }, { id = 3, kind = UNIT.ARCHER, x = 6, y = 6 } }
	local w = loadWatch(PEOPLE, world)
	local ui = w.ui
	world.localPid, world.turn = 0, 8
	w.reg.events.LocalPlayerTurnBegin()
	world.players[0].units[1].x = 3
	w.ctx.update(0.5)
	check("B7 nothing is read before a second has passed", #records(w.logs, "watch_beat"), 0)
	w.ctx.update(0.5)
	check("B7 the person's move is in the Ticker", ui.text.TickerText, "- Warrior moves 2 tiles")
	check("B7 …and shown", ui.hidden.Ticker, false)
	local mine = records(w.logs, "watch_beat")
	check("B7 …logged as theirs", mine[1] and mine[1].mine, true)
	check("B7 …with their seat and the turn", mine[1] and (mine[1].pid .. ":" .. mine[1].turn), "0:8")
	-- A settler that founds is not lost; an archer that dies is.
	table.remove(world.players[0].units, 2)
	world.players[0].cities[1] = { id = 1, name = "LOC_CITY_ROME", x = 4, y = 4, build = 0 }
	w.ctx.update(0.5)
	w.ctx.update(0.5)
	check("B7 a city founded, its settler not called gone", ui.text.TickerText,
		"- Warrior moves 2 tiles[NEWLINE]- Founds Rome")
	world.players[0].units[2] = nil
	world.cityAt["4,4"] = world.players[0].cities[1]
	world.players[0].units[1].x, world.players[0].units[1].y = 4, 4
	w.reg.events.LocalPlayerTurnEnd()
	check("B7 the last second is read at the turn's end", ui.text.TickerText,
		"- Warrior moves 2 tiles[NEWLINE]- Founds Rome[NEWLINE]- Warrior reaches Rome[NEWLINE]- Archer is gone")
	local before = #records(w.logs, "watch_beat")
	world.players[0].units[1].x = 1
	w.ctx.update(0.5)
	w.ctx.update(0.5)
	check("B7 nothing is read after it", #records(w.logs, "watch_beat"), before)
	-- `HotseatWatchMine = false`: the person's turn is not narrated.
	local config = {}
	for k, v in pairs(PEOPLE) do config[k] = v end
	config.HotseatWatchMine = false
	local world2 = peopleWorld()
	world2.players[0].units = { { id = 1, kind = UNIT.WARRIOR, x = 1, y = 1 } }
	local off = loadWatch(config, world2)
	world2.localPid = 0
	off.reg.events.LocalPlayerTurnBegin()
	world2.players[0].units[1].x = 3
	off.ctx.update(0.5)
	off.ctx.update(0.6)
	check("B7 HotseatWatchMine false: nothing narrated", #records(off.logs, "watch_beat"), 0)
end

-- B8. What the log says is JSON, even with quotes, backslashes and new lines
-- in a name.
do
	local world = peopleWorld()
	local w = loadWatch(PEOPLE, world)
	w.W.report("watch_beat", { { "pid", 1 }, { "text", 'Ur "Old" \\ Town\nnorth' }, { "share", 0.5 },
		{ "big", 1000 }, { "none", nil }, { "list", { 1, "a", true } } })
	local rec = records(w.logs, "watch_beat")[1] or {}
	check("B8 a name with quotes and a backslash survives", rec.text, 'Ur "Old" \\ Town north')
	check("B8 a fraction", rec.share, 0.5)
	check("B8 a round number", rec.big, 1000)
	check("B8 nothing is null", rec.none, NULL)
	check("B8 a list", rec.list and rec.list.n, 3)
	check("B8 every record is flushed", w.logs[#w.logs]:find('"kind":"watch_flush"', 1, true) ~= nil, true)
	check("B8 the run is named", rec.run, "watch-test")
	check("B8 …and the context", rec.ctx, "watch")
end

-- B8a. One CIVVIS window: the list alone, with whose turn it is, which player,
-- the swap the card showed and each action. The log still has the round.
do
	local config = {}
	for key, value in pairs(PEOPLE) do config[key] = value end
	config.HotseatWatchOneWindow, config.HotseatHumanSeats = true, {}
	local world = peopleWorld()
	local w = loadWatch(config, world)
	local W, ui = w.W, w.ui
	local function others()
		local shown = {}
		for _, name in ipairs({ "Banner", "Caption", "Card", "Round" }) do
			if ui.hidden[name] == false then shown[#shown + 1] = name end
		end
		return table.concat(shown, " ")
	end
	for _, pid in ipairs({ 1, 2 }) do
		world.localPid, world.turn = pid, 5
		w.reg.events.LocalPlayerTurnBegin()
		w.reg.events.LocalPlayerTurnEnd()
	end
	world.localPid, world.turn = 1, 6
	w.reg.events.LocalPlayerTurnBegin()
	check("B8a the list is up", ui.hidden.Ticker, false)
	check("B8a …under the turn and the leader", ui.text.TickerHead, "Turn 6 · Hammurabi of Babylon")
	check("B8a …with the player's name", ui.text.TickerText, "CIVVIS jack 1 (holy)")
	check("B8a the round is on the record", #records(w.logs, "watch_round"), 1)
	check("B8a …and on no panel", others(), "")
	W.startBeat({ pid = 1, turn = 6, text = "Policies: out Agoge; in God King",
		card = { title = "Policies", out = { "Agoge" }, into = { "God King" } } })
	check("B8a a policy swap is a line", ui.text.TickerText,
		"CIVVIS jack 1 (holy)[NEWLINE]- Policies: out Agoge; in God King")
	check("B8a …and no second window", others(), "")
end

-- B8b. The yield icons: on through a CIVVIS seat's turn, put back after the
-- seat change that drops them, and never touched in the person's own turn.
do
	local world = peopleWorld()
	local w = loadWatch(PEOPLE, world)
	local ICONS = "layer Yield_Icons"
	local function turnOf(pid)
		world.localPid, world.layers = pid, {}
		w.reg.events.LocalPlayerTurnBegin()
		for _ = 1, 4 do w.ctx.update(0.3) end
		return world.layers[ICONS] == true
	end
	check("B8b no icons in the person's turn", turnOf(0), false)
	check("B8b icons in a CIVVIS seat's turn", turnOf(1), true)
	check("B8b …turned on once, not every frame", world.layersOn, 1)
	check("B8b …and again after the next seat change", turnOf(2), true)
	world.layers = {}
	for _ = 1, 4 do w.ctx.update(0.3) end
	check("B8b …and after a lens dropped them inside the turn", world.layers[ICONS], true)
	check("B8b the person's next turn is theirs", turnOf(0), false)
end

-- B9. Armed only under the key: without it the context hides itself and
-- listens to nothing.
do
	local armed = loadWatch(PEOPLE, peopleWorld())
	check("B9 armed: shown", armed.ctx.hidden, false)
	check("B9 …listening to turn begin", type(armed.reg.events.LocalPlayerTurnBegin), "function")
	check("B9 …and turn end", type(armed.reg.events.LocalPlayerTurnEnd), "function")
	for _, name in ipairs({ "CivvisWatchBatch", "CivvisWatchUnit", "CivvisWatchGo" }) do
		check("B9 …and to " .. name, type(armed.reg.luaEvents[name]), "function")
	end
	check("B9 …with a frame update", type(armed.ctx.update), "function")
	check("B9 …the busy flag down", armed.env.ExposedMembers.CivvisWatchBusy, false)
	check("B9 …and says so", #records(armed.logs, "watch_armed"), 1)
	check("B9 a handler that throws is caught", pcall(armed.reg.luaEvents.CivvisWatchUnit, nil, nil, {}), true)
	armed.ctx.shutdown()
	check("B9 shutting down lowers the flag", armed.env.ExposedMembers.CivvisWatchBusy, false)
	for name, config in pairs({
		["without HotseatWatch"] = { Hotseat = true, HotseatSeats = { 1 } },
		["HotseatWatch outside hotseat"] = { HotseatWatch = true },
		["a key that is not true"] = { Hotseat = true, HotseatWatch = "yes" },
	}) do
		local off = loadWatch(config, peopleWorld())
		check("B9 " .. name .. ": hidden", off.ctx.hidden, true)
		check("B9 " .. name .. ": no turn listener", off.reg.events.LocalPlayerTurnBegin, nil)
		check("B9 " .. name .. ": no agent listener", next(off.reg.luaEvents), nil)
		check("B9 " .. name .. ": no frame update", off.ctx.update, nil)
		check("B9 " .. name .. ": no busy flag", off.env.ExposedMembers.CivvisWatchBusy, nil)
		check("B9 " .. name .. ": nothing logged", #off.logs, 0)
	end
end

-- B10. Every control the script draws is in its XML (a missing one is a
-- silent no-op behind pcall).
do
	local source = assert(io.open(here .. "/CivvisWatch.lua")):read("*a")
	local xml = assert(io.open(here .. "/CivvisWatch.xml")):read("*a")
	local ids = {}
	for id in xml:gmatch('ID="([%w_]+)"') do ids[id] = true end
	local used, missing = {}, {}
	for name in source:gmatch('show%("([%w_]+)"') do used[name] = true end
	for name in source:gmatch('text%("([%w_]+)"') do used[name] = true end
	for name in source:gmatch("Controls%.([%w_]+)") do used[name] = true end
	for call in source:gmatch('fit%(([^)]*)%)') do
		for name in call:gmatch('"([%w_]+)"') do used[name] = true end
	end
	local count = 0
	for name in pairs(used) do
		count = count + 1
		if not ids[name] then missing[#missing + 1] = name end
	end
	table.sort(missing)
	check("B10 the script draws controls", count >= 10, true)
	check("B10 every one of them is in CivvisWatch.xml", table.concat(missing, ","), "")
end

-- ======================================================================
-- C. THE TWO TOGETHER
-- ======================================================================

-- The agent's seat (0) is a CIVVIS seat here: a table nobody is at.
local SELF_PLAY = {}
for k, v in pairs(PEOPLE) do SELF_PLAY[k] = v end
SELF_PLAY.HotseatSeats, SELF_PLAY.HotseatHumanSeats = { 0, 1 }, {}
SELF_PLAY.HotseatNames = { ["0"] = "CIVVIS jack 1", ["1"] = "CIVVIS jack 2" }

-- C1. The agent raises exactly the events the overlay listens to.
do
	local overlay = assert(io.open(here .. "/CivvisWatch.lua")):read("*a")
	local raised, heard = {}, {}
	for name in AGENT_SOURCE:gmatch("LuaEvents%.(CivvisWatch%w+)%(") do raised[name] = true end
	for name in overlay:gmatch("LuaEvents%.(CivvisWatch%w+)%.Add") do heard[name] = true end
	local function keys(t)
		local out = {}
		for k in pairs(t) do out[#out + 1] = k end
		table.sort(out)
		return table.concat(out, ",")
	end
	check("C1 the agent's watch events", keys(raised), "CivvisWatchBatch,CivvisWatchGo,CivvisWatchUnit")
	check("C1 …are the overlay's", keys(heard), keys(raised))
	-- The arguments the agent sent, read by the overlay.
	local world = peopleWorld()
	world.players[0].units = { { id = 10, kind = UNIT.WARRIOR, x = 1, y = 1 } }
	local w = loadWatch(SELF_PLAY, world)
	assert(AGENT_AIM ~= nil, "part A recorded no CivvisWatchUnit")
	w.W.onUnit(unpack(AGENT_AIM, 1, AGENT_AIM.n))
	check("C1 the agent's own CivvisWatchUnit reads as the action", w.ui.text.CaptionText, "Warrior moves 1 tile")
	check("C1 …as action 1 of 2", w.ui.text.CaptionSub, "Rome · action 1 of 2")
end

-- C2. One LuaEvents, one ExposedMembers, one clock: the overlay shows what
-- the frame decided while the agent's first unit waits for it.
do
	HANDLERS = {}
	local world = peopleWorld()
	world.localPid = 0
	world.players[0].units = { { id = 10, kind = UNIT.WARRIOR, x = 1, y = 1 }, { id = 11, kind = UNIT.WARRIOR, x = 5, y = 5 } }
	local w = loadWatch(SELF_PLAY, world, { luaEvents = LuaEvents, exposed = ExposedMembers,
		clock = function() return NOW end })
	check("C2 the overlay listens on the agent's LuaEvents", HANDLERS.CivvisWatchUnit ~= nil, true)
	reset()
	warrior(10, 1, 1)
	warrior(11, 5, 5)
	-- The frame chooses a technology: as in the game, it lands a moment after
	-- the frame (0.3 s), when the board read at the frame's end shows nothing.
	local frameAt = NOW
	applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 1), row(11, "MOVE_TO", 6, 5) })
	check("C2 nothing to show at the frame's end", #w.W.queue, 0)
	check("C2 …the overlay reads the board later", w.W.pending ~= nil, true)
	check("C2 …and the agent sees it busy", ExposedMembers.CivvisWatchBusy, true)
	local namedAt, firstBeatAt
	for _ = 1, 100 do
		NOW = NOW + 0.1
		if NOW >= frameAt + 0.3 then world.players[0].research = 5 end
		w.ctx.update(0.1)
		if firstBeatAt == nil and w.ui.text.CaptionText == "Research: Archery" then firstBeatAt = NOW end
		queue.drain(player, PID, 7)
		if namedAt == nil and named() ~= "" then namedAt = NOW end
	end
	check("C2 the beat was shown", firstBeatAt ~= nil, true)
	check("C2 the first unit is named only after it (1.5 s)",
		namedAt ~= nil and firstBeatAt ~= nil and namedAt - firstBeatAt >= 1.5 - 1e-6, true)
	check("C2 the overlay's caption is the agent's last action", w.ui.text.CaptionText, "Warrior moves 1 tile")
	check("C2 …said as the seat's second", w.ui.text.CaptionSub, "Rome · action 2 of 2")
	check("C2 …and the frame's research is in the seat's Ticker first",
		(w.ui.text.TickerText or ""):sub(1, 20), "- Research: Archery[")
	check("C2 …and both units went out in the end", ops(), "UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
	-- An overlay whose frames stop with a beat still up holds the agent 2 s, no more.
	reset()
	warrior(12, 1, 1)
	w.W.queue = { { text = "a long beat", pid = 0, turn = 7, hold = 60 } }
	w.ctx.update(0.1)
	applyOrders(player, PID, 7, { row(12, "MOVE_TO", 2, 1) })
	check("C2 a beat on screen holds the agent", ExposedMembers.CivvisWatchBusy, true)
	drainAt(101.9)
	check("C2 …while the overlay's last frame is under 2 s old", named(), "")
	drainAt(102.2)
	check("C2 …and not once its frames have stopped", named(), "12")
	HANDLERS = {}
end

-- C3. A filmed table. Interleaved walks on distant fronts are issued in two
-- shots, with the original lead, captions, targets and settlement checks.
do
	local oldDistance = Map.GetPlotDistance
	Map.GetGridSize = function() return 74, 46 end
	Map.GetPlotDistance = function(x, y, tx, ty)
		local d = math.abs(x - tx)
		return math.max(math.min(d, 74 - d), math.abs(y - ty))
	end
	WATCH.HotseatHumanSeats = {}
	local function frame()
		reset()
		warrior(10, 72, 12)
		warrior(20, 33, 29)
		warrior(11, 2, 14)
		warrior(21, 36, 30)
		applyOrders(player, PID, 7, { row(10, "MOVE_TO", 73, 12), row(20, "MOVE_TO", 32, 29),
			row(11, "MOVE_TO", 3, 14), row(21, "MOVE_TO", 37, 30) })
	end
	frame()
	check("C3 a front across the seam is together", table.concat(queue.order, ","), "10,11,20,21")
	check("C3 all walks still pending", queue.pendingCount(), 4)
	for i, id in ipairs({ 10, 11, 20, 21 }) do
		local at = 100 + (i - 1) * 1.6
		drainAt(at)
		check("C3 a lead before " .. id, #host.ops, i - 1)
		drainAt(at + 0.61)
		host.arrive(id)
		pace.settle(PID, id)
	end
	drainAt(110)
	check("C3 each walk named once", named(), "10,11,20,21")
	check("C3 each walk sent once", sent(), named())
	check("C3 the queue drained", queue.pendingCount(), 0)
	check("C3 the same destinations", table.concat({ host.units[10].x, host.units[11].x,
		host.units[20].x, host.units[21].x }, ","), "73,3,32,37")
	local world = peopleWorld()
	world.localPid = PID
	local w = loadWatch(SELF_PLAY, world)
	w.env.Map = Map
	local zoom
	w.env.UI.LookAtPlot = function(x, y, z)
		world.looks[#world.looks + 1] = x .. "," .. y
		zoom = z
	end
	for _, event in ipairs(fired("CivvisWatchUnit")) do w.W.onUnit(unpack(event, 1, event.n)) end
	check("C3 one wide shot per front", table.concat(world.looks, " "), "0,13 34,29")
	check("C3 a wide zoom", zoom, 0.84)
	check("C3 four actions logged", #records(w.logs, "watch_action"), 4)
	check("C3 two fresh aims logged", #records(w.logs, "watch_camera"), 2)
	w.W.startBeat({ text = "Builds", x = 35, y = 29, pid = 0, turn = 5 })
	check("C3 a nearby city shares the shot", #world.looks, 2)
	w.W.onUnit(0, 10, "MOVE_TO", 72, 11, 2, 11)
	w.W.onGo(0, 10, "MOVE_TO", 2, 11)
	check("C3 no second pan on a long walk across the seam", #world.looks, 3)
	check("C3 the midpoint is local", world.looks[3], "0,11")
	w.W.onUnit(0, 11, "MOVE_TO", 4, 11, 9, 11)
	check("C3 the destination must fit too", world.looks[4], "6,11")
	w.env.UI.GetMapLookAtWorldTarget = function() return 60, 11 end
	w.env.UI.GetPlotCoordFromWorld = function(x, y) return x, y end
	w.env.UI.GetMapZoom = function() return zoom end
	w.W.onUnit(0, 11, "MOVE_TO", 4, 11, 9, 11)
	check("C3 a native pan is caught", #world.looks, 5)
	w.env.UI.GetMapLookAtWorldTarget = function() return 6, 11 end
	w.env.UI.GetMapZoom = function() return 0.2 end
	w.W.look(4, 11)
	check("C3 a native zoom change is caught", #world.looks, 6)
	w.W.onUnit(0, 11, "MOVE_TO", 20, 11, 32, 11)
	check("C3 a distant walk starts on the unit", world.looks[7], "20,11")
	w.W.onGo(0, 11, "MOVE_TO", 32, 11)
	check("C3 a distant walk reaches the destination", world.looks[8], "32,11")
	w.W.onTurnEnd()
	check("C3 the next seat inherits no aim", w.W.view, nil)
	w.env.UI.LookAtPlot = function(x, y, z)
		if z then error("no zoom control") end
		world.looks[#world.looks + 1] = x .. "," .. y
	end
	w.W.onUnit(0, 10, "MOVE_TO", 51, 20, 55, 20)
	check("C3 plain pan on failure", world.looks[9], "51,20")
	check("C3 never cache a failed camera aim", w.W.view, nil)
	check("C3 camera failure loses no action", #records(w.logs, "watch_action"), 9)

	-- Order-sensitive rows form boundaries. A move may not pass another
	-- route touching it even if it would fit the current view.
	local function three(x, tx, middle, extra, formation)
		reset()
		warrior(10, 1, 6)
		warrior(20, x, 6)
		host.units[20].formation = formation
		warrior(11, 9, 6)
		applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 6),
			row(20, middle or "MOVE_TO", tx, 6), row(11, "MOVE_TO", 10, 6), extra })
		return table.concat(queue.order, ",")
	end
	check("C3 a distant move can wait", three(30, 29), "10,11,20")
	check("C3 touching walks cannot pass", three(12, 11), "10,20,11")
	check("C3 an escorted unit stays in order", three(30, 29, nil, nil, 2), "10,20,11")
	check("C3 a strike stays in order", three(30, 29, "ATTACK"), "10,20,11")
	check("C3 a sequence stays in order", three(30, 29, nil, row(20, "FORTIFY")), "10,20,11")
	check("C3 the follow-up stays attached", queue.pending[20].rows[2].verb, "FORTIFY")

	-- Different instructions can share a shot while keeping their exact
	-- positions in the drain. A quiet row takes no camera time.
	do
		reset()
		warrior(10, 15, 12)
		warrior(11, 21, 13)
		warrior(12, 45, 26)
		warrior(13, 24, 16)
		applyOrders(player, PID, 7, { row(10, "MOVE_TO", 16, 12), row(11, "ATTACK", 22, 13),
			row(12, "FORTIFY"), row(13, "MOVE_TO", 25, 16) })
		check("C3b combat and quiet actions keep their order", table.concat(queue.order, ","), "10,11,12,13")
		for _, id in ipairs({ 10, 11, 13 }) do
			local center = pace.centers and pace.centers[id]
			check("C3b shared shot for " .. id, center and (center.x .. "," .. center.y), "20,14")
		end
		local shared = loadWatch(SELF_PLAY, peopleWorld())
		shared.env.Map = Map
		local shots = 0
		shared.env.UI.LookAtPlot = function() shots = shots + 1 end
		for _, id in ipairs(queue.order) do
			local u, item, c = host.units[id], queue.pending[id].rows[1], pace.centers[id]
			shared.W.onUnit(PID, id, item.verb, u.x, u.y, item.x or -1, item.y or -1,
				"unit", 1, 4, c and c.x, c and c.y)
		end
		check("C3b one camera move covers the fight and both walks", shots, 1)
		check("C3b all four rows remain on the action log", #records(shared.logs, "watch_action"), 4)
		-- The unit's actual plot at dispatch can differ from the forecast.
		shared.W.onUnit(PID, 13, "MOVE_TO", 40, 16, 41, 16, "unit", 1, 1, 20, 14)
		check("C3b the fresh position overrides the plan", shots, 2)
		check("C3b actual origin and destination fit", shared.W.view.x, 40)

		reset()
		warrior(10, 71, 12)
		warrior(11, 6, 17)
		host.units[11].formation = 2
		applyOrders(player, PID, 7, { row(10, "MOVE_TO", 72, 12), row(10, "MOVE_TO", 73, 12),
			row(11, "MOVE_TO", 7, 18) })
		check("C3b linked and sequenced units stay in order", table.concat(queue.order, ","), "10,11")
		check("C3b follow-up leg stays on its unit", queue.pending[10].rows[2].x, 73)
		local aim = pace.centers[10]
		check("C3b both legs fit with the linked unit across the seam", aim and aim.x, 2)
		check("C3b both legs share the height", aim and aim.y, 15)
		check("C3b both use the same view", pace.centers[11] == aim, true)

		-- A shot must fit even the last leg. A long journey falls back
		-- to following the live unit, including its destination.
		queue.pending[10].rows[2].x = 13
		pace.groupWalks(PID, queue)
		check("C3b no promise for an overlong chain", pace.centers[10], nil)
		check("C3b the next actor starts afresh", pace.centers[11].x, 6)
		queue.pending[10].rows[2].x = 73
		queue.pending[10].departure_wait = true
		pace.groupWalks(PID, queue)
		check("C3b an uncertain departure has no camera prediction", pace.centers[10], nil)
	end

	-- Three areas. Stay on the first, visit the nearby pair as one group,
	-- then cross to the distant walk. The seam counts as a short crossing.
	local function areas(ax, bx, cx, dx)
		reset()
		warrior(10, ax, 10)
		warrior(20, bx, 10)
		warrior(30, cx, 10)
		warrior(31, dx, 10)
		applyOrders(player, PID, 7, { row(10, "MOVE_TO", ax + 1, 10),
			row(20, "MOVE_TO", bx + 1, 10), row(30, "MOVE_TO", cx + 1, 10),
			row(31, "MOVE_TO", dx + 1, 10) })
		return table.concat(queue.order, ",")
	end
	check("C3 nearest whole region", areas(2, 34, 15, 19), "10,30,31,20")
	check("C3 shortest route can cross the seam", areas(70, 36, 10, 14), "10,30,31,20")
	check("C3 equal distance keeps the earlier region", areas(25, 40, 8, 12), "10,20,30,31")
	reset()
	warrior(10, 2, 10)
	warrior(20, 30, 10)
	warrior(30, 14, 10)
	applyOrders(player, PID, 7, { row(10, "MOVE_TO", 3, 10),
		row(20, "MOVE_TO", 21, 10), row(30, "MOVE_TO", 20, 10) })
	check("C3 a nearer group must not pass an adjacent destination", table.concat(queue.order, ","), "10,20,30")

	local cityWorld = peopleWorld()
	cityWorld.localPid = PID
	local cities = loadWatch(SELF_PLAY, cityWorld)
	cities.env.Map = Map
	cities.W.queue = {
		{ text = "A", x = 70, y = 11, pid = 0, turn = 7 },
		{ text = "B", x = 2, y = 16, pid = 0, turn = 7 },
		{ text = "C", x = 4, y = 17, pid = 0, turn = 7 },
		{ text = "D", x = 31, y = 12, pid = 0, turn = 7 },
	}
	local shown = {}
	while #cities.W.queue > 0 do
		cities.W.startBeat(table.remove(cities.W.queue, 1))
		shown[#shown + 1] = cities.W.current.beat.text
	end
	check("C3 nearby city decisions share one shot across the seam", #cityWorld.looks, 2)
	check("C3 every city decision keeps its place", table.concat(shown), "ABCD")
	check("C3 every city decision is reported", #records(cities.logs, "watch_beat"), 4)
	check("C3 all three nearby cities fit across the seam", cityWorld.looks[1], "0,14")
	local function firstCity(following)
		cities.W.view = nil
		cities.W.queue = { following, { text = "C", x = 29, y = 18, pid = 0, turn = 7 } }
		cities.W.startBeat({ text = "A", x = 20, y = 12, pid = 0, turn = 7 })
		return cityWorld.looks[#cityWorld.looks]
	end
	check("C3 a handoff ends the shot", firstCity({ x = 28, y = 17, pid = 1, turn = 7 }), "20,12")
	check("C3 a turn ends the shot", firstCity({ x = 28, y = 17, pid = 0, turn = 8 }), "20,12")
	check("C3 a decision without a location ends the group", firstCity({ pid = 0, turn = 7 }), "20,12")

	Map.GetPlotDistance = oldDistance
	frame()
	check("C3 opposite edges on a flat map stay separate", table.concat(queue.order, ","), "10,20,21,11")
	Map.GetGridSize = function() error("no map") end
	frame()
	check("C3 failed board read preserves order", table.concat(queue.order, ","), "10,20,11,21")
	Map.GetGridSize = function() return 74, 46 end
	WATCH.HotseatHumanSeats = { 1 }
	check("C3 a person at the table keeps the old queue", three(30, 29), "10,20,11")
	check("C3b no planned camera moves with a human player", pace.centers, nil)
	WATCH.HotseatHumanSeats, Map.GetGridSize = nil, nil
end

-- C4. A deal and then a research screen covered the start of a watched
-- turn. Keep each decision and unit on the clock once the map returns.
do
	local screen
	local function show(w)
		w.env.ContextPtr.LookUpControl = function(_, path)
			if path == "/InGame/DiplomacyActionView" and screen == "error" then error("gone") end
			return { IsHidden = function() return path ~= "/InGame/" .. (screen or "") end }
		end
		w.W.onTurnBegin()
	end
	reset()
	HANDLERS = {}
	warrior(10, 1, 1)
	local world = peopleWorld()
	world.localPid = 0
	world.players[0].units = { { id = 10, kind = UNIT.WARRIOR, x = 1, y = 1 } }
	local w = loadWatch(SELF_PLAY, world, { luaEvents = LuaEvents, exposed = ExposedMembers,
		clock = function() return NOW end })
	local function ticks(n)
		for _ = 1, n do
			NOW = NOW + 0.1
			w.ctx.update(0.1)
			queue.drain(player, PID, 7)
		end
	end
	screen = "DiplomacyDealView"
	show(w)
	applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 1) })
	world.players[0].research = 5
	ticks(15)
	check("C4 read the board behind the deal", #w.W.queue, 1)
	check("C4 keep the choice for the map", #records(w.logs, "watch_beat"), 0)
	screen = "TechCivicCompletedPopup"
	ticks(12)
	check("C4 no name behind the research screen", named(), "")
	screen = nil
	ticks(1)
	check("C4 the research choice appears first", w.ui.text.CaptionText, "Research: Archery")
	ticks(16)
	check("C4 one unit named on the map", named(), "10")
	screen = "DiplomacyActionView"
	ticks(9)
	check("C4 an interruption during the lead holds the move", sent(), "")
	local shots = #world.looks
	w.env.UI.GetMapLookAtWorldTarget = function() return 40, 31 end
	w.env.UI.GetPlotCoordFromWorld = function(x, y) return x, y end
	w.env.UI.GetMapZoom = function() return 0.84 end
	screen = nil
	ticks(2)
	check("C4 restore a displaced camera once", #world.looks, shots + 1)
	check("C4 restore the move's own view", world.looks[shots + 1], world.looks[shots])
	check("C4 the move goes out once", sent(), "10")
	check("C4 one caption through both screens", #records(w.logs, "watch_action"), 1)
	check("C4 one decision through both screens", #records(w.logs, "watch_beat"), 1)
	screen = "DiplomacyDealView"
	ticks(7)
	check("C4 one shared limit for the turn", ExposedMembers.CivvisWatchBusy, false)
	w.W.onTurnEnd()
	check("C4 no pause between seats", ExposedMembers.CivvisWatchBusy, false)
	check("C4 the seat records its time under popups", records(w.logs, "watch_seat_turn")[1].covered_seconds, 4)
	w.W.onTurnBegin()
	ticks(1)
	check("C4 a new turn can wait again", ExposedMembers.CivvisWatchBusy, true)
	ticks(42)
	check("C4 a stuck popup cannot stall play", ExposedMembers.CivvisWatchBusy, false)
	w.W.onTurnEnd()
	screen = "error"
	w.W.onTurnBegin()
	ticks(1)
	check("C4 a failed lookup releases the agent", ExposedMembers.CivvisWatchBusy, false)
	HANDLERS = {}

	screen = "DiplomacyActionView"
	local human = peopleWorld()
	human.localPid = 1
	local h = loadWatch(PEOPLE, human)
	show(h)
	h.ctx.update(0.1)
	check("C4 no extra hold on a table with a person", h.env.ExposedMembers.CivvisWatchBusy, false)
end

-- ======================================================================
-- D. WITHOUT THE KEY: AS BEFORE
-- ======================================================================

local function paceOn(config)
	local _, _, p = loadAgent(config)
	return p.on
end
check("D a hotseat game without --watch has no pace", paceOn({ Hotseat = true, CivvisDecides = true }), false)
check("D --watch outside hotseat has none", paceOn({ HotseatWatch = true, CivvisDecides = true }), false)
check("D the person-facing install has none",
	paceOn({ Hotseat = true, HotseatWatch = true, RequireHarness = true, HotseatSeats = { 1 }, HarnessRun = "x" }), false)
check("D a stub seat (CivvisDecides false) has none",
	paceOn({ Hotseat = true, HotseatWatch = true, CivvisDecides = false }), false)
check("D a key that is not true is not the key",
	paceOn({ Hotseat = true, HotseatWatch = "yes", CivvisDecides = true }), false)

-- The last load is the plain hotseat seat: the first order goes out at once.
applyOrders, queue, pace = loadAgent({ Hotseat = true, HotseatSeat = 0, Rehost = false, CivvisDecides = true })
reset()
warrior(10, 1, 1)
warrior(11, 5, 5)
applyOrders(player, PID, 7, { row(10, "MOVE_TO", 2, 1), row(11, "MOVE_TO", 6, 5) })
check("D without --watch both first orders go out of applyOrders", ops(), "UNITOPERATION_MOVE_TO,UNITOPERATION_MOVE_TO")
check("D …no watch event is raised", #FIRED, 0)
queue.drain(player, PID, 7)
check("D …the drain holds nothing for a pace", pace.holds(PID, 10, row(10, "MOVE_TO", 2, 1), 1, 1), false)
check("D …spares no tick", pace.spare(), false)
check("D …and lingers for nothing", pace.lingers(), false)

if failures > 0 then
	say(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
say("\nall hotseat watch checks passed")
