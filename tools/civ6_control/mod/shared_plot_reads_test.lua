-- Nine rivals share what they all read alike about a plot in the fog
-- (`CivvisSolo.sharedGround`). Play random worlds twice, with and without
-- it, and compare what each rival's planner has been told.
--   lua5.1 shared_plot_reads_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua", "r"))
local source = file:read("*a"); file:close()
local code = assert(source:match("(CivvisTiles = .-)\n%-%- ★★★★★ CHANNEL PROBE"))

-- The seat's part of it, as it stands in CivvisSoloSeat.lua.
local part = assert(io.open(here .. "/CivvisSoloSeat.lua", "r"))
local helpers = assert(part:read("*a"):match("%-%- BEGIN only for the built%-in engine[^\n]*\n(.-)\n\t%-%- ★ THE FIRST LOOK"))
part:close()

local W, H, SEATS = 13, 9, 6
local GETTERS = { GetOwner = "owner", GetFeatureType = "feature", IsLake = "lake", IsWater = "water",
	GetImprovementType = "improvement", GetImprovementOwner = "improvementOwner",
	IsImprovementPillaged = "pillaged", GetRouteType = "route", IsRoutePillaged = "rp",
	GetDistrictType = "district", GetWonderType = "wonder", GetAppeal = "appeal", IsNationalPark = "park" }

-- `rows` is the one world; each `play` reads it through its own agent copies.
local function world()
	local w = { turn = 1, rows = {} }
	for i = 1, W * H do
		w.rows[i] = { owner = -1, feature = -1, lake = false, water = i % 4 == 3, improvement = -1,
			improvementOwner = -1, pillaged = false, route = -1, rp = false, district = -1, wonder = -1,
			appeal = 0, park = false, complete = false, flooded = false, submerged = false,
			fallout = 0, seen = {}, known = {} }
	end
	return w
end

local function change(w, i)
	local r, k = w.rows[i], math.random(14)
	if k == 1 then r.owner = math.random(-1, SEATS)
	elseif k == 2 then r.feature = math.random(-1, 1)
	elseif k == 3 then r.improvement = math.random(-1, 1)
	elseif k == 4 then r.improvementOwner = math.random(-1, SEATS)
	elseif k == 5 then r.pillaged = not r.pillaged
	elseif k == 6 then r.route = math.random(-1, 1)
	elseif k == 7 then r.rp = not r.rp
	elseif k == 8 then r.district = math.random(-1, 1)
	elseif k == 9 then r.wonder = math.random(-1, 1)
	elseif k == 10 then r.appeal = math.random(-4, 4)
	elseif k == 11 then r.park = not r.park
	elseif k == 12 then r.complete = not r.complete
	elseif k == 13 then r.flooded = not r.flooded
	else r.fallout = w.turn + math.random(0, 3) end
end

local function look(w, i, seat)
	local r = w.rows[i]
	-- Late in a game a rival knows most of the map and sees a quarter of it.
	r.seen[seat] = math.random(4) == 1
	if r.seen[seat] or math.random(3) > 1 then r.known[seat] = true end
end

