-- Verify the zero-closure tile-export fast path and `esc` fast path produce
-- exact payloads while skipping district/GameInfo queries on bare plots.
--
-- Run: lua5.1 tools/civ6_control/mod/export_tiles_fast_path_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua", "rb"))
local source = f:read("*a")
f:close()

-- 1. Extract and test `esc` + `encode` directly (fast-path vs escaped chars).
local encBlock = assert(source:match("(local function esc%(s%).-local function emit)"))
encBlock = encBlock:gsub("local function emit$", "return esc, encode")
local escFn, encodeFn = assert(loadstring(encBlock))()
assert(escFn("TERRAIN_GRASS") == "TERRAIN_GRASS", "plain string unchanged")
assert(escFn('a\\b"c\nd\re\tf') == 'a\\\\b\\"c\\nd\\re\\tf', "control chars escaped")
assert(encodeFn({ b = 2, a = 'x"y' }) == '{"a":"x\\"y","b":2}', "encode sorts keys and escapes")

-- 2. Extract the CivvisTiles + exportTiles section and test full + delta sweeps.
local section = assert(source:match("(CivvisTiles = .-)\n%-%- ★★★★★ CHANNEL PROBE"))
local emitted = {}
local counts = { districtAt = 0, districtInfoNeg = 0, typeLookups = 0 }

local W, H = 6, 4
local plots = {}
for y = 0, H - 1 do
	for x = 0, W - 1 do
		local isDistrict = (x == 2 and y == 1)
		local isFarm = (x == 1 and y == 1)
		local isWonder = (x == 3 and y == 1)
		local isWater = (x == 0 and y == 0)
		local owner = (x == 2 and y == 1) and 1 or ((x == 1 and y == 1) and 0 or -1)
		plots[y * W + x] = {
			x = x, y = y,
			owner = owner,
			terrain = isWater and 1 or 0,
			feature = (x == 4 and y == 2) and 0 or -1,
			imp = isFarm and 0 or -1,
			impPillaged = false,
			dist = isDistrict and 0 or -1,
			wonder = isWonder and 0 or -1,
			water = isWater,
			lake = isWater,
			appeal = 2,
			natPark = (x == 4 and y == 2),
			route = (x == 1 and y == 1) and 0 or -1,
			routePillaged = false,
			flooded = false,
			submerged = false,
		}
	end
end

local function makePlotObj(p)
	return {
		GetX = function() return p.x end,
		GetY = function() return p.y end,
		GetOwner = function() return p.owner end,
		GetTerrainType = function() return p.terrain end,
		GetFeatureType = function() return p.feature end,
		GetResourceType = function() return -1 end,
		GetImprovementType = function() return p.imp end,
		GetImprovementOwner = function() return p.owner end,
		IsImprovementPillaged = function() return p.impPillaged end,
		GetDistrictType = function() return p.dist end,
		GetWonderType = function() return p.wonder end,
		GetRouteType = function() return p.route end,
		IsRoutePillaged = function() return p.routePillaged end,
		GetContinentType = function() return -1 end,
		IsWater = function() return p.water end,
		IsLake = function() return p.lake end,
		IsImpassable = function() return false end,
		IsFreshWater = function() return false end,
		IsRiver = function() return false end,
		GetAppeal = function() return p.appeal end,
		IsNationalPark = function() return p.natPark end,
		GetYield = function() return 0 end,
	}
end

local plotObjs = {}
for k, p in pairs(plots) do plotObjs[k] = makePlotObj(p) end

