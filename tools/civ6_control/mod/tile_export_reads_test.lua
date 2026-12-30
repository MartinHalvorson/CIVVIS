-- Tile export uses one observation for its signature and emitted row.
-- Run this against the production sweep; optionally pass an older agent.lua
-- to compare exact full/delta payloads and benchmark both implementations.

local here = arg[0]:match("(.*)/[^/]*$") or "."
local function exporter(path)
	local file = assert(io.open(path, "r"))
	local source = file:read("*a"); file:close()
	return assert(source:match("(CivvisTiles = .-)\n%-%- ★★★★★ CHANNEL PROBE"))
end
local current = exporter(here .. "/CivvisControlAgent.lua")

local function same(a, b)
	if type(a) ~= type(b) then return false end
	if type(a) ~= "table" then return a == b end
	for k, v in pairs(a) do if not same(v, b[k]) then return false end end
	for k in pairs(b) do if a[k] == nil then return false end end
	return true
end

local function fixture(code, width, height)
	local s = { rows = {}, reads = {}, events = {}, sent = 0, capture = true }
	local function counted(name, fn)
		return function(...)
			s.reads[name] = (s.reads[name] or 0) + 1
			return fn(...)
		end
	end
	local function rowAt(x, y) return s.rows[y * width + x + 1] end
	local function getter(name, row, key)
		return counted(name, function()
			if row.fail == key then error("getter unavailable: " .. key) end
			return row[key]
		end)
	end
	for y = 0, height - 1 do for x = 0, width - 1 do
		local i = y * width + x
		local row = {
			owner = -1, feature = -1, lake = false, flooded = false, submerged = false,
			improvement = -1, route = -1, rp = false, district = -1, wonder = -1,
			appeal = i % 9 - 3, park = false, visible = i % 7 ~= 6, revealed = i % 13 ~= 12,
			water = i % 4 == 3, pillaged = false,
		}
		s.rows[i + 1] = row
		row.plot = setmetatable({
			GetX = function() return x end, GetY = function() return y end,
			GetOwner = getter("owner", row, "owner"), GetFeatureType = getter("feature", row, "feature"),
			IsLake = getter("lake", row, "lake"), IsWater = getter("water", row, "water"),
			GetImprovementType = getter("improvement", row, "improvement"),
			GetImprovementOwner = getter("improvementOwner", row, "improvementOwner"),
			IsImprovementPillaged = getter("pillaged", row, "pillaged"),
			GetRouteType = getter("route", row, "route"), IsRoutePillaged = getter("rp", row, "rp"),
			GetDistrictType = getter("district", row, "district"), GetWonderType = getter("wonder", row, "wonder"),
			GetAppeal = getter("appeal", row, "appeal"), IsNationalPark = getter("park", row, "park"),
		}, { __index = function() return function() return -1 end end })
		row.districtObject = {
			GetID = function() return i end,
			IsComplete = getter("complete", row, "complete"),
			IsPillaged = getter("districtPillaged", row, "pillaged"),
		}
	end end
	local names = {
		Terrains = { [-1] = {TerrainType = "TERRAIN_GRASS"} },
		Features = { [1] = {FeatureType = "FEATURE_FOREST"} },
		Improvements = { [1] = {ImprovementType = "IMPROVEMENT_FARM"} },
		Routes = { [1] = {RouteType = "ROUTE_ANCIENT_ROAD"} },
		Districts = { [1] = {DistrictType = "DISTRICT_CAMPUS"} },
		Buildings = { [1] = {BuildingType = "BUILDING_PYRAMIDS"} },
	}
	local env = setmetatable({
		cfg = { ExportState = true, TileYields = false },
		try = function(f, fallback) local ok, v = pcall(f); if ok then return v end; return fallback end,
		Map = {
			GetGridSize = function() return width, height end,
			GetPlot = counted("plot", function(x, y) return rowAt(x, y).plot end),
		},
		CityManager = { GetDistrictAt = counted("districtAt", function(x, y)
			local row = rowAt(x, y); return row.district == 1 and row.districtObject or nil
		end) },
		Cities = { GetPlotPurchaseCity = function(plot)
			local row = rowAt(plot:GetX(), plot:GetY())
			if not row.purchaseCity then return nil end
			return {
				GetOwner = function() return row.owner end,
				GetID = function() return row.purchaseCity end,
			}
		end },
		PlayersVisibility = { [0] = { IsVisible = counted("visible", function(_, x, y) return rowAt(x, y).visible end) } },
		GameInfo = names,
		TerrainManager = {
			GetCoastalLowlandType = function() return -1 end,
			IsFlooded = counted("flooded", function(plot) return rowAt(plot:GetX(), plot:GetY()).flooded end),
			IsSubmerged = counted("submerged", function(plot) return rowAt(plot:GetX(), plot:GetY()).submerged end),
		},
		plotRevealed = function(_, x, y) return rowAt(x, y).revealed end,
		visibleResourceName = function() return nil end,
		riverMask = function() return 0 end,
		typeName = function(group, field, index)
			local row = names[group] and names[group][index]; return row and row[field] or nil
		end,
		emit = function(kind, row)
			if kind == "tiles" then s.sent = s.sent + #row.plots end
			if s.capture then s.events[#s.events + 1] = {kind, row} end
		end,
	}, { __index = _G })
	-- Expose the local full sweep only to this isolated test chunk.
	local chunk = assert(loadstring(code .. "\nreturn exportTiles\n")); setfenv(chunk, env)
	local fullSweep = chunk()
	local function sweep(t, full, player)
		s.events = {}
		if full then return fullSweep(player or {}, 0, t) end
		return env.CivvisTiles.sweep(player or {}, 0, t, 1)
	end
	return s, sweep, env
end

-- A late board can read all 6,996 plots and send just two. Bound
-- work by plots visited even when there is no full chunk to flush.
do
	local function late(mode, deltaOnly, unchanged)
		local s, sweep, env = fixture(current, 106, 66)
		for _, row in ipairs(s.rows) do row.revealed = true end
		sweep(1, true)
		if not unchanged then s.rows[1].route, s.rows[#s.rows].route = 1, 1 end
		s.reads.plot = 0
		local open, player, now, count = {seat=0, panning=mode=="pan"}, {}, 1000
		env.cfg.SoloEmbedded = mode ~= "app"
		env.ExposedMembers = {CivvisSoloOpen=open}
		env.CivvisClock = {now=function() return now end}
		env.CivvisSolo = {channel={whole=function() return false end}}
		env.CivvisK = {wallSeconds=function()
			if mode == "frozen" then return 1000 end
			if mode ~= "missing" then return now + s.reads.plot * .00001 end
		end}
		local function scan() count = sweep(2, not deltaOnly, player) end
		local tiles, largest, last = env.CivvisTiles, 0, 0
		local done = tiles.openBoard(scan, player, 0, 2)
		while true do
			largest = math.max(largest, s.reads.plot - last)
			last = s.reads.plot
			if done then break end
			assert(open.reading and not count and last < #s.rows)
			now = now + .01
			if tiles.pollBoard() then done = tiles.openBoard(nil, player, 0, 2) end
		end
		assert(not open.reading and not tiles.reading and last == #s.rows)
		assert(count == (unchanged and 0 or 2))
		if mode == "app" then assert(largest == #s.rows)
		else assert(largest <= (mode == "pan" and 950 or 1800), mode .. " visited " .. largest .. " plots in one draw") end
		return s.events
	end
	for _, deltaOnly in ipairs({true, false}) do
		for _, unchanged in ipairs({true, false}) do
			local expected = late("app", deltaOnly, unchanged)
			for _, mode in ipairs({"timed", "pan", "frozen", "missing"}) do
				assert(same(expected, late(mode, deltaOnly, unchanged)), mode)
			end
		end
	end
end

-- On a Huge map an Earth Satellite delivered 28 chunks before the
-- controller gave the game another draw. Compare the exact terrain,
-- including when it is all new to the worker in the middle of a game.
do
	local function scan(turn, mode)
		local huge = mode == "satellite" or mode == "baseline"
		local s, sweep, env = fixture(current, huge and 106 or 100, huge and 66 or 22)
		if huge then
			for _, row in ipairs(s.rows) do row.revealed = true end
		end
		local tiles, player = env.CivvisTiles, {}
		local now, opens, states = 0, 0, 0
		local open = { seat=0, turn=turn }
		env.cfg.SoloEmbedded = mode ~= "app" and mode ~= "baseline"
		env.ExposedMembers = { CivvisSoloOpen=open }
		env.CivvisClock = {now=function() if mode ~= "no_clock" then return now end end}
		env.CivvisSolo = { channel={whole=function() return false end} }
		if mode == "missing" then env.coroutine = false end
		local function start(p, pid, n)
			assert(p == player and pid == 0 and n == turn)
			opens = opens + 1
			sweep(turn, true, player)
			states = states + 1
		end
		local done = tiles.openBoard(start, player, 0, turn)
		local slices = 0
		while not done do
			assert(states == 0 and opens == 1 and tiles.reading and slices < 13)
			local checkpoint = s.sent
			assert(checkpoint > 0 and checkpoint % 250 == 0)
			-- Repeated native publications are not an opportunity to draw.
			assert(not tiles.openBoard(nil, player, 0, turn) and s.sent == checkpoint)
			now = now + (mode == "slow" and 2 or huge and .12 or .03)
			if slices == 0 then
				assert(not tiles.pollBoard())
				assert(not tiles.openBoard(nil, player, 0, turn) and s.sent == checkpoint)
			end
			if mode == "replace" then env.ExposedMembers.CivvisSoloOpen = {seat=0, turn=turn} end
			if mode == "closed" then open.close = "timeout" end
			assert(tiles.pollBoard())
			slices = slices + 1
			local pid = mode == "wrongseat" and 1 or 0
			local currentTurn = mode == "later" and turn + 1 or turn
			done = tiles.openBoard(nil, player, pid, currentTurn)
			-- On a busy Mac the original 0.8 s cutoff let a single
			-- callback take the last 3,496 plots and stall for 227 ms.
			assert(s.sent - checkpoint <= 1000)
			if mode == "replace" or mode == "closed" or pid ~= 0 or currentTurn ~= turn then
				assert(not done and not tiles.reading and states == 0 and s.sent == checkpoint)
				return
			end
		end
		assert(not tiles.reading and states == 1 and opens == 1)
		if mode == "satellite" then
			assert(s.sent == 6996 and slices >= 7 and slices < 13)
		else
			assert(slices == (mode == "game" and 4 or mode == "slow" and 2 or mode == "no_clock" and 1 or 0))
		end
		local result = s.events
		assert(sweep(turn + 1, true, player) == 0 and #s.events == 0)
		return result
	end
	assert(same(scan(14, "baseline"), scan(14, "satellite")))
	for _, turn in ipairs({1,14}) do
		local original = scan(turn, "app")
		assert(same(original, scan(turn, "game")))
		assert(same(original, scan(turn, "missing")))
		assert(same(original, scan(turn, "slow")))
		assert(same(original, scan(turn, "no_clock")))
		scan(turn, "replace"); scan(turn, "closed")
		scan(turn, "wrongseat"); scan(turn, "later")
	end
end

do
	local s, sweep = fixture(current, 3, 1)
	s.rows[1].revealed = false
	s.rows[2].plot = nil
	sweep(1, true)
	assert(s.reads.plot == 2, "do not fetch unrevealed plots")
	assert(s.sent == 1 and s.events[1][2].plots[1].x == 2)
	s.rows[1].revealed = true
	assert(sweep(2) == 1 and s.events[1][2].plots[1].x == 0)
	assert(sweep(3) == 0)
end

do
	-- The old mark for owner 1 with feature 1023 was the same as
	-- owner 2 without a feature. Modded feature IDs need not fit ten bits.
	local s, sweep, env = fixture(current, 1, 1)
	local row = s.rows[1]
	env.GameInfo.Features[1023] = {FeatureType = "FEATURE_MODDED"}
	row.owner, row.feature = 1, 1023
	sweep(1, true)
	assert(s.events[1][2].plots[1].f == "FEATURE_MODDED")
	row.owner, row.feature = 2, -1
	assert(sweep(2) == 1, "district-free border changes must reach the planner")
	local p = s.events[1][2].plots[1]
	assert(p.o == 2 and p.f == nil)
	assert(sweep(3) == 0)
end

do
	local s, sweep, env = fixture(current, 2, 1)
	local a, b = unpack(s.rows)
	a.water, a.lake = true, true
	a.flooded, a.submerged = true, true
	b.flooded, b.submerged = false, false
	sweep(1, true)
	local flood = env.TerrainManager.IsFlooded
	env.TerrainManager.IsFlooded = function(plot)
		if plot == a.plot then error("unavailable") end
		return flood(plot)
	end
	b.submerged = true
	assert(sweep(2) == 2)
	local left, right = unpack(s.events[1][2].plots)
	assert(left.flooded == nil and left.submerged and left.lk)
	assert(right.flooded == false and right.submerged)
	assert(sweep(3) == 0)
	env.TerrainManager.IsFlooded = flood
	a.flooded = false
	assert(sweep(4) == 1 and s.events[1][2].plots[1].flooded == false)
	env.TerrainManager = nil
	assert(sweep(5) == 2 and sweep(6) == 0)
	env.TerrainManager = {IsSubmerged = function() return 1 end}
	assert(sweep(7) == 0, "non-boolean readings stay unknown")
end

local function exercise(code)
	local s, sweep = fixture(code, 2, 1)
	local plot, second = s.rows[1], s.rows[2]
	plot.feature, plot.improvement, plot.route, plot.rp, plot.appeal = 1, 1, 1, true, 0
	plot.park, plot.flooded, plot.submerged, plot.pillaged = true, true, false, true
	plot.owner, plot.purchaseCity, plot.improvementOwner = 0, 9, 3
	plot.lake = true -- A land tile does not export a lake flag.
	second.district, second.complete, second.wonder, second.visible = 1, false, 1, false
	local frames = {}
	sweep(1, true); frames[#frames + 1] = s.events
	local a, b = unpack(s.events[1][2].plots)
	assert(a.f == "FEATURE_FOREST" and a.im == "IMPROVEMENT_FARM" and a.p == true)
	assert(a.oc == 9 and a.io == 3, "both ownership facts are in the payload")
	assert(a.lk == nil, "lake identity only crosses for water")
	assert(a.rt == "ROUTE_ANCIENT_ROAD" and a.rp == true and a.ap == 0 and a.np == true)
	assert(a.flooded == true and a.submerged == false and a.vis == true)
	assert(b.d == "DISTRICT_CAMPUS" and b.dc == false and b.wo == "BUILDING_PYRAMIDS" and b.vis == nil)
	assert(sweep(2) == 0, "same plots have no delta")
	frames[#frames + 1] = s.events
	second.complete, second.visible = true, true
	assert(sweep(3) == 1)
	local row = s.events[1][2].plots[1]
	assert(row.x == 1 and row.dc == true and row.vis == true, "new sight and district completion cross")
	frames[#frames + 1] = s.events
	plot.fail, plot.park, plot.water, plot.lake = "appeal", false, true, true
	assert(sweep(4) == 1)
	row = s.events[1][2].plots[1]
	assert(row.ap == nil and row.np == nil and row.lk == true, "missing appeal is not replaced with the mark's zero")
	frames[#frames + 1] = s.events
	plot.fail, plot.flooded, plot.submerged, plot.rp = nil, false, true, false
	assert(sweep(5) == 1)
	row = s.events[1][2].plots[1]
	assert(row.ap == 0 and row.flooded == false and row.submerged == true and row.rp == nil)
	frames[#frames + 1] = s.events
	local function loneDelta(turn)
		assert(sweep(turn) == 1)
		frames[#frames + 1] = s.events
		return s.events[1][2].plots[1]
	end
	plot.improvementOwner = 4
	assert(loneDelta(6).io == 4, "a changed improvement owner alone invalidates the delta")
	plot.visible, plot.improvementOwner = false, 5
	row = loneDelta(7)
	assert(row.io == 4 and row.vis == nil, "the payload retains the last owner in fog")
	plot.improvementOwner = 6
	assert(sweep(8) == 0, "a hidden ownership change does not invalidate the delta")
	frames[#frames + 1] = s.events
	plot.visible = true
	assert(loneDelta(9).io == 6, "the newly observed owner crosses")
	plot.purchaseCity = 12
	assert(loneDelta(10).oc == 12, "a changed owning city alone invalidates the delta")
	plot.lake = false
	assert(loneDelta(11).lk == nil, "a lake change alone refreshes the water payload")
	return frames, s.reads
end

local actual = exercise(current)
do
	-- The plot can name a placed district before its object is available.
	-- A later false has to reach the mirror, where a missing dc means complete.
	local s, sweep = fixture(current, 2, 1)
	local row = s.rows[1]
	local district = row.districtObject
	row.district, row.complete, row.districtObject = 1, false, nil
	sweep(1, true)
	assert(s.events[1][2].plots[1].d == "DISTRICT_CAMPUS" and s.events[1][2].plots[1].dc == nil)
	row.districtObject = district
	assert(sweep(2) == 1, "confirmed unfinished district must replace unknown completion")
	assert(s.events[1][2].plots[1].dc == false)
	assert(sweep(3) == 0)
	row.complete = true
	assert(sweep(4) == 1 and s.events[1][2].plots[1].dc == true)
	assert(sweep(5) == 0, "the next empty plot must not inherit completion")
end
do
	-- The same visible district supplies completion, defenses, parent and
	-- pillage. A replacement in fog must not inherit the old pillage bit.
	local s, sweep, env = fixture(current, 1, 1)
	local row = s.rows[1]
	row.owner, row.district, row.complete, row.pillaged = 1, 1, true, true
	env.GameInfo.Districts[1].HitPoints = 100
	sweep(1, true)
	assert(s.events[1][2].plots[1].p == true)
	row.owner, row.visible, row.pillaged = 2, false, false
	assert(sweep(2) == 1 and s.events[1][2].plots[1].p == nil, "old owner's pillage in fog")
	row.owner = 1
	assert(sweep(3) == 1 and s.events[1][2].plots[1].p == nil)
	assert(s.reads.districtPillaged == 1, "pillage read in fog")
	row.visible = true
	assert(sweep(4) == 1 and s.events[1][2].plots[1].p == false)
	row.district = -1
	assert(sweep(5) == 1)
	row.district, row.visible = 1, false
	assert(sweep(6) == 1 and s.events[1][2].plots[1].p == nil, "removed district's old status")
	assert(s.reads.districtAt == 5 and s.reads.complete == 5, "duplicate district reads")
end
do
	local s, sweep, env = fixture(current, 2, 1)
	local row = s.rows[1]
	row.owner, row.district, row.complete, row.pillaged = 1, 1, true, true
	local original = env.CityManager.GetDistrictAt
	sweep(1, true)
	env.CityManager.GetDistrictAt = function() error("district unavailable") end
	assert(sweep(2) == 1)
	local missing = s.events[1][2].plots[1]
	assert(missing.dc == nil and missing.p == true, "a failed lookup erased observed pillage")
	env.CityManager.GetDistrictAt = original
	row.pillaged, row.fail = false, "complete"
	assert(sweep(3) == 1)
	local repaired = s.events[1][2].plots[1]
	assert(repaired.dc == nil and repaired.p == false, "pillage needs no completion read")
	row.fail = nil
	assert(sweep(4) == 1 and s.events[1][2].plots[1].dc == true)
end
do
	local s, sweep, env = fixture(current, 2, 1)
	local original, errors = env.Map.GetPlot, 0
	env.CivvisK = { noteError = function(_, where) assert(where == "try"); errors = errors + 1 end }
	env.Map.GetPlot = function(x, y)
		if x == 0 then error("plot unavailable") end
		return original(x, y)
	end
	sweep(1, true)
	assert(#s.events[1][2].plots == 1 and s.events[1][2].plots[1].x == 1)
	assert(errors == 1, "a protected plot failure must still reach diagnostics")
	env.Map.GetPlot = original
	assert(sweep(2) == 1 and s.events[1][2].plots[1].x == 0)
end
do
	local s, sweep = fixture(current, 1, 1)
	local plot = s.rows[1]
	plot.appeal, plot.fail = 0, "appeal"
	sweep(1, true)
	assert(s.events[1][2].plots[1].ap == nil)
	plot.fail = nil
	assert(sweep(2) == 1, "a known zero Appeal replaces an unavailable observation")
	assert(s.events[1][2].plots[1].ap == 0 and sweep(3) == 0)
end

do
	-- t2 is a delta even at turn start. Only the starving city's visible,
	-- owned land should cross before a decision. Same-turn replans are quiet.
	local s, sweep, env = fixture(current, 5, 1)
	env.cfg.TileYields = true
	env.YieldTypes = { FOOD=0, PRODUCTION=1, GOLD=2, SCIENCE=3, CULTURE=4, FAITH=5 }
	local stored, net, pop, foods = 0.4, -1, 6, 1
	local growth = { GetFoodSurplus=function() return net end, GetFood=function() return stored end }
	local city = { GetID=function() return 0 end, GetPopulation=function() return pop end,
		GetGrowth=function() return growth end }
	local player = { GetCities=function() return { Members=function() return ipairs({city}) end } end }
	for _, row in ipairs(s.rows) do
		row.owner, row.purchaseCity = 0, 0
		row.plot.GetYield = function(_, k) return k == 0 and foods or 0 end
	end
	s.rows[2].purchaseCity, s.rows[3].visible, s.rows[5].owner = 1, false, 1
	assert(s.rows[4].water)
	sweep(1, true, player)
	foods = 3
	assert(sweep(2, true, player) == 1)
	local row = s.events[1][2].plots[1]
	assert(row.x == 0 and row.oc == 0 and row.yl[1] == 3)
	assert(sweep(2, false, player) == 0, "never replan on a forced refresh")
	stored = 1
	assert(sweep(3, true, player) == 0, "enough food in storage")
	stored = -1
	assert(sweep(4, true, player) == 0, "missing food read")
	stored, pop = 0, 1
	assert(sweep(5, true, player) == 0, "last citizen")
	pop, net = 6, 0
	assert(sweep(6, true, player) == 0)
	-- A small city that has stalled, or grows by two or less, is refreshed
	-- too, while it has room and the growth request can still be made.
	local housing = 7
	growth.GetHousing = function() return housing end
	pop = 5
	for turn, surplus in pairs({ [7]=0, [8]=2 }) do
		net = surplus
		assert(sweep(turn, true, player) == 1, "a slow small city")
		assert(sweep(turn, false, player) == 0, "a replan stays quiet")
	end
	net = 2.5
	assert(sweep(9, true, player) == 0, "it grows well")
	net, housing = 0, 6
	assert(sweep(10, true, player) == 0, "no room to grow")
	housing, pop = 9, 6
	assert(sweep(11, true, player) == 0, "a large city")
	pop = 1
	assert(sweep(99, true, player) == 1, "a lone citizen can stall")
	assert(sweep(101, true, player) == 0, "past the growth request")
	pop, net, env.cfg.TileYields = 6, -1, false
	assert(sweep(102, true, player) == 0)
end
do
	-- An engine that starts over in the middle of a game has no map. Its first
	-- board has all of it, on whatever turn, and the next is a delta again.
	local s, sweep, env = fixture(current, 13, 2)
	local whole = false
	env.cfg.SoloEmbedded, env.CivvisSolo = true, { channel = { whole = function() return whole end } }
	local function map(turn)
		local before = s.sent
		return sweep(turn, true) == nil and s.events[#s.events][1] == "tiles_done" and s.sent - before == 24
	end
	assert(map(1))
	assert(sweep(7, true) == 0 and #s.events == 0)
	whole = true
	assert(sweep(8) == 0, "a replan is a delta whatever happens")
	assert(map(8) and s.events[1][2].delta == nil and s.events[1][2].frame == nil)
	whole = false
	s.rows[1].route = 1
	assert(sweep(9, true) == 1 and s.events[1][2].delta == true)
	-- The app keeps its engine, and nobody answers for it here.
	env.cfg.SoloEmbedded, env.CivvisSolo = nil, nil
	assert(sweep(10, true) == 0 and map(25))
end
do
	-- The first look by another seat needs the plot even when the two
	-- observations are identical. Its later changes belong to it alone.
	local s, sweep, env = fixture(current, 1, 1)
	env.PlayersVisibility[1] = env.PlayersVisibility[0]
	sweep(1, true)
	assert(env.CivvisTiles.sweep({}, 1, 2, 1) == 1, "first look by seat 1")
	assert(env.CivvisTiles.sweep({}, 1, 2, 2) == 0)
	s.rows[1].appeal = 5
	assert(env.CivvisTiles.sweep({}, 1, 2, 3) == 1)
	assert(sweep(2) == 1, "seat 0 also needs the change")
end
do
	-- The old fallout key gave (1000,0) and (0,1) the same address.
	local s, sweep, env = fixture(current, 1001, 2)
	for _, row in ipairs(s.rows) do row.revealed = false end
	local a, b = s.rows[1001], s.rows[1002]
	a.revealed, a.visible, b.revealed, b.visible = true, true, true, false
	a.plot.GetIndex = function() return 1000 end
	env.Game = { GetFalloutManager = function()
		return { GetFalloutTurnsRemaining = function(_, index) assert(index == 1000); return 7 end }
	end }
	sweep(1, true)
	local visible, fog = unpack(s.events[1][2].plots)
	assert(visible.fo == 8 and fog.fo == nil, "fallout crossed a row boundary")
end
do
	-- Remembered enemy defenses stay in fog, never on the next plot.
	-- Removing the district must also retire both memories.
	local s, sweep, env = fixture(current, 2, 1)
	local key, first = 0, s.rows[1]
	first.district, first.owner, first.visible = 1, 1, false
	env.GameInfo.Districts[1].HitPoints = 100
	local health = {damage = 7, max_damage = 100, wall_damage = 2, max_wall_damage = 50}
	env.CivvisTiles.districtHealth[key] = {kind = 1, owner = 1, health = health}
	env.CivvisTiles.districtParent[key] = {kind = 1, owner = 1, parent = 42}
	sweep(1, true)
	local a, b = unpack(s.events[1][2].plots)
	assert(a.dh == health and a.oc == 42 and b.dh == nil and b.oc == nil)
	env.PlayersVisibility[2] = env.PlayersVisibility[0]
	s.events = {}
	assert(env.CivvisTiles.sweep({}, 2, 1, 1) == 2)
	local other = s.events[1][2].plots[1]
	assert(other.dh == nil and other.oc == nil, "another observer saw remembered defenses in fog")
	-- Both batch and protected scalar reads can fail on this plot.
	-- A missing observation must not discard the independent checks.
	local district, calls = first.plot.GetDistrictType, 0
	first.plot.GetDistrictType = function(...)
		calls = calls + 1
		if calls <= 2 then error("transient") end
		return district(...)
	end
	assert(sweep(2) == 1)
	local retry = s.events[1][2].plots[1]
	assert(retry.dh == health and retry.oc == 42)
	first.district = -1
	assert(sweep(3) == 1)
	local cleared = s.events[1][2].plots[1]
	assert(cleared.dh == nil and cleared.oc == nil)
	assert(not env.CivvisTiles.districtHealth[key] and not env.CivvisTiles.districtParent[key])
	assert(sweep(4) == 0)
end
do
	local s, sweep = fixture(current, 1, 1)
	local own = s.rows[1]
	own.owner, own.purchaseCity, own.improvement = 0, 10, 1
	own.pillaged, own.improvementOwner = true, 0
	sweep(1, true)
	local a = s.events[1][2].plots[1]
	assert(a.oc == 10 and a.p and a.io == 0)
	for _, field in ipairs({"owner", "improvement", "district", "visible", "improvementOwner", "pillaged"}) do
		assert(s.reads[field] == 1, "one observation on an improved plot: " .. field)
	end
end
do
	local s, sweep = fixture(current, 1, 1)
	sweep(1, true)
	assert(s.reads.districtAt == nil, "empty ground has no district object to query")
	for _, name in ipairs({"owner", "improvement", "district", "feature", "lake", "route", "rp", "wonder", "appeal", "park", "visible", "flooded", "submerged"}) do
		assert(s.reads[name] == 1, "read exactly once on the signature and payload path: " .. name)
	end
end
print("full/delta payloads, caches, optional fields and getter counts passed")

if arg[1] ~= nil then
	local previous = exporter(arg[1])
	assert(same(exercise(previous), actual), "exported payloads must match the frozen previous version")
	local function bench(code)
		local s, sweep = fixture(code, 84, 54)
		s.capture = false
		local start = os.clock()
		for t = 1, 18 do
			for i = t, #s.rows, 26 do s.rows[i].route = t % 2 == 0 and 1 or -1 end
			sweep(t, t % 6 == 1)
		end
		local ms = 1000 * (os.clock() - start)
		local total = 0
		for _, n in pairs(s.reads) do total = total + n end
		return ms, s.sent, total
	end
	local oldTimes, newTimes = {}, {}
	local sent, oldCount, newCount
	for n = 1, 7 do
		local oldTime, oldSent, newTime, newSent
		if n % 2 == 1 then
			oldTime, oldSent, oldCount = bench(previous); newTime, newSent, newCount = bench(current)
		else
			newTime, newSent, newCount = bench(current); oldTime, oldSent, oldCount = bench(previous)
		end
		assert(oldSent == newSent)
		sent = oldSent
		oldTimes[n], newTimes[n] = oldTime, newTime
	end
	table.sort(oldTimes); table.sort(newTimes)
	print(string.format("mocked 18 sweeps: %d serialized plots; %d -> %d counted host calls; median %.3f -> %.3f ms",
		sent, oldCount, newCount, oldTimes[4], newTimes[4]))

	-- Time just the uninterrupted work on the post-order scan, with no
	-- simulated wait between polls. Real frame times need a live trial.
	local function longest(code, pan)
		local s, sweep, env = fixture(code, 106, 66)
		for _, row in ipairs(s.rows) do row.revealed = true end
		local tiles, player, peaks = env.CivvisTiles, {}, {}
		env.cfg.SoloEmbedded = true
		env.ExposedMembers = {CivvisSoloOpen={seat=0, panning=pan}}
		env.CivvisClock = {now=os.clock}
		env.CivvisK = {wallSeconds=os.clock}
		sweep(1, true)
		local function scan() sweep(88, false, player) end
		for n = 1, 11 do
			s.rows[1].route, s.rows[#s.rows].route = n % 2, n % 2
			collectgarbage()
			local start, peak = scan, 0
			repeat
				local t = os.clock()
				local done = tiles.openBoard(start, player, 0, 88)
				peak = math.max(peak, os.clock() - t)
				if done then break end
				start = nil
				if not tiles.pollBoard() then assert(tiles.pollBoard()) end
			until false
			peaks[n] = peak * 1000
		end
		table.sort(peaks)
		return peaks[6], s.events
	end
	if previous:find("function CivvisTiles.openBoard", 1, true) then
		for _, pan in ipairs({false, true}) do
			local a, before = longest(previous, pan)
			local b, after = longest(current, pan)
			assert(same(before, after))
			print(string.format("mocked 6996 plots, %s, median longest call %.2f -> %.2f ms",
				pan and "panning" or "still", a, b))
		end
	end
end
