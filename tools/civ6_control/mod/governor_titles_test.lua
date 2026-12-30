-- A rival's Governor Titles, spent one behind the other in one turn (`CivvisTitles`).
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = assert(file:read("*a"));
file:close();
local block = assert(source:match("\n(CivvisTitles = {.-\nend;)\n\nlocal function applyOrders"), "CivvisTitles is missing");

-- `runOrder` asks before it sends, and the turn asks before it opens the next look.
local held = assert(source:find("if CivvisTitles.hold(player, kind, row, turn) then", 1, true));
assert(held < assert(source:find("return applyOrder(player, pid, row, turn, nil, rows);", 1, true)));
local settle = assert(source:find("CivvisTitles.settle(player, pid, turn, CivvisClock.now(),", 1, true));
assert(settle < assert(source:find("if not CivvisFrames.settled then", settle, true)));

-- Civ VI as the mod meets it: a request is carried out `delay` ticks later.
local function game(solo, titles, delay)
	local g = { tick = 0, spent = 0, sent = {}, roster = {}, queue = {}, busy = false, events = {}, pending = {} };
	local env = setmetatable({
		cfg = { SoloSeat = solo }, pendingGovernorAssignments = g.pending,
		UI = { IsGameCoreBusy = function() return g.busy; end },
		try = function(f, other) local ok, v = pcall(f); if ok then return v; end return other; end,
		emit = function(name, facts) g.events[#g.events + 1] = facts; end,
		CivvisK = { titlesSpent = function(_, spent) return spent; end },
	}, { __index = _G });
	setfenv(assert(loadstring(block)), env)();
	g.titles = env.CivvisTitles;
	local governors = { GetGovernorPointsSpent = function() return g.spent; end };
	g.player = { GetGovernors = function() return governors; end };
	g.apply = function(row)
		if row.verb == "throws" then error("a row that throws"); end
		assert(#g.queue == 0 or g.lost, "one at a time");
		if g.spent + #g.queue >= titles then return false, "no_governor_title"; end
		if row.kind == "governor_promote" and not g.roster[row.verb] then return false, "governor_promotion_unavailable"; end
		if row.kind == "governor_appoint" then
			assert(g.pending[1] == nil, "a second appointment before the first Governor has a city");
			g.pending[1] = { kind = "appoint" };
		end
		g.sent[#g.sent + 1] = row.kind .. ":" .. row.verb;
		g.queue[#g.queue + 1] = { row = row, at = g.tick + delay };
		return true, "sent";
	end
	g.batch = function(rows, turn)
		for _, row in ipairs(rows) do
			if not g.titles.hold(g.player, row.kind, row, turn) then g.apply(row); end
		end
	end
	g.step = function(turn)
		g.tick = g.tick + 1;
		while not g.lost and g.queue[1] and g.queue[1].at <= g.tick do
			local row = table.remove(g.queue, 1).row;
			g.spent = g.spent + 1;
			if row.kind == "governor_appoint" then g.roster[row.verb], g.pending[1] = true, nil; end
		end
		return g.titles.settle(g.player, 1, turn, g.tick * 0.1, g.apply);
	end
	g.play = function(turn)
		local ticks = 0;
		while g.step(turn) do ticks = ticks + 1; assert(ticks < 200, "the turn never ends"); end
		return ticks;
	end
	return g;
end
local function appoint(name) return { kind = "governor_appoint", verb = name }; end
local function promote(name) return { kind = "governor_promote", verb = name }; end

-- A late start: everything the plan ordered is in before the turn goes on, in its order.
local plan = { appoint("A"), promote("A"), promote("A"), appoint("B"), appoint("C"), promote("B"), promote("C"),
	appoint("D"), promote("D"), promote("D") };
for _, delay in ipairs({ 1, 2, 4 }) do
	local g = game(true, #plan, delay);
	g.batch(plan, 7);
	local ticks = g.play(7);
	assert(g.spent == #plan, "all titles are in when the turn goes on, not " .. g.spent);
	for i, row in ipairs(plan) do assert(g.sent[i] == row.kind .. ":" .. row.verb, "the plan's order"); end
	assert(ticks <= #plan * delay + 1, "no idle waits: " .. ticks);
	assert(g.titles.settle(g.player, 1, 7, 99, g.apply) == false);
end

-- What the game refuses for good, every turn, costs one update and holds nothing back.
local g = game(true, 9, 1);
for turn = 7, 9 do
	local before = g.spent;
	g.batch({ promote("gone"), appoint("A" .. turn), { kind = "governor_promote", verb = "throws" }, promote("A" .. turn) }, turn);
	assert(g.play(turn) <= 5, "no second is lost to a refusal");
	assert(g.spent == before + 2, "the others are carried out");
end
local lost = 0;
for _, e in ipairs(g.events) do if not e.ok then lost = lost + 1; end end
assert(lost == 6, "every failure is in the log");

-- A request the game drops, and a core that stays busy, hold the turn a second for each title.
g = game(true, 9, 1);
g.lost = true;
g.batch({ appoint("A"), promote("B"), promote("B") }, 7);
assert(g.play(7) < 40);
g = game(true, 9, 1);
g.batch({ appoint("A"), promote("A"), promote("A") }, 7);
g.busy = true;
assert(g.play(7) < 50);

-- Nothing is carried into the next turn, and an old appointment holds nothing.
g = game(true, 9, 1);
g.batch({ appoint("A"), promote("A") }, 7);
assert(g.titles.settle(g.player, 1, 8, 1, g.apply) == false and #g.sent == 0);
g = game(true, 9, 1);
g.pending[1] = { kind = "appoint" };
g.roster.A = true;
g.batch({ promote("A") }, 7);
assert(g.play(7) <= 2);

-- A turn without titles never waits. Other seats and other orders are left alone.
g = game(true, 9, 1);
assert(g.step(7) == false);
assert(not g.titles.hold(g.player, "governor_assign", {}, 7) and not g.titles.hold(g.player, "policy_deck", {}, 7));
assert(not g.titles.hold({}, "governor_promote", {}, 7), "a game without Governors is refused as before");
g = game(false, 9, 1);
g.batch({ appoint("A") }, 7);
assert(#g.sent == 1 and #g.titles.rows == 0, "only a Single Player rival waits");
print("governor_titles_test: ok");
