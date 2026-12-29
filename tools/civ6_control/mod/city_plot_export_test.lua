-- One city plot supplies its work, specialist, district and Wonder readings.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a")
f:close()
local start = assert(source:find("local function exportState", 1, true))
local function section(first, last)
	local a = assert(source:find(first, start, true))
	return source:sub(a, assert(source:find(last, a, true)) - 1)
end
local errors = {}
CivvisK = {noteError = function(msg) errors[#errors + 1] = msg end}
CivvisExportClock = {lap = function() end}
local read = assert(loadstring(table.concat({
	assert(source:match("local function try%(fn, fallback%)\n.-\nend")),
	section("local function plotYields", "if cfg.ExportState"),
	"return function(city) local workPlots = nil",
	section("local placed = nil", "-- Great People disappear after activation"),
	"return placed, worked, specialists, wonders end",
}, "\n")))()

GameInfo = {
	Districts = {
		[0] = {DistrictType = "DISTRICT_CITY_CENTER"},
		[1] = {DistrictType = "DISTRICT_CAMPUS"},
		[2] = {DistrictType = "DISTRICT_WONDER"},
	},
	Buildings = {[5] = {BuildingType = "BUILDING_POTALA_PALACE"}},
}
YieldTypes = {FOOD = 0, PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5}
DefenseTypes = {DISTRICT_GARRISON = 0, DISTRICT_OUTER = 1}
local xs, ys, visits, workers = 0, 0, 0, 0
local function plot(n, district, wonder)
	return {
		GetX = function() xs = xs + 1 return n end,
		GetY = function() ys = ys + 1 return 3 end,
		GetDistrictType = function() return district end,
		GetWorkerCount = function() workers = workers + 1 return 2 end,
		GetWonderType = function() return wonder end,
		IsWonderComplete = function() return true end,
		GetYield = function(_, yield) return n + yield end,
	}
end
local plots = {plot(1, 0, -1), plot(2, 1, -1), plot(3, 2, 5), plot(4, -1, -1)}
local purchased = {1, 2, 3, 4, 5}
Map = {
	GetCityPlots = function() return {GetPurchasedPlots = function() return purchased end} end,
	GetPlotByIndex = function(index) visits = visits + 1 return plots[index] end,
}
local campus = {
	GetX = function() return 2 end,
	GetY = function() return 3 end,
	IsComplete = function() return false end,
	GetDamage = function(_, kind) return 20 + kind end,
	GetMaxDamage = function(_, kind) return 100 + kind end,
}
local districts = {
	Members = function() return ipairs({campus}) end,
	IsPillaged = function(_, kind, index) return kind == 1 and index == 2 end,
}
local citizens = {IsPlotWorked = function(_, x, y) return x == 4 and y == 3 end}
local city = {
	GetDistricts = function() return districts end,
	GetCitizens = function() return citizens end,
}
local placed, worked, specialists, wonders = read(city)
assert(#placed == 3 and #worked == 1 and #specialists == 2 and #wonders == 1)
assert(worked[1].x == 4 and worked[1].y == 3 and worked[1].yields.faith == 9)
assert(placed[1].complete == nil and placed[1].damage == nil)
assert(placed[2].x == 2 and placed[2].complete == false and placed[2].pillaged)
assert(placed[2].damage == 20 and placed[2].wall_damage == 21)
assert(placed[2].max_damage == 100 and placed[2].max_wall_damage == 101)
assert(specialists[1] == "DISTRICT_CAMPUS" and specialists[2] == specialists[1])
assert(wonders[1].type == "BUILDING_POTALA_PALACE" and wonders[1].x == 3 and wonders[1].y == 3)
assert(xs == 4 and ys == 4 and visits == 5 and workers == 1 and #errors == 0)

-- One broken accessor must not lose the other readings on that plot.
plots[2].GetWonderType = function() error("wonder unavailable") end
plots[3].GetDistrictType = function() error("district unavailable") end
plots[4].GetDistrictType = plots[3].GetDistrictType
visits = 0
placed, worked, specialists, wonders = read(city)
assert(#placed == 2 and placed[2].wall_damage == 21 and #specialists == 2)
assert(#worked == 1 and worked[1].x == 4 and #wonders == 1 and wonders[1].x == 3)
assert(#errors == 3 and visits == 6)
plots[2].GetWonderType = function() return -1 end
plots[3].GetDistrictType = function() return 2 end
plots[4].GetDistrictType = function() return -1 end
visits = 0
read(city)
assert(visits == 5 and #errors == 3)
purchased = nil
placed, worked, specialists, wonders = read(city)
assert(placed == nil and worked == nil and specialists == nil and wonders == nil)
print("city_plot_export_test: ok")
