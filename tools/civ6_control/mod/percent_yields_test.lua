-- Check what leaves the controller, including the game's line terminator and
-- the in-memory path. Run with lua5.1 tools/civ6_control/mod/percent_yields_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a")
file:close()
local writer = assert(source:match("\n(local wireQuote;\n.-)\nCivvisK%.FIRAXIS_KINDS"))
local cfg = { RunTag = "native" }
local logged, printed, reported, direct = {}, {}, {}, {}
local prefix = "CIVVISJSON "
CivvisK = { PREFIX = prefix }
Automation = {
	GetTime = function() return 1 end,
	Log = function(line) logged[#logged+1] = line end,
}
UI = { DataError = function(line) reported[#reported+1] = line end }
CivvisSolo = { channel = { emit = function(_, _, line) direct[#direct+1] = line end } }
local emit = assert((loadstring or load)("local cfg = ...; " .. writer .. "\nreturn emit"))(cfg)
local say = print
print = function(line) printed[#printed+1] = line end
local examples = {
	{ "state", { cities = { { yield_sources = { "-10% (-0.5) from Amenities", "100%" } } } } },
	{ "tiles", { ["%"] = { "%s", "%1", "%%", "\\%", "\\u0025", '"\n% 惠' } } },
	{ "orders", { name = "%d" } },
	{ "state", { cities = { { name = "No penalty" } } } },
}
CivvisQueue = { stats = { queued = 0 } }
for i, example in ipairs(examples) do
	local kind, payload = unpack(example)
	cfg.SoloEmbedded = false
	emit(kind, payload)
	local line = assert(printed[i])
	assert(not line:find("%", 1, true), "percent reached the game's formatted log")
	assert(reported[i] == line and logged[i] == line .. "\n")
	assert(not line:find("\n", 1, true))
	cfg.SoloEmbedded = true
	emit(kind, payload)
	assert(#printed == i and #logged == i and #reported == i)
	assert(line == prefix .. direct[i]:gsub("%%", "\\u0025"))
end
assert(direct[1]:find("-10% (-0.5) from Amenities", 1, true))
assert(printed[1]:find("-10\\u0025 (-0.5) from Amenities", 1, true))
assert(printed[2]:find('"\\\\u0025"', 1, true))
assert(printed[4] == prefix .. direct[4])
print = say
print("ok - native logs preserve percentages and embedded delivery keeps the original text")
