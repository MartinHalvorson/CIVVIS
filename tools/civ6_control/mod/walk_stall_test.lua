-- A rival's unit that stopped short of its plot lets its follow-up go as soon as Civ VI
-- says it cannot arrive this turn (`CivvisQueue.walkStalled`). Run from the repository root.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = assert(file:read("*a"));
file:close();
local rule = assert(source:match("\n(CivvisQueue%.walkStalled = function.-\nend;)"), "walkStalled is missing");
local ticks = {};
for name, value in source:gmatch("\nCivvisQueue%.(WALK_%u+_TICKS) = (%d+);") do ticks[name] = tonumber(value); end
assert(ticks.WALK_STALL_TICKS == 10 and ticks.WALK_ASK_TICKS == 3);
assert(source:find("CivvisQueue.walkStalled(entry, ux, uy, unit, subject)", 1, true), "the drain does not hand the unit over");
assert(source:find("entry.asked_step = nil, ux, uy, nil;", 1, true), "a new leg keeps the last answer");

-- Walks a unit along `steps` ({tick, x}) towards x = 5 and returns the tick that gives up.
local function walk(o)
	local asked, told, busy = 0, 0, o.busy;
	local env = setmetatable({
		cfg = { SoloSeat = o.solo }, Game = { GetCurrentGameTurn = function() return 7; end },
		UI = { IsGameCoreBusy = function() return busy == true; end },
		try = function(f, other) local ok, v = pcall(f); if ok then return v; end return other; end,
		emit = function(name, facts)
			assert(name == "queue_walk_stopped" and facts.unit == 42 and facts.turn == 7);
			told = told + 1;
		end,
		CivvisQueue = { WALK_STALL_TICKS = 10, WALK_ASK_TICKS = 3,
			pathLandsThisTurn = function(_, x, y)
				assert(x == 5 and y == 0);
				asked = asked + 1;
				if type(o.lands) == "table" then return o.lands[asked]; end
				return o.lands;
			end },
	}, { __index = _G });
	setfenv(assert(loadstring(rule)), env)();
	local entry = { wait = 0, rows = o.rows or { {} }, expect = { x = 5, y = 0 }, origin = { x = 0, y = 0 } };
	local x = 0;
	for tick = 1, 30 do
		entry.wait = tick;
		if o.idle_from == tick then busy = false; end
		for _, step in ipairs(o.steps) do if step[1] == tick then x = step[2]; end end
		if env.CivvisQueue.walkStalled(entry, x, 0, o.unit ~= false and {} or nil, 42) then return tick, asked, told; end
	end
	return nil, asked, told;
end
local function check(name, o, tick, asked, told)
	local a, b, c = walk(o);
	assert(a == tick and b == asked and c == told,
		string.format("%s: tick %s asked %s told %s", name, tostring(a), tostring(b), tostring(c)));
end

local stops = { { 1, 2 } };
check("cannot arrive", { solo = true, steps = stops, lands = false }, 4, 1, 1);
check("can still arrive: ten ticks as before", { solo = true, steps = stops, lands = true }, 11, 1, 0);
check("automated games as before", { steps = stops, lands = false }, 11, 0, 0);
check("no unit to ask", { solo = true, steps = stops, lands = false, unit = false }, 11, 0, 0);
check("a busy core is not asked", { solo = true, steps = stops, lands = false, busy = true, idle_from = 7 }, 7, 1, 1);
check("never left its plot: not judged here", { solo = true, steps = {}, lands = false }, nil, 0, 0);
check("arrived", { solo = true, steps = { { 1, 5 } }, lands = false }, nil, 0, 0);
check("no follow-up", { solo = true, steps = stops, lands = false, rows = {} }, nil, 0, 0);
check("walks on and stops again", { solo = true, steps = { { 1, 2 }, { 5, 3 } }, lands = { true, false } }, 8, 2, 1);
check("steps every other tick", { solo = true, steps = { { 1, 1 }, { 3, 2 }, { 5, 3 }, { 7, 4 }, { 9, 5 } }, lands = false }, nil, 0, 0);
print("walk stall: ok");