local env = setmetatable({
	cfg = { ExportState = true, TileExportEvery = 25, TileDelta = true, TileYields = false, TileChunk = 250 },
	try = function(fn, fallback)
		local ok, v = pcall(fn)
		if ok then return v end
		return fallback
	end,
	emit = function(kind, payload)
		emitted[#emitted + 1] = { kind = kind, payload = payload }
	end,
	plotRevealed = function() return true end,
	riverMask = function() return 0 end,
	visibleResourceName = function() return nil end,
	typeName = function(tbl, col, idx)
		counts.typeLookups = counts.typeLookups + 1
		if tbl == "Terrains" then return idx == 1 and "TERRAIN_COAST" or "TERRAIN_GRASS" end
		if tbl == "Features" and idx == 0 then return "FEATURE_FOREST" end
		if tbl == "Improvements" and idx == 0 then return "IMPROVEMENT_FARM" end
		if tbl == "Routes" and idx == 0 then return "ROUTE_ANCIENT_ROAD" end
		return nil
	end,
	Map = {
		GetGridSize = function() return W, H end,
		GetPlot = function(x, y) return plotObjs[y * W + x] end,
	},
	PlayersVisibility = {
		[0] = {
			IsVisible = function() return true end,
			IsRevealed = function() return true end,
		},
	},
	TerrainManager = {
		GetCoastalLowlandType = function() return -1 end,
		IsFlooded = function(plot) return plots[plot:GetY() * W + plot:GetX()].flooded end,
		IsSubmerged = function(plot) return plots[plot:GetY() * W + plot:GetX()].submerged end,
	},
	Cities = {
		GetPlotPurchaseCity = function()
			return { GetOwner = function() return 0 end, GetID = function() return 42 end }
		end,
	},
	CityManager = {
		GetDistrictAt = function(x, y)
			counts.districtAt = counts.districtAt + 1
			if x == 2 and y == 1 then
				return {
					IsComplete = function() return true end,
					IsPillaged = function() return false end,
					GetID = function() return 7 end,
					GetCity = function()
						return {
							GetOwner = function() return 1 end,
							GetX = function() return 2 end,
							GetY = function() return 0 end,
							GetID = function() return 99 end,
						}
					end,
					GetDamage = function() return 0 end,
					GetMaxDamage = function() return 200 end,
				}
			end
			return nil
		end,
	},
	DefenseTypes = { DISTRICT_GARRISON = 0, DISTRICT_OUTER = 1 },
	GameInfo = {
		Districts = setmetatable({
			[0] = { DistrictType = "DISTRICT_ENCAMPMENT", AttackRange = 2 },
		}, {
			__index = function(_, k)
				if type(k) == "number" and k < 0 then
					counts.districtInfoNeg = counts.districtInfoNeg + 1
				end
				return nil
			end,
		}),
		Buildings = {
			[0] = { BuildingType = "BUILDING_PYRAMIDS" },
		},
	},
}, { __index = _G })

local chunk = assert(loadstring(section .. "\nreturn exportTiles"))
setfenv(chunk, env)
local exportTiles = chunk()

-- Full sweep on turn 1
exportTiles({}, 0, 1, 0, false)
assert(#emitted == 2 and emitted[1].kind == "tiles" and emitted[2].kind == "tiles_done",
	"full sweep emits one tile chunk and tiles_done")
assert(#emitted[1].payload.plots == W * H, "all 24 plots exported")
assert(counts.districtInfoNeg == 0,
	"bare plots must not query GameInfo.Districts[-1], got " .. counts.districtInfoNeg)
-- Only the 1 district plot (2,1) may trigger CityManager.GetDistrictAt
-- (pillageState + healthState + parentState + distComplete + chunk oc -> at most 5 calls, never 24+)
assert(counts.districtAt <= 6,
	"non-district plots must not call CityManager.GetDistrictAt, got " .. counts.districtAt)
-- Per-sweep typeName cache: 2 terrains + 1 feature + 1 improvement + 1 route = 5 unique lookups, not 24+
assert(counts.typeLookups == 5,
	"per-sweep typeName cache should make 5 unique lookups, got " .. counts.typeLookups)

local byPos = {}
for _, row in ipairs(emitted[1].payload.plots) do
	byPos[row.x .. "," .. row.y] = row
end
assert(byPos["0,0"].t == "TERRAIN_COAST" and byPos["0,0"].w == true and byPos["0,0"].lk == true)
assert(byPos["1,1"].im == "IMPROVEMENT_FARM" and byPos["1,1"].oc == 42 and byPos["1,1"].rt == "ROUTE_ANCIENT_ROAD")
assert(byPos["2,1"].d == "DISTRICT_ENCAMPMENT" and byPos["2,1"].dc == true and byPos["2,1"].oc == 99)
assert(byPos["2,1"].dh ~= nil and byPos["2,1"].dh.max_damage == 200)
assert(byPos["3,1"].wo == "BUILDING_PYRAMIDS")
assert(byPos["4,2"].f == "FEATURE_FOREST" and byPos["4,2"].np == true)

-- Delta sweep with no changes emits 0 plots
emitted = {}
local fresh0 = env.CivvisTiles.sweep({}, 0, 2, 0)
assert(fresh0 == 0 and #emitted == 0, "unchanged delta sweep must emit nothing")

-- Mutate one plot (pillage the farm at 1,1) -> delta emits exactly that 1 plot
plots[1 * W + 1].impPillaged = true
emitted = {}
local fresh1 = env.CivvisTiles.sweep({}, 0, 2, 1)
assert(fresh1 == 1 and #emitted == 2 and emitted[1].payload.plots[1].x == 1
	and emitted[1].payload.plots[1].y == 1 and emitted[1].payload.plots[1].p == true,
	"single changed plot must emit exactly 1 delta plot with p=true")

print("export_tiles_fast_path_test passed")
