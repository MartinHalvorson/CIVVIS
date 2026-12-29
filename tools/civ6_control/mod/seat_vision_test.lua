-- A rival needs its own view, even when the host cannot answer by coordinates.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local block = assert(f:read("*a"):match("(local revealedHow = nil;.-)local enemyGroundMemo"))
f:close()

local function fixture(visibility, solo)
	local state = { lookups = 0, plots = 0, events = {} }
	local env = setmetatable({
		cfg = { SoloSeat = solo }, PlayersVisibility = visibility,
		CivvisK = { noteError = function(err) state.err = err end },
		Map = {
			GetPlotIndex = function(x, y)
				state.lookups = state.lookups + 1
				return y * 12 + x
			end,
			GetPlot = function()
				state.plots = state.plots + 1
				return { IsRevealed = function() return true end }
			end,
		},
		try = function(fn, fallback)
			local ok, result = pcall(fn)
			if ok then return result end
			return fallback
		end,
		emit = function(kind, fields)
			assert(kind == "revealed_api")
			table.insert(state.events, fields.how)
		end,
	}, { __index = _G })
	local fn = assert(loadstring(block .. "\nreturn plotRevealed"))
	setfenv(fn, env)
	return fn(), state, env
end

local human = { IsRevealed = function() return true end }
local blind = { IsRevealed = function() error("host unavailable") end }
do
	local read, state = fixture({ [0] = human, [1] = blind }, true)
	assert(not read(1, 3, 0), "must not use the human view on a failed rival query")
	assert(state.err:find("host unavailable", 1, true))
	assert(not read(2, 3, 0), "missing visibility does not reveal a rival's map")
	assert(state.plots == 0 and #state.events == 1 and state.events[1] == "none")
	assert(read(0, 3, 0), "other seats retain their own sight")
end
do
	local read, state = fixture({ [1] = {
		IsRevealed = function(_, x, y) return y == nil end,
		IsVisible = function() return true end,
	} }, true)
	assert(not read(1, 0, 0), "an explicit false wins")
	assert(state.lookups == 0 and state.plots == 0 and state.events[1] == "PlayersVisibility")
end
do
	local read, state = fixture({ [1] = {
		IsRevealed = function(_, i, y)
			if y ~= nil then error("index only") end
			return i == 0 or i == 15
		end,
		IsVisible = function() return true end,
	} }, true)
	assert(read(1, 0, 0) and read(1, 3, 1) and not read(1, 3, 2))
	assert(state.plots == 0 and state.events[1] == "PlayersVisibility.index")
end
do
	local read, state, env = fixture({ [1] = {
		IsRevealed = function(_, i, y) if y == nil then return true end end,
		IsVisible = function(_, x, y) return x == 4 and y == 1 end,
	} }, true)
	env.Map.GetPlotIndex = function() return -1 end
	assert(read(1, 4, 1) and not read(1, 4, 2))
	assert(state.events[1] == "PlayersVisibility.visible")
	env.Map.GetPlotIndex = nil
	env.PlayersVisibility = nil
	assert(not read(1, 4, 1) and state.plots == 0)
end
do
	-- Existing external controller diagnostics have their own fallback.
	local read, state, env = fixture({}, false)
	assert(read(1, 0, 0) and state.plots == 1 and state.events[1] == "plot")
	env.Map.GetPlot = nil
	assert(read(1, 0, 0))
end
print("seat-specific plot revelation and unavailable API fallbacks passed")
