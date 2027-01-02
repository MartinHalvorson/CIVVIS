-- A save loaded from inside a running game: what the interface of the game before may
-- leave behind. Civ VI keeps ExposedMembers then. Whether LuaEvents lives on, and which of
-- the two interfaces is there first, no test can know, so this one tries all of it.
-- One listener left in LuaEvents held the whole old interface, and with it the planner:
-- 100 MB of code, and in the worse order the memory of every rival's engine as well.
--
-- Run: lua5.1 tools/civ6_control/mod/solo_reload_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(name)
	local f = assert(io.open(here .. "/" .. name)); local text = f:read("*a"); f:close(); return text
end
-- As the Workshop build puts them together, after the loader of the app's settings.
local LOADER = read("../workshop_loader.lua")
local MARK = read("CivvisSoloLive.lua") .. read("CivvisSoloEmbedded.lua") .. read("CivvisSoloMark.lua")
local AGENT = { read("CivvisSoloSeat.lua"), read("CivvisControlAgent.lua") }
local quiet = function() end

local function luaEvents()
	return setmetatable({}, { __index = function(known, name)
		local list = {}
		known[name] = setmetatable({ list = list, Add = function(f) list[#list + 1] = f end,
			Remove = function(f) for i = #list, 1, -1 do if list[i] == f then table.remove(list, i) end end end },
			{ __call = function(_, ...) for _, f in ipairs({ unpack(list) }) do f(...) end end })
		return known[name]
	end })
end
local function listeners(bus)
	local n = 0
	for _, event in pairs(bus) do n = n + #event.list end
	return n
end
-- What is really gone is the collector's to say.
local images, engines = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
local function alive(list)
	for _ = 1, 3 do collectgarbage("collect") end
	local n = 0
	for _ in pairs(list) do n = n + 1 end
	return n
end

-- One game: the controller with its planner, and one rival that has had its first look.
local function play(X, bus)
	local g = { shut = {} }
	local function context(config)
		local env = { ExposedMembers = X, LuaEvents = bus, CivvisControlConfig = config,
			ContextPtr = { SetUpdate = quiet, SetHide = quiet, SetInputHandler = quiet,
				SetShutdown = function(_, f) g.shut[#g.shut + 1] = f end, LookUpControl = quiet },
			Events = setmetatable({}, { __index = function() return { Add = quiet, Remove = quiet } end }),
			GameConfiguration = { IsAnyMultiplayer = function() return false end, GetStartTurn = function() return 1 end,
				GetValue = function(key) if key == "CIVVIS_LINEUP" then return "site" end end },
			Game = {}, UI = {}, Automation = { Log = quiet, GetTime = function() return 1 end }, print = quiet }
		env._G = env
		setmetatable(env, { __index = _G })
		function env.include(name)
			if name ~= "CivvisPlanner" then return end
			env.CivvisPlanner = { version = 1, module = "test", new = function()
				local engine = { decide = function() return "1\t0\t0\n" end }
				engines[engine] = true
				return engine
			end }
			images[env.CivvisPlanner] = true
		end
		return env
	end
	X.CivvisRivalsAgent = function() return "jack", true end
	local mark = context();
	setfenv(assert(loadstring(LOADER, "loader")), mark)()
	mark.CivvisControlConfig = { RequireHarness = true, SoloDeploymentLanes = { jack = "civvis" } }
	setfenv(assert(loadstring(MARK, "mark")), mark)()
	local agent = context({ RunTag = "embedded-p1", SoloEmbedded = true, SoloSeat = true, Hotseat = true, HotseatSeat = 1, HotseatSeats = { 1 } })
	setfenv(assert(loadstring(AGENT[1], "seat")), agent)()
	local port = X.CivvisSoloPlanner.connect(1, agent.CivvisControlConfig, agent.CivvisSolo.congress)
	agent.CivvisSolo.channel = port
	setfenv(assert(loadstring(AGENT[2], "agent")), agent)()
	port.loaded()
	g.port = port
	-- solo.py writes this into each agent's own file.
	g.shut[#g.shut + 1] = function() if agent.CivvisSolo.leave then agent.CivvisSolo.leave() end end
	assert(mark.CivvisEmbedded.start({ 1 }))
	X.CivvisSoloOpen = { seat = 1, turn = 1 }
	port.emit("seat", { local_player = 1 }, "{}")
	port.emit("state", { turn = 1 }, "{}")
	for _ = 1, 20 do mark.CivvisEmbedded.finishFrame(); mark.CivvisEmbedded.advance(X.CivvisSoloOpen, 0.03) end
	X.CivvisSoloOpen = nil
	function g.close() for _, f in ipairs(g.shut) do f() end end
	return g
end

local failures = 0
local function check(what, got, want)
	if got == want then return end
	failures = failures + 1
	print(("FAIL %s: %d, not %d"):format(what, got, want))
end
for _, lasts in ipairs({ true, false }) do
	for _, order in ipairs({ "the old interface goes first", "the new interface loads first", "the old interface is never told" }) do
		local X, bus = {}, luaEvents()
		local now = play(X, bus)
		local mine = listeners(bus)
		assert(mine > 5 and alive(images) == 1 and alive(engines) == 1, "the first game did not play")
		for load = 1, 2 do
			local before = now
			if order == "the old interface goes first" then before.close() end
			local held = bus -- what Civ VI may keep
			if not lasts then bus = luaEvents() end
			now = play(X, bus)
			if order == "the new interface loads first" then before.close() end
			before = nil
			local when = order .. (lasts and ", LuaEvents lasts" or ", LuaEvents goes") .. ", load " .. load .. ": "
			check(when .. "planners in memory", alive(images), 1)
			check(when .. "engines in memory", alive(engines), 1)
			if order ~= "the old interface is never told" then
				check(when .. "listeners", listeners(bus), mine)
				if held ~= bus then check(when .. "listeners of the old game", listeners(held), 0) end
			end
			-- The old interface may not take anything from the new one.
			assert(X.CivvisSoloPlanner.wants and X.CivvisSoloMark and now.port.live(), when .. "the new game lost its planner")
		end
		now.close(); now = nil
		check(order .. ", at the end: planners in memory", alive(images), 0)
		check(order .. ", at the end: listeners", order == "the old interface is never told" and 0 or listeners(bus), 0)
	end
end
assert(failures == 0, failures .. " leftovers")
print("A load from inside the game leaves no old planner, engine or listener")
