-- The person's own map layers through the see-through wait (CivvisHotseatView.lua):
-- the shipped unit flags, city banners, resource icons and map pins, loaded
-- unchanged behind a script that makes "the local player" theirs the seat
-- whose fog is held. Owner, 2026-12-07: "ensure we can see our own map during
-- hotseat playtesting".
-- Run: lua5.1 tools/civ6_control/mod/hotseat_view_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local handle = assert(io.open(here .. "/CivvisHotseatView.lua", "r"))
local source = handle:read("*a")
handle:close()

local HIDDEN, REVEALED, VISIBLE = 0, 1, 2

-- A game: who is playing, who is held, what each seat sees, and the engine's
-- events (handlers by name, as `Add` registered them).
local function game(name, opts)
	opts = opts or {}
	local world = { pid = opts.pid or 1, units = {}, cities = {}, districts = {}, seen = {}, revealed = {},
		hidden = {}, modes = opts.modes or {} }
	local did = { includes = {}, logs = {} }
	local handlers = {}
	local exposed = { CivvisView = opts.view ~= nil and { seat = opts.view } or nil }
	local function event(ename)
		return { Add = function(f)
			handlers[ename] = handlers[ename] or {}
			table.insert(handlers[ename], f)
		end, Remove = function(f)
			for i = #(handlers[ename] or {}), 1, -1 do
				if handlers[ename][i] == f then table.remove(handlers[ename], i) end
			end
		end }
	end
	local events = setmetatable({}, { __index = function(t, ename)
		local e = event(ename)
		rawset(t, ename, e)
		return e
	end })
	local luaEvents = setmetatable({}, { __index = function(t, ename)
		local e = event("Lua." .. ename)
		rawset(t, ename, e)
		return e
	end })
	-- What seat `pid` sees at x,y: "x,y" in world.seen[pid] (visible) or
	-- world.revealed[pid]; units with `stealth` are not seen by others.
	local function vis(pid)
		return {
			IsVisible = function(self, x, y) return (world.seen[pid] or {})[x .. "," .. y] == true end,
			IsRevealed = function(self, x, y)
				return (world.seen[pid] or {})[x .. "," .. y] == true or (world.revealed[pid] or {})[x .. "," .. y] == true
			end,
			IsUnitVisible = function(self, unit) return self:IsVisible(unit:GetX(), unit:GetY()) and not unit.stealth end,
		}
	end
	local function unit(owner, id)
		local at = world.units[owner] and world.units[owner][id]
		if at == nil then return nil end
		return { GetX = function() return at[1] end, GetY = function() return at[2] end,
			GetID = function() return id end, IsDead = function() return false end,
			IsDelayedDeath = function() return false end, stealth = at.stealth }
	end
	local function members(list, make)
		return { Members = function()
			local out = {}
			for id in pairs(list or {}) do out[#out + 1] = make(id) end
			table.sort(out, function(a, b) return a:GetID() < b:GetID() end)
			local i = 0
			return function() i = i + 1; if out[i] then return i, out[i] end end
		end, FindID = function(self, id) return make(id) end }
	end
	local function player(pid)
		return {
			GetID = function() return pid end,
			GetUnits = function() return members(world.units[pid], function(id) return unit(pid, id) end) end,
			GetCities = function() return members(world.cities[pid], function(id)
				local at = world.cities[pid][id]
				return { GetID = function() return id end, GetX = function() return at[1] end, GetY = function() return at[2] end }
			end) end,
			GetDistricts = function() return members(world.districts[pid], function(id)
				local at = world.districts[pid][id]
				if at == nil then return nil end
				return { GetID = function() return id end, GetX = function() return at[1] end, GetY = function() return at[2] end }
			end) end,
		}
	end
	local env = {
		pcall = pcall, type = type, tostring = tostring, ipairs = ipairs, pairs = pairs, unpack = unpack,
		select = select, setmetatable = setmetatable, table = table, string = string, math = math,
		print = function(line) did.logs[#did.logs + 1] = line end,
		ContextPtr = { GetID = function() return name end },
		ExposedMembers = exposed,
		RevealedState = { HIDDEN = HIDDEN, REVEALED = REVEALED, VISIBLE = VISIBLE },
		Game = {
			GetLocalPlayer = function() return world.pid end,
			GetLocalObserver = function() return world.pid end,
			GetCurrentGameTurn = function() return 7 end,
			GetPlayers = function()
				local out = {}
				for pid = 0, 3 do out[#out + 1] = player(pid) end
				return out
			end,
		},
		Players = setmetatable({}, { __index = function(_, pid) return player(pid) end }),
		PlayersVisibility = setmetatable({}, { __index = function(_, pid) return vis(pid) end }),
		UnitManager = { GetUnit = unit },
		CityManager = { GetCity = function(owner, id)
			local at = world.cities[owner] and world.cities[owner][id]
			if at == nil then return nil end
			return { GetX = function() return at[1] end, GetY = function() return at[2] end }
		end },
		GameConfiguration = { GetValue = function(id) return world.modes[id] end },
		Events = events, LuaEvents = luaEvents,
	}
	-- `include(name)`: the shipped script, faked: it registers its handlers
	-- the way the shipped ones do and records what reaches them.
	env.include = function(file)
		did.includes[#did.includes + 1] = file
		if opts.missing then return end
		if opts.mods and not opts.mods[file] and file ~= name and file ~= "UnitFlagManager_BarbarianClansMode" then
			return
		end
		if not opts.mods and file ~= name and file ~= "UnitFlagManager_BarbarianClansMode" then
			return
		end
		local seen = { lpc = 0, unitVis = {}, cityVis = {}, plotVis = {}, selected = {}, flags = {},
			reloads = 0, rebuilds = 0, refreshes = 0, observer = {} }
		did.shipped = seen
		local G = env
		if file == name or file == "UnitFlagManager_BarbarianClansMode"
				or (opts.mods and opts.mods[file]) then
			if name == "UnitFlagManager" then
				G.UnitFlag = {
					UpdateReadyState = function(flag) flag:SetDim(not flag.ready) end,
					SetDim = function(flag, dim) flag.dim = dim end,
				}
				G.CreateUnitFlag = function(owner, id) seen.flags[owner .. ":" .. id] = seen.flags[owner .. ":" .. id] or "made" end
				G.OnUnitVisibilityChanged = function(owner, id, state)
					seen.unitVis[#seen.unitVis + 1] = owner .. ":" .. id .. "=" .. tostring(state)
					seen.flags[owner .. ":" .. id] = state
				end
				G.OnLocalPlayerChanged = function()
					seen.lpc = seen.lpc + 1
					for key in pairs(seen.flags) do seen.flags[key] = HIDDEN end
				end
				G.OnUnitSelectionChanged = function(owner, id) seen.selected[#seen.selected + 1] = owner .. ":" .. id end
				G.Events.UnitVisibilityChanged.Add(G.OnUnitVisibilityChanged)
				G.Events.UnitSelectionChanged.Add(G.OnUnitSelectionChanged)
				G.Events.LocalPlayerChanged.Add(G.OnLocalPlayerChanged)
				-- Who the flags are built for, read when it builds.
				G.WhoAmI = function() return G.Game.GetLocalPlayer(), G.Game.GetLocalObserver() end
			elseif name == "CityBannerManager" then
				G.OnCityVisibilityChanged = function(owner, id, state)
					seen.cityVis[#seen.cityVis + 1] = owner .. ":" .. id .. "=" .. tostring(state)
				end
				G.OnDistrictVisibilityChanged = function(owner, id, state)
					seen.cityVis[#seen.cityVis + 1] = "d" .. owner .. ":" .. id .. "=" .. tostring(state)
				end
				G.OnLocalPlayerChanged = function(now, previous) seen.lpc = seen.lpc + 1 end
				G.Reload = function() seen.reloads = seen.reloads + 1 end
				G.Events.CityVisibilityChanged.Add(G.OnCityVisibilityChanged)
				G.Events.DistrictVisibilityChanged.Add(G.OnDistrictVisibilityChanged)
				G.Events.LocalPlayerChanged.Add(G.OnLocalPlayerChanged)
			elseif name == "WorldViewIconsManager" then
				G.Rebuild = function()
					seen.rebuilds = seen.rebuilds + 1
					seen.observer[#seen.observer + 1] = G.Game.GetLocalObserver()
				end
				G.OnPlotVisibilityChanged = function(x, y, state)
					seen.plotVis[#seen.plotVis + 1] = x .. "," .. y .. "=" .. tostring(state)
				end
				G.OnLocalPlayerChanged = function() seen.lpc = seen.lpc + 1 end
				G.Events.PlotVisibilityChanged.Add(G.OnPlotVisibilityChanged)
				G.Events.ResourceVisibilityChanged.Add(function(x, y, kind, state)
					seen.plotVis[#seen.plotVis + 1] = "r" .. x .. "," .. y .. "=" .. tostring(state)
				end)
				G.Events.LocalPlayerChanged.Add(G.OnLocalPlayerChanged)
			elseif name == "MapPinManager" then
				G.Refresh = function() seen.refreshes = seen.refreshes + 1 end
				G.OnLocalPlayerChanged = function() seen.lpc = seen.lpc + 1 end
				G.Events.LocalPlayerChanged.Add(G.OnLocalPlayerChanged)
			end
		end
	end
	local chunk = assert(loadstring(source))
	setfenv(chunk, env)
	chunk()
	local function fire(ename, ...)
		for _, f in ipairs(handlers[ename] or {}) do f(...) end
	end
	-- The cover names a seat (or nil) and says so.
	local function view(seat)
		env.ExposedMembers.CivvisView.seat = seat
		fire("Lua.CivvisViewSeat", seat)
	end
	return env, world, did, fire, view
end

-- 1. Each context tries companion UI mods first when applicable, then loads the
-- shipped script by its own name and says it is armed.
local expectedFallbacks = {
	UnitFlagManager = "UnitFlagManager_BuilderCharges unitflagmanager_CQUI UnitFlagManager",
	CityBannerManager = "CivvisSuk_CityBannerManager CityBannerManager",
	WorldViewIconsManager = "DL_WorldViewIconsManager WorldViewIconsManager_CQUI WorldViewIconsManager",
	MapPinManager = "mappinmanager_dmt MapPinManager_CQUI MapPinManager",
}
for _, name in ipairs({ "UnitFlagManager", "CityBannerManager", "WorldViewIconsManager", "MapPinManager" }) do
	local env, world, did = game(name)
	assert(table.concat(did.includes, " ") == expectedFallbacks[name],
		name .. ": " .. table.concat(did.includes, " "))
	assert(env.ExposedMembers.CivvisView.armed[name] == true, name)
	assert(did.logs[#did.logs]:find(name .. " armed", 1, true))
end
-- When a standard UI mod (BBCT, Sukritact, DMT) is present in VFS, it is
-- chained directly and the bare stock script is not loaded a second time.
local expectedMods = {
	UnitFlagManager = "UnitFlagManager_BuilderCharges",
	CityBannerManager = "CivvisSuk_CityBannerManager",
	MapPinManager = "mappinmanager_dmt",
}
for name, modFile in pairs(expectedMods) do
	local env, world, did = game(name, { mods = { [modFile] = true } })
	assert(table.concat(did.includes, " ") == modFile,
		name .. " with mod: " .. table.concat(did.includes, " "))
	assert(env.ExposedMembers.CivvisView.armed[name] == true, name .. " armed with mod")
end
-- A script that did not load is not armed (the cover keeps its layer hidden).
do
	local env, world, did = game("UnitFlagManager", { missing = true })
	assert(env.ExposedMembers.CivvisView.armed.UnitFlagManager == false)
	assert(did.logs[#did.logs]:find("NOT armed", 1, true))
end
-- Any other context: nothing loaded on its behalf, never armed.
do
	local env = game("PlotInfo")
	assert(env.ExposedMembers.CivvisView.armed.PlotInfo == false)
end
-- The Barbarian Clans mode replaces the unit flags with its own file, which
-- loads the shipped one: when BBCT is absent, Clans loads instead of stock.
do
	local env, world, did = game("UnitFlagManager", { modes = { GAMEMODE_BARBARIAN_CLANS = true } })
	assert(table.concat(did.includes, " ") == "UnitFlagManager_BuilderCharges unitflagmanager_CQUI UnitFlagManager_BarbarianClansMode",
		table.concat(did.includes, " "))
	assert(env.ExposedMembers.CivvisView.armed.UnitFlagManager == true)
end

-- The other human slots are also played by CIVVIS. Their movement resets
-- and spending must not change a visible opponent's brightness.
do
	local env, world, _, _, view = game("UnitFlagManager", { pid = 0 })
	local function flag(owner)
		return setmetatable({ m_Player = env.Players[owner] }, { __index = env.UnitFlag })
	end
	local own, rival = flag(0), flag(1)
	rival:UpdateReadyState()
	assert(rival.dim, "no view held, use the game's own dimming")
	view(0)
	for _, playing in ipairs({ 0, 1, 2, 0 }) do
		world.pid = playing
		for _, moves in ipairs({ 0, 2, 1, 0 }) do
			rival.ready, own.ready = moves > 0, moves > 0
			rival:UpdateReadyState()
			own:UpdateReadyState()
			assert(rival.dim == false, "a rival's movement changed its brightness")
			assert(own.dim == (moves == 0), "the person's movement marker was lost")
		end
	end
	view(nil)
	rival:UpdateReadyState()
	assert(rival.dim, "releasing the view restores readiness")
end

-- 2. "The local player" is the held seat while one is named; the game's own
-- otherwise; every other field of Game is the game's.
do
	local env, world, did, fire, view = game("UnitFlagManager")
	world.pid = 2
	assert(env.WhoAmI() == 2 and select(2, env.WhoAmI()) == 2, "nobody held: the game's own")
	view(0)
	assert(env.WhoAmI() == 0 and select(2, env.WhoAmI()) == 0, "held: the person")
	assert(env.Game.GetCurrentGameTurn() == 7 and #env.Game.GetPlayers() == 4)
	view(nil)
	assert(env.WhoAmI() == 2)
end

-- 3. A seat change while held changes nothing these layers draw: the shipped
-- "hide everything and wait" is not called. A change of the seat they draw is.
do
	-- (The game loads on the person's turn.)
	local env, world, did, fire, view = game("UnitFlagManager", { pid = 0 })
	world.units[0] = { [1] = { 5, 5 } }
	world.units[1] = { [7] = { 9, 9 }, [8] = { 6, 6 }, [9] = { 6, 7, stealth = true } }
	world.seen[0] = { ["5,5"] = true, ["6,6"] = true, ["6,7"] = true }
	world.seen[1] = { ["9,9"] = true, ["6,6"] = true }
	-- The person's turn begins and the hold names them: built for them already.
	view(0)
	assert(did.shipped.lpc == 0, "nothing to build: the person was the local player")
	-- Their turn ends, CIVVIS seats play, their turn comes again.
	for _, seat in ipairs({ 1, 2, 3, 0 }) do
		local previous = world.pid
		world.pid = seat
		fire("LocalPlayerChanged", seat, previous)
	end
	assert(did.shipped.lpc == 0, "no seat change hid the person's flags: " .. did.shipped.lpc)
	-- A stand-aside lets go over seat 1's turn: built for seat 1 (its own
	-- layers, the game as it is), from seat 1's own sight.
	world.pid = 1
	fire("LocalPlayerChanged", 1, 0)
	assert(did.shipped.lpc == 0)
	did.shipped.flags, did.shipped.unitVis = {}, {}
	view(nil)
	assert(did.shipped.lpc == 1, "built again for the seat playing")
	assert(did.shipped.flags["1:7"] == VISIBLE and did.shipped.flags["1:8"] == VISIBLE
		and did.shipped.flags["0:1"] == "made", "seat 1's sight")
	-- Nobody held, a seat change is the shipped one.
	world.pid = 2
	fire("LocalPlayerChanged", 2, 1)
	assert(did.shipped.lpc == 2)
	-- The hold comes back over seat 2's turn: built for the person, from their
	-- own sight; seat 1's unit on 9,9 (theirs to see only) stays hidden, and
	-- so does its stealthy one on a plot the person sees.
	did.shipped.flags, did.shipped.unitVis = {}, {}
	view(0)
	assert(did.shipped.lpc == 3)
	assert(did.shipped.flags["0:1"] == VISIBLE and did.shipped.flags["1:8"] == VISIBLE, "what the person sees")
	assert(did.shipped.flags["1:7"] == "made" and did.shipped.flags["1:9"] == "made", "never shown")
	-- The same seat named again: nothing.
	view(0)
	assert(did.shipped.lpc == 3)
	assert(select(1, env.ExposedMembers.CivvisView.counts.UnitFlagManager()) == 2)
end

-- 4. While held over another seat's turn an event never shows more than the
-- held seat sees; in the person's own turn it is the shipped event.
do
	local env, world, did, fire, view = game("UnitFlagManager", { pid = 0 })
	world.pid = 0
	view(0)
	world.units[0] = { [1] = { 5, 5 } }
	world.units[1] = { [7] = { 9, 9 }, [8] = { 6, 6 }, [9] = { 6, 7, stealth = true } }
	world.seen[0] = { ["5,5"] = true, ["6,6"] = true, ["6,7"] = true }
	-- Their own turn: as the engine tells it.
	fire("UnitVisibilityChanged", 1, 7, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:7=2")
	-- Seat 1 playing, the person held.
	world.pid = 1
	fire("LocalPlayerChanged", 1, 0)
	fire("UnitVisibilityChanged", 1, 7, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:7=0", "a unit only seat 1 sees: hidden")
	fire("UnitVisibilityChanged", 1, 8, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:8=2", "one the person sees too: shown")
	fire("UnitVisibilityChanged", 1, 9, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:9=0", "a stealthy one on a plot they see: hidden")
	fire("UnitVisibilityChanged", 0, 1, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "0:1=2", "their own")
	fire("UnitVisibilityChanged", 1, 8, HIDDEN)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:8=0", "hiding is never held back")
	fire("UnitVisibilityChanged", 1, 404, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:404=0", "no flash from a removed unit")
	-- Seat 1 selecting its own units: nothing of the person's.
	fire("UnitSelectionChanged", 1, 8, 6, 6, 0, true, true)
	assert(#did.shipped.selected == 0)
	fire("UnitSelectionChanged", 0, 1, 5, 5, 0, true, true)
	assert(table.concat(did.shipped.selected, " ") == "0:1")
	local _, passed, lowered, dropped = env.ExposedMembers.CivvisView.counts.UnitFlagManager()
	assert(passed == 1 and lowered == 3 and dropped == 1, passed .. " " .. lowered .. " " .. dropped)
	-- A handler taken off is off (the shipped shutdown).
	env.Events.UnitVisibilityChanged.Remove(env.OnUnitVisibilityChanged)
	local n = #did.shipped.unitVis
	fire("UnitVisibilityChanged", 1, 8, VISIBLE)
	assert(#did.shipped.unitVis == n)
end
-- A temporary observer can report HIDDEN, then VISIBLE for a flag the
-- person sees throughout. UnitFlag.SetHide starts a new fade on each edge.
-- The ordinary event still reaches the handler to update position and stacks.
do
	local env, world, did, fire, view = game("UnitFlagManager", { pid = 0 })
	world.units[1] = { [7] = { 6, 6 } }
	world.seen[0] = { ["6,6"] = true, ["7,6"] = true }
	view(0)
	local seen = did.shipped
	env.GetUnitFlag = function(owner, id)
		local state = seen.flags[owner .. ":" .. id]
		if state then return { m_eVisibility = state, m_IsCurrentlyVisible = state == VISIBLE } end
	end
	local fades = 0
	local function send(state, want)
		local before, n = seen.flags["1:7"], #seen.unitVis
		fire("UnitVisibilityChanged", 1, 7, state)
		assert(#seen.unitVis == n + 1, "position update was lost")
		local after = seen.flags["1:7"]
		if before ~= after then fades = fades + 1 end
		assert(after == want, "reported " .. state .. " expected " .. want .. " got " .. tostring(after))
	end
	send(VISIBLE, VISIBLE)
	world.pid = 2
	fire("LocalPlayerChanged", 2, 0)
	for i = 1, 14 do
		world.units[1][7][1] = 6 + i % 2
		send(i % 2 == 0 and HIDDEN or REVEALED, VISIBLE)
		send(VISIBLE, VISIBLE)
	end
	assert(fades == 1, "the initial appearance is the only fade")
	assert(select(5, env.ExposedMembers.CivvisView.counts.UnitFlagManager()) == 14)
	world.units[1][7][1] = 8
	send(HIDDEN, HIDDEN)
	world.units[1][7][1] = 6
	send(HIDDEN, HIDDEN) -- Never bring back a hidden flag on a hide.
	send(VISIBLE, VISIBLE)
	world.units[1][7].stealth = true
	send(REVEALED, HIDDEN)
	world.units[1][7].stealth = false
	send(VISIBLE, VISIBLE)
	local real = env.UnitManager.GetUnit
	for _, method in ipairs({ "IsDead", "IsDelayedDeath" }) do
		env.UnitManager.GetUnit = function(...)
			local unit = real(...)
			unit[method] = function() return true end
			return unit
		end
		send(HIDDEN, HIDDEN)
		env.UnitManager.GetUnit = real
		send(VISIBLE, VISIBLE)
	end
	local vis = env.PlayersVisibility
	env.PlayersVisibility = { [0] = { IsVisible = function() return true end } }
	send(HIDDEN, HIDDEN)
	env.PlayersVisibility = vis
	send(VISIBLE, VISIBLE)
	env.PlayersVisibility = { [0] = { IsVisible = function() return true end,
		IsUnitVisible = function() error("unavailable") end } }
	send(HIDDEN, HIDDEN)
	send(VISIBLE, HIDDEN)
	env.PlayersVisibility = vis
	send(VISIBLE, VISIBLE)
	env.UnitManager.GetUnit = function() return nil end
	send(HIDDEN, HIDDEN)
	env.UnitManager.GetUnit = real
	send(VISIBLE, VISIBLE)
	world.pid = 0
	send(HIDDEN, HIDDEN) -- Their own turn uses the shipped visibility.
	send(VISIBLE, VISIBLE)
	view(nil)
	world.pid = 1
	send(HIDDEN, HIDDEN) -- No hold either.
end
do
	local env, world, did, fire, view = game("CityBannerManager", { pid = 0 })
	world.pid = 0
	view(0)
	world.cities[1] = { [3] = { 20, 20 }, [4] = { 21, 21 }, [5] = { 22, 22 } }
	world.seen[0] = { ["20,20"] = true }
	world.revealed[0] = { ["21,21"] = true }
	world.pid = 1
	fire("LocalPlayerChanged", 1, 0)
	assert(did.shipped.lpc == 0)
	fire("CityVisibilityChanged", 1, 3, VISIBLE)
	fire("CityVisibilityChanged", 1, 4, VISIBLE)
	fire("CityVisibilityChanged", 1, 5, VISIBLE)
	fire("CityVisibilityChanged", 1, 5, REVEALED)
	assert(table.concat(did.shipped.cityVis, " ") == "1:3=2 1:4=1 1:5=0 1:5=0", table.concat(did.shipped.cityVis, " "))
	-- Built again for the person (a hold that comes back): their cities in
	-- fog are told as such, beside the shipped reload.
	view(nil)
	did.shipped.cityVis = {}
	view(0)
	assert(did.shipped.reloads == 2 and did.shipped.lpc == 2)
	assert(table.concat(did.shipped.cityVis, " ") == "1:4=1", table.concat(did.shipped.cityVis, " "))
end
do
	local env, world, did, fire, view = game("WorldViewIconsManager", { pid = 0 })
	world.pid = 0
	view(0)
	world.seen[0] = { ["1,1"] = true }
	world.revealed[0] = { ["2,2"] = true }
	world.pid = 2
	fire("LocalPlayerChanged", 2, 0)
	fire("PlotVisibilityChanged", 1, 1, VISIBLE)
	fire("PlotVisibilityChanged", 2, 2, VISIBLE)
	fire("PlotVisibilityChanged", 3, 3, VISIBLE)
	fire("ResourceVisibilityChanged", 3, 3, 12, REVEALED)
	assert(table.concat(did.shipped.plotVis, " ") == "1,1=2 2,2=1 3,3=0 r3,3=0", table.concat(did.shipped.plotVis, " "))
	-- Built again: the shipped Rebuild, reading the person's sight.
	view(nil)
	view(0)
	assert(did.shipped.rebuilds == 2 and did.shipped.observer[2] == 0, table.concat(did.shipped.observer, " "))
end
do
	local env, world, did, fire, view = game("MapPinManager", { pid = 0 })
	world.pid = 0
	view(0)
	world.pid = 3
	fire("LocalPlayerChanged", 3, 0)
	assert(did.shipped.lpc == 0 and did.shipped.refreshes == 0)
	view(nil)
	assert(did.shipped.lpc == 1 and did.shipped.refreshes == 1)
end
-- Nobody ever held (a game without a person, the person-facing install in a
-- game of the person's own): every event and seat change as shipped.
do
	local env, world, did, fire = game("UnitFlagManager")
	world.units[1] = { [7] = { 9, 9 } }
	world.pid = 1
	fire("UnitVisibilityChanged", 1, 7, VISIBLE)
	world.pid = 2
	fire("LocalPlayerChanged", 2, 1)
	fire("UnitVisibilityChanged", 1, 7, VISIBLE)
	assert(table.concat(did.shipped.unitVis, " ") == "1:7=2 1:7=2" and did.shipped.lpc == 1)
end

-- 5. Own units, banners and visible territory stay steady through temporary
-- foreign observer HIDDEN reports, including the LocalPlayerTurnEnd ->
-- LocalPlayerChanged gap while CivvisCoverGlass is already true.
do
	local env, world, did, fire, view = game("UnitFlagManager", { pid = 0 })
	world.units[0] = { [1] = { 5, 5 } }
	world.units[1] = { [7] = { 9, 9 }, [8] = { 6, 6 } }
	world.seen[0] = { ["5,5"] = true, ["6,6"] = true }
	view(0)
	-- Cover glass is already up while world.pid is still 0: heldAway() is active.
	env.ExposedMembers.CivvisCoverGlass = true
	fire("UnitVisibilityChanged", 1, 7, VISIBLE)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "1:7=0", "fogged rival blocked during turn-end glass gap")
	fire("UnitVisibilityChanged", 0, 1, HIDDEN)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "0:1=2", "own live unit held visible during turn-end glass gap")
	-- Another seat playing: own live unit stays visible even on HIDDEN/REVEALED;
	-- dead, delayed-death, or missing own units still hide immediately.
	world.pid = 1
	fire("LocalPlayerChanged", 1, 0)
	fire("UnitVisibilityChanged", 0, 1, HIDDEN)
	fire("UnitVisibilityChanged", 0, 1, REVEALED)
	assert(did.shipped.unitVis[#did.shipped.unitVis - 1] == "0:1=2"
		and did.shipped.unitVis[#did.shipped.unitVis] == "0:1=2", "own live unit never hidden by foreign observer")
	local realGet = env.UnitManager.GetUnit
	for _, method in ipairs({ "IsDead", "IsDelayedDeath" }) do
		env.UnitManager.GetUnit = function(owner, id)
			local u = realGet(owner, id)
			if u and owner == 0 and id == 1 then u[method] = function() return true end end
			return u
		end
		fire("UnitVisibilityChanged", 0, 1, HIDDEN)
		assert(did.shipped.unitVis[#did.shipped.unitVis] == "0:1=0", "own " .. method .. " unit hides")
		env.UnitManager.GetUnit = realGet
	end
	fire("UnitVisibilityChanged", 0, 999, HIDDEN)
	assert(did.shipped.unitVis[#did.shipped.unitVis] == "0:999=0", "removed own unit hides")
	-- Foreign wonder reveal and lens changes are dropped while held away,
	-- and pass through during the person's own active turn.
	local wonders, lenses = 0, 0
	env.Events.BeginWonderReveal.Add(function() wonders = wonders + 1 end)
	env.Events.EndWonderReveal.Add(function() wonders = wonders + 1 end)
	env.Events.LensLayerOn.Add(function() lenses = lenses + 1 end)
	env.Events.LensLayerOff.Add(function() lenses = lenses + 1 end)
	fire("BeginWonderReveal")
	fire("EndWonderReveal")
	fire("LensLayerOn", 1)
	fire("LensLayerOff", 1)
	assert(wonders == 0 and lenses == 0, "foreign wonder/lens events dropped during wait")
	-- CombatVisBegin / CombatVisEnd strip unseen rival combatants so fogged
	-- flags never flash via SetForceHide(false), while preserving visible/own
	-- combatants and quietly clearing m_IsForceHide on a unit that retreated into fog.
	env.ComponentType = { UNIT = 1 }
	local combatSeen = {}
	local flagObjs = {
		["0:1"] = { m_eVisibility = VISIBLE, m_IsCurrentlyVisible = true, m_IsForceHide = false },
		["1:7"] = { m_eVisibility = HIDDEN, m_IsCurrentlyVisible = false, m_IsForceHide = false },
		["1:8"] = { m_eVisibility = VISIBLE, m_IsCurrentlyVisible = true, m_IsForceHide = false },
	}
	env.GetUnitFlag = function(owner, id) return flagObjs[owner .. ":" .. id] end
	env.Events.CombatVisBegin.Add(function(data)
		combatSeen[#combatSeen + 1] = { kind = "begin", data = data }
		for _, m in pairs(data) do
			local f = flagObjs[m.playerID .. ":" .. m.componentID]
			if f then f.m_IsForceHide = true end
		end
	end)
	env.Events.CombatVisEnd.Add(function(data)
		combatSeen[#combatSeen + 1] = { kind = "end", data = data }
		for _, m in pairs(data) do
			local f = flagObjs[m.playerID .. ":" .. m.componentID]
			if f then f.m_IsForceHide = false end
		end
	end)
	-- Combat strictly in fog: dropped completely.
	fire("CombatVisBegin", { [0] = { playerID = 1, componentID = 7, componentType = 1 } })
	fire("CombatVisEnd", { [0] = { playerID = 1, componentID = 7, componentType = 1 } })
	assert(#combatSeen == 0, "fog-only combat vis dropped")
	-- Mixed combat (unseen shooter vs own unit): unseen shooter stripped, own kept.
	fire("CombatVisBegin", {
		[0] = { playerID = 1, componentID = 7, componentType = 1 },
		[1] = { playerID = 0, componentID = 1, componentType = 1 },
	})
	assert(#combatSeen == 1 and combatSeen[1].data[0] == nil and combatSeen[1].data[1].playerID == 0,
		"mixed combat keeps own unit and strips unseen rival")
	-- Visible rival begins combat (m_IsForceHide=true), then steps into fog before CombatVisEnd.
	fire("CombatVisBegin", { [0] = { playerID = 1, componentID = 8, componentType = 1 } })
	assert(flagObjs["1:8"].m_IsForceHide == true)
	world.units[1][8] = { 9, 8 } -- moved into fog
	local beforeEnd = #combatSeen
	fire("CombatVisEnd", { [0] = { playerID = 1, componentID = 8, componentType = 1 } })
	assert(#combatSeen == beforeEnd and flagObjs["1:8"].m_IsForceHide == false,
		"retreated combatant stripped without flash and m_IsForceHide cleared")
	-- Return to active turn (glass off): wonder/lens pass through.
	world.pid = 0
	env.ExposedMembers.CivvisCoverGlass = false
	fire("BeginWonderReveal")
	fire("LensLayerOn", 1)
	assert(wonders == 1 and lenses == 1, "active turn keeps wonder/lens events")
end

-- 6. CityBannerManager & WorldViewIconsManager clamp both ways: own/revealed
-- territory stays up through temporary foreign observer HIDDEN reports.
do
	local env, world, did, fire, view = game("CityBannerManager", { pid = 0 })
	world.cities[0] = { [1] = { 5, 5 } }
	world.cities[1] = { [2] = { 10, 10 }, [3] = { 20, 20 } }
	world.districts[0] = { [11] = { 5, 6 } }
	world.districts[1] = { [12] = { 10, 11 }, [13] = { 20, 21 } }
	world.seen[0] = { ["5,5"] = true, ["5,6"] = true }
	world.revealed[0] = { ["10,10"] = true, ["10,11"] = true }
	view(0)
	world.pid = 1
	fire("LocalPlayerChanged", 1, 0)
	fire("CityVisibilityChanged", 0, 1, HIDDEN)
	fire("CityVisibilityChanged", 1, 2, HIDDEN)
	fire("CityVisibilityChanged", 1, 3, VISIBLE)
	fire("CityVisibilityChanged", 1, 404, VISIBLE)
	fire("CityVisibilityChanged", 1, 404, HIDDEN)
	fire("DistrictVisibilityChanged", 0, 11, HIDDEN)
	fire("DistrictVisibilityChanged", 1, 12, HIDDEN)
	fire("DistrictVisibilityChanged", 1, 13, VISIBLE)
	assert(table.concat(did.shipped.cityVis, " ")
		== "0:1=2 1:2=1 1:3=0 1:404=0 1:404=0 d0:11=2 d1:12=1 d1:13=0",
		table.concat(did.shipped.cityVis, " "))
end
do
	local env, world, did, fire, view = game("WorldViewIconsManager", { pid = 0 })
	world.seen[0] = { ["1,1"] = true }
	world.revealed[0] = { ["2,2"] = true }
	view(0)
	world.pid = 1
	fire("LocalPlayerChanged", 1, 0)
	fire("PlotVisibilityChanged", 1, 1, HIDDEN)
	fire("PlotVisibilityChanged", 2, 2, HIDDEN)
	fire("PlotVisibilityChanged", 3, 3, VISIBLE)
	fire("ResourceVisibilityChanged", 1, 1, 9, HIDDEN)
	fire("ResourceVisibilityChanged", 2, 2, 9, HIDDEN)
	fire("ResourceVisibilityChanged", 3, 3, 9, VISIBLE)
	assert(table.concat(did.shipped.plotVis, " ")
		== "1,1=2 2,2=1 3,3=0 r1,1=2 r2,2=1 r3,3=0",
		table.concat(did.shipped.plotVis, " "))
end

-- 7. UnitFlagManager reload skips CreateUnitFlag for existing flags and hides
-- unseen ones; LuaEvents.CivvisCoverGlass(false) reconciles only mismatches.
do
	local env, world, did, fire, view = game("UnitFlagManager", { pid = 0 })
	world.units[0] = { [1] = { 5, 5 }, [2] = { 5, 6 } }
	world.units[1] = { [7] = { 9, 9 }, [8] = { 6, 6 } }
	world.seen[0] = { ["5,5"] = true, ["5,6"] = true, ["6,6"] = true }
	local created, existing = {}, {
		["0:1"] = { m_eVisibility = VISIBLE },
		["1:7"] = { m_eVisibility = VISIBLE }, -- leaked fogged enemy
		["1:8"] = { m_eVisibility = VISIBLE }, -- already accurate
	}
	env.CreateUnitFlag = function(owner, id)
		local k = owner .. ":" .. id
		created[#created + 1] = k
		existing[k] = { m_eVisibility = HIDDEN }
	end
	env.GetUnitFlag = function(owner, id) return existing[owner .. ":" .. id] end
	view(0)
	did.shipped.unitVis = {}
	-- Reconcile at end of wait: leaves accurate 0:1 and 1:8 untouched,
	-- creates and shows missing own 0:2, and hides leaked fogged 1:7.
	fire("Lua.CivvisCoverGlass", false)
	assert(table.concat(created, " ") == "0:2", "only missing own flag created: " .. table.concat(created, " "))
	assert(table.concat(did.shipped.unitVis, " ") == "0:2=2 1:7=0",
		"only mismatches touched: " .. table.concat(did.shipped.unitVis, " "))
	-- Reload does not recreate existing flags and explicitly hides unseen ones.
	created, did.shipped.unitVis = {}, {}
	existing["0:2"].m_eVisibility = VISIBLE
	existing["1:7"].m_eVisibility = VISIBLE
	env.CivvisView.reload(0)
	assert(#created == 0, "reload skipped CreateUnitFlag for existing flags")
	assert(table.concat(did.shipped.unitVis, " ") == "0:1=2 0:2=2 1:7=0 1:8=2",
		"reload restored visible and hid unseen: " .. table.concat(did.shipped.unitVis, " "))
end
do
	local env, world, did, fire, view = game("CityBannerManager", { pid = 0 })
	world.cities[0] = { [1] = { 5, 5 } }
	world.cities[1] = { [2] = { 10, 10 }, [3] = { 20, 20 } }
	world.districts[0] = { [11] = { 5, 6 } }
	world.districts[1] = { [13] = { 20, 21 } }
	world.seen[0] = { ["5,5"] = true, ["5,6"] = true }
	world.revealed[0] = { ["10,10"] = true }
	local cityBanners = {
		["0:1"] = { m_FogState = HIDDEN },   -- wrongly hidden own city
		["1:2"] = { m_FogState = REVEALED }, -- already accurate
		["1:3"] = { m_FogState = VISIBLE },  -- leaked unseen rival city
	}
	local miniBanners = {
		["0:11"] = { m_FogState = HIDDEN },  -- wrongly hidden own district
		["1:13"] = { m_FogState = VISIBLE }, -- leaked unseen rival district
	}
	env.GetCityBanner = function(owner, id) return cityBanners[owner .. ":" .. id] end
	env.GetMiniBanner = function(owner, id) return miniBanners[owner .. ":" .. id] end
	view(0)
	did.shipped.cityVis = {}
	fire("Lua.CivvisCoverGlass", false)
	assert(table.concat(did.shipped.cityVis, " ") == "0:1=2 d0:11=2 1:3=0 d1:13=0",
		"banner reconcile fixed mismatches only: " .. table.concat(did.shipped.cityVis, " "))
end

print("hotseat_view_test: ok")