local function play(w, shared)
	local p = { reads = 0, board = {}, sent = 0, sweeps = {} }
	local exposed = {}
	local names = {
		Features = { [1] = { FeatureType = "FEATURE_FOREST" } },
		Improvements = { [1] = { ImprovementType = "IMPROVEMENT_FARM" } },
		Routes = { [1] = { RouteType = "ROUTE_ANCIENT_ROAD" } },
		Districts = { [1] = { DistrictType = "DISTRICT_CAMPUS", HitPoints = 100 } },
		Buildings = { [1] = { BuildingType = "BUILDING_PYRAMIDS" } },
	}
	local plots, districts = {}, {}
	for i, r in ipairs(w.rows) do
		local plot = { GetX = function() return (i - 1) % W end, GetIndex = function() return i - 1 end,
			GetY = function() return math.floor((i - 1) / W) end }
		for name, key in pairs(GETTERS) do
			plot[name] = function() p.reads = p.reads + 1; return r[key] end
		end
		plots[i] = setmetatable(plot, { __index = function() return function() return -1 end end })
		districts[i] = { GetID = function() return i end, IsComplete = function() return r.complete end,
			IsPillaged = function() return r.pillaged end }
	end
	local function at(x, y) return y * W + x + 1 end
	local visibility = {}
	for seat = 0, SEATS - 1 do
		p.board[seat] = {}
		visibility[seat] = { IsVisible = function(_, x, y) return w.rows[at(x, y)].seen[seat] == true end }
	end
	for seat = 0, SEATS - 1 do
		local env = setmetatable({
			cfg = { ExportState = true, TileYields = false, SoloEmbedded = true },
			CivvisControlConfig = { SharedGround = shared },
			ExposedMembers = exposed,
			CivvisSolo = { channel = { whole = function() return false end },
				shipped = { Game = { GetCurrentGameTurn = function() return w.turn end } } },
			try = function(f, fallback)
				local ok, v = pcall(f); if ok then return v end; return fallback
			end,
			Map = { GetGridSize = function() return W, H end, GetPlot = function(x, y) return plots[at(x, y)] end },
			Game = { GetFalloutManager = function()
				return { GetFalloutTurnsRemaining = function(_, index)
					return math.max(0, w.rows[index + 1].fallout - w.turn)
				end }
			end },
			CityManager = { GetDistrictAt = function(x, y)
				return w.rows[at(x, y)].district == 1 and districts[at(x, y)] or nil
			end },
			Cities = { GetPlotPurchaseCity = function() return nil end },
			PlayersVisibility = visibility, GameInfo = names,
			TerrainManager = { GetCoastalLowlandType = function() return -1 end,
				IsFlooded = function(plot) return w.rows[plot:GetIndex() + 1].flooded end,
				IsSubmerged = function(plot) return w.rows[plot:GetIndex() + 1].submerged end },
			plotRevealed = function(_, x, y) return w.rows[at(x, y)].known[seat] == true end,
			visibleResourceName = function() return nil end, riverMask = function() return 0 end,
			typeName = function(group, field, index)
				local row = names[group] and names[group][index]; return row and row[field] or nil
			end,
			emit = function(kind, row)
				if kind ~= "tiles" then return end
				for _, plot in ipairs(row.plots) do
					p.sent = p.sent + 1
					p.board[seat][at(plot.x, plot.y)] = plot
				end
			end,
		}, { __index = _G })
		local own = assert(loadstring(helpers)); setfenv(own, env); own()
		local chunk = assert(loadstring(code .. "\nreturn exportTiles\n")); setfenv(chunk, env)
		local full = chunk()
		p.sweeps[seat] = function(whole)
			if whole then full({}, seat, 1, 0) else env.CivvisTiles.sweep({}, seat, w.turn + 1, 0) end
		end
	end
	p.exposed = exposed
	return p
end

local function same(a, b)
	if type(a) ~= "table" or type(b) ~= "table" then return a == b end
	for k, v in pairs(a) do if not same(v, b[k]) then return false end end
	for k in pairs(b) do if a[k] == nil then return false end end
	return true
end

local readsNew, readsOld, late = 0, 0, 0
for seed = 1, 60 do
	math.randomseed(seed)
	local w = world()
	local inRound = seed % 2 == 0 -- half the worlds also change between two rivals' turns
	for i = 1, W * H do
		for seat = 0, SEATS - 1 do look(w, i, seat) end
		for _ = 1, 4 do change(w, i) end
	end
	local new, old = play(w, true), play(w, false)
	for seat = 0, SEATS - 1 do new.sweeps[seat](true); old.sweeps[seat](true) end
	new.reads, old.reads = 0, 0
	-- The round each plot last changed in, and whether a seat's row may lag.
	local touched = {}
	for turn = 2, 14 do
		w.turn = turn
		for _ = 1, 12 do change(w, math.random(W * H)) end
		for _ = 1, 12 do look(w, math.random(W * H), math.random(0, SEATS - 1)) end
		for seat = 0, SEATS - 1 do
			for _ = 1, 2 do -- two looks in one turn
				new.sweeps[seat](); old.sweeps[seat]()
				for i, row in pairs(old.board[seat]) do
					if not same(row, new.board[seat][i]) then
						assert(inRound and touched[i] == turn and not w.rows[i].seen[seat],
							("seed %d turn %d seat %d plot %d differs"):format(seed, turn, seat, i))
						late = late + 1
					end
				end
				if inRound then
					for _ = 1, 3 do
						local i = math.random(W * H); change(w, i); touched[i] = turn
					end
					look(w, math.random(W * H), math.random(0, SEATS - 1))
				end
			end
		end
	end
	-- One quiet round later nobody lags.
	w.turn = 15
	for seat = 0, SEATS - 1 do
		new.sweeps[seat](); old.sweeps[seat]()
		assert(same(old.board[seat], new.board[seat]), "seed " .. seed .. ": a change never arrived")
	end
	-- An earlier save starts the shared record afresh.
	local before = new.exposed.CivvisSoloGround
	w.turn = 9
	for i = 1, W * H do change(w, i) end
	for seat = 0, SEATS - 1 do new.sweeps[seat](); old.sweeps[seat]() end
	assert(new.exposed.CivvisSoloGround ~= before)
	for seat = 0, SEATS - 1 do assert(same(old.board[seat], new.board[seat]), "after an earlier save") end
	readsNew, readsOld = readsNew + new.reads, readsOld + old.reads
end
assert(late > 0, "the worlds never exercised a change behind a rival's back")
assert(readsNew < readsOld * .6, "the shared record saved too little")
print(("shared plot reads: ok, %d of %d plot reads, %d rows a round late"):format(readsNew, readsOld, late))
