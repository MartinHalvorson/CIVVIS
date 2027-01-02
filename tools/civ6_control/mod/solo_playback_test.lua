-- A Single Player rival of the built-in engine goes on as soon as Civ VI shows what it
-- did, and knows when nothing more is to come (CivvisSoloSeat.lua, `playedBack` and
-- `allDone`). What the order queue makes of both is in hotseat_queue_stall_test.lua.
--
-- Run: lua5.1 tools/civ6_control/mod/solo_playback_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local host = {}
setmetatable(host, {
	__index = function() return host end, __call = function() return host end,
	__newindex = function() end,
})
setmetatable(_G, { __index = function() return host end })
local checks = 0
local function check(got, want, what)
	checks = checks + 1
	assert(got == want, what .. ": " .. tostring(got) .. " instead of " .. tostring(want))
end

local events, peek, sent, busy = {}, nil, {}, false
local function game(embedded)
	events, peek, sent, busy = {}, nil, {}, false
	Events = setmetatable({}, { __index = function(_, name)
		return { Add = function(f) events[name] = events[name] or {}; table.insert(events[name], f) end, Remove = function() end }
	end })
	LuaEvents = setmetatable({}, { __index = function(_, name)
		return { Add = function(f) if name == "CivvisControlPeek" then peek = f end end, Remove = function() end }
	end })
	UnitManager = { RequestOperation = function() end, RequestCommand = function() end }
	Game = { GetCurrentGameTurn = function() return 90 end }
	GameConfiguration = { GetStartTurn = function() return 1 end }
	UI = { IsGameCoreBusy = function() return busy == "core" end, IsProcessingMessages = function() return busy == "messages" end,
		RequestPlayerOperation = function(seat, what, order) sent[#sent + 1] = { seat, what, order } end }
	PlayerOperations = { EXECUTE_SCRIPT = "script" }
	ExposedMembers = { CivvisSoloOpen = { seat = 3, turn = 90 } }
	CivvisFrames = { GROUND_LOOKS_TO = 75 }
	CivvisQueue = { waiting = false, carriedOut = function() return false end, awaitsGame = function() return CivvisQueue.waiting end }
	CivvisControlConfig = { HotseatSeat = 3, SoloSeat = true, SoloEmbedded = embedded }
	local file = assert(io.open(here .. "/CivvisSoloSeat.lua")); local text = file:read("*a"); file:close()
	-- The desktop app's scripts go without the built-in engine's part (install.py).
	if not embedded then
		local from, to = text:find("-- BEGIN only for the built-in engine", 1, true), select(2, text:find("-- END only for the built-in engine", 1, true))
		text = text:sub(1, from - 1) .. text:sub(to + 1)
	end
	assert(loadstring(text, "=CivvisSoloSeat.lua"))()
	CivvisSolo.channel = { live = function() return true end }
	CivvisSolo.answer = function() end
	CivvisSolo.played = true
end
local function fire(name, ...) for _, f in ipairs(events[name] or {}) do f(...) end end
-- One draw of the game's: what the agent is woken for, "tick" or "between".
local function draw(glance)
	CivvisFrames.wakeHeld = nil
	peek(0.01, glance)
	return CivvisFrames.wakeHeld and (CivvisSolo.between and "between" or "tick") or nil
end
local function draws(n) local out; for _ = 1, n do out = draw() or out end; return out end

game(true)
CivvisQueue.waiting = true
check(draws(4), nil, "four peeks of five do nothing")
check(draw(), "tick", "the fifth is a tick")
fire("GameCoreEventPlaybackComplete")
check(draw(), "between", "shown: the next peek goes on, between two ticks")
check(draws(3), nil, "once for each time")
check(draw(), "tick", "the ticks keep their pace")
draws(4); fire("GameCoreEventPlaybackComplete")
check(draw(), "tick", "a tick that is due counts")
check(draws(4), nil, "and nothing is left over for later")
CivvisQueue.waiting = false
draw(); fire("GameCoreEventPlaybackComplete")
check(draw(), nil, "nothing is awaited: no extra tick")
-- `CivvisQueue.carriedOut` with orders still queued is an early look: between two ticks too.
-- With none queued it is the seat's next step and counts.
local plain = CivvisQueue.carriedOut
CivvisQueue.carriedOut = function() CivvisQueue.early = true; return true end
check(draw(), "between", "an early look at the queue is no tick")
CivvisQueue.carriedOut = function() return true end
check(draw(), "tick", "the orders are all done: a tick, and no old mark is left")
CivvisQueue.carriedOut = plain
CivvisQueue.early = true
check(draws(5), "tick", "a mark nobody took is gone with the next draw")
check(CivvisQueue.early, nil, "for good")
draws(2)
CivvisQueue.waiting = true
CivvisSolo.played = false
fire("GameCoreEventPlaybackComplete")
CivvisSolo.played = true
check(draw(), nil, "another player's events are not this seat's")

-- `allDone`. Ten peeks after the last order one more request goes out, behind all others.
local function ask() game(true); CivvisQueue.waiting = true; CivvisQueue.orderBeat = 0; return CivvisSolo end
local solo = ask()
draws(9)
check(solo.allDone(), false, "the last order is too young")
check(#sent, 0, "so nothing is asked")
draw(); check(solo.allDone(), false, "asked, not answered")
check(#sent, 1, "one request"); check(sent[1][1], 3, "of this seat"); check(sent[1][2], "script", "a script")
check(sent[1][3].OnStart, "CivvisSoloDone", "that does nothing but say so"); check(sent[1][3].Turn, 90, "this turn")
draws(30); check(solo.allDone(), false, "without an answer never")
check(#sent, 1, "asked once")
ExposedMembers.CivvisSoloOpen.done = sent[1][3].Id
check(solo.allDone(), false, "the answer is there, what it did may still show")
draws(9); check(solo.allDone(), false, "for ten peeks")
draw(); check(solo.allDone(), true, "all is done")
busy = "core"; check(solo.allDone(), false, "not with a busy core")
busy = "messages"; check(solo.allDone(), false, "nor with news on its way"); busy = false
check(solo.allDone(), true, "still done")
fire("UnitMoved", 3, 7); check(solo.allDone(), false, "a unit moved: wait again")
draws(9); check(solo.allDone(), false, "for ten more"); draw(); check(solo.allDone(), true, "and then it is")
fire("CombatVisBegin"); draws(20); check(solo.allDone(), false, "a fight on the screen holds back what came after it")
fire("CombatVisEnd"); draws(10); check(solo.allDone(), true, "until it is over")
UnitManager.RequestOperation("unit", 5)
check(solo.allDone(), false, "a new order")
draws(10); check(solo.allDone(), false, "needs a new answer"); check(#sent, 2, "and a new request")
check(sent[2][3].Id ~= sent[1][3].Id, true, "of its own")
draws(20); check(solo.allDone(), false, "the old answer does not count")
ExposedMembers.CivvisSoloOpen.done = sent[2][3].Id
solo.allDone(); draws(10); check(solo.allDone(), true, "the new one does")
CivvisQueue.orderBeat = solo.beats
check(solo.allDone(), false, "a move notes its own beat")
-- The next turn starts afresh, whatever the last one left behind.
solo = ask()
fire("CombatVisBegin"); draws(20)
check(solo.allDone(), false, "a fight whose end never comes only keeps the old limits")
ExposedMembers.CivvisSoloOpen = { seat = 3, turn = 91 }
draws(20); solo.allDone(); check(sent[#sent][3].Turn, 91, "the next turn asks for itself")
ExposedMembers.CivvisSoloOpen.done = sent[#sent][3].Id
solo.allDone(); draws(10); check(solo.allDone(), true, "and hears")

-- Between two peeks the seat glances at the game. That finds the same things a draw
-- sooner, and counts for nothing: not for a tick, not for `allDone`, not for an answer
-- put to another player.
solo = ask(); local asks = 0; solo.answer = function() asks = asks + 1 end
for _ = 1, 50 do check(draw(true), nil, "glances alone bring no tick") end
check(solo.beats, 0, "and count for nothing"); check(asks, 0, "nor are others answered")
check(solo.draws, 50, "but they are draws"); check(math.abs(solo.time - 0.5) < 1e-9, true, "and take their time")
check(solo.allDone(), false, "too young by the peeks"); check(#sent, 0, "so nothing is asked")
draws(4); draw(true); check(draw(), "tick", "the fifth peek is the tick, whatever lies between"); check(asks, 5, "five answers")
fire("GameCoreEventPlaybackComplete")
check(draw(true), "between", "shown: a glance goes on"); check(draw(true), nil, "once"); check(draws(4), nil, "nor does a peek")
check(draw(true), nil, "no tick for the glance before the fifth"); check(draw(), "tick", "the ticks keep their pace")
CivvisQueue.carriedOut = function() return true end
check(draw(true), "tick", "a glance finds the orders carried out: the next step, and it counts")
CivvisQueue.carriedOut = plain

-- The turn opens as soon as the units have their moves back, and a unit that stays short
-- holds it as long as it always did. The agent's part is run as it stands there.
local function opening(embedded)
	game(embedded)
	local file = assert(io.open(here .. "/CivvisControlAgent.lua")); local source = file:read("*a"); file:close()
	local part = assert(source:match("\n(CivvisBoard%.MOVES_RESTORED_PATIENCE = .-\nend)\n\n%-%- ★★ DOES THE HOST MAKE"))
	local units, turn, said = {}, 90, {}
	local function unit(left, max) return { left = left, GetMovesRemaining = function(self) return self.left end, GetMaxMoves = function() return max end } end
	for i = 1, 3 do units[i] = unit(0, i + 1) end
	local player = { GetUnits = function() return { Members = function() return ipairs(units) end } end }
	Game = { GetCurrentGameTurn = function() return turn end }
	CivvisBoard = {}
	setfenv(assert(loadstring(part)), setmetatable({ emit = function(kind, what) said[#said + 1] = (what.gave_up and "gave up " or kind .. " ") .. what.ticks end,
		try = function(f, other) local ok, got = pcall(f); if ok then return got end return other end,
		eachUnit = function(who, f) for _, u in who:GetUnits():Members() do f(u) end end }, { __index = _G }))()
	local it = { units = units, said = said, looks = 0, back = function() for i, u in ipairs(units) do u.left = i + 1 end end, next = function() turn = turn + 1 end }
	-- What the agent's tick does before it opens the turn.
	function it.tick() it.looks = it.looks + 1; return not CivvisBoard.movementNotYetRestored(player, turn) end
	-- Draws until the turn is open, at most `most`.
	function it.wait(most) for n = 1, most do if draw() and it.tick() then return n end end end
	return it
end
local seat = opening(true)
check(seat.tick(), false, "all units are short as the turn begins")
check(draw(), nil, "they still are"); check(draw(), nil, "and the seat is not woken")
seat.back()
check(draw(), "between", "their moves are back: the turn opens with the next draw")
check(seat.tick(), true, "at once"); check(seat.said[1], "moves_restored 1", "after one tick")
check(draw(), nil, "no more looks"); check(draw(), "tick", "and the ticks keep their pace")
seat.next(); seat.back()
check(seat.tick(), true, "a turn that begins with all moves opens by itself"); check(draws(4), nil, "without another look")
draw(); seat.next(); seat.units[2].left = 1
check(seat.tick(), false, "one unit is short"); seat.looks = 0
check(seat.wait(100), 60, "a unit that stays short holds the turn for twelve more ticks")
check(seat.looks, 12, "and not one look is counted twice"); check(seat.said[#seat.said], "gave up 13", "as ever")
seat.next(); seat.units[2].left = 1; seat.tick(); seat.next(); seat.back()
check(draws(4), nil, "a look of an earlier turn opens nothing")
seat.tick(); draw(); seat.next(); seat.units[2].left = 1; seat.tick()
seat.units[2].GetMovesRemaining = nil
check(draws(4), nil, "a unit that cannot be read leaves it to the ticks")
seat = opening(true)
seat.tick(); draws(4); seat.back()
check(draw(), "tick", "the moves come back with a tick"); check(seat.tick(), true, "which opens the turn")
check(draws(4), nil, "and nothing is left to look for")
draw(); seat.next(); for _, u in ipairs(seat.units) do u.left = 0 end; seat.tick(); seat.back()
check(draw(), "between", "the seat is woken"); check(draws(3), nil, "once, should the agent have other work first")
draws(4); seat.next(); seat.units[2].left = 1; seat.tick()
check(draw(true), nil, "still short"); seat.back(); check(draw(true), "between", "a glance opens the turn too")
seat = opening(nil)
seat.tick(); seat.back()
check(seat.wait(9), 5, "the desktop app's rivals open at their fifth peek")

-- The agent's own wish for a tick (a city that has yet to appear, say) waits for the next
-- peek, as its limits are counted in those. A glance brings a tick for what it saw itself.
do
	game(true)
	local file = assert(io.open(here .. "/CivvisControlAgent.lua")); local source = file:read("*a"); file:close()
	local part = assert(source:match("\n(CivvisQueue%.onPeekPulse = function%(.-\nend;)"))
	local ticks, landed = 0, false
	CivvisFrames = {}
	CivvisQueue.pulseTickDue = function() return false end
	CivvisQueue.ordersLanded = function() return landed end
	setfenv(assert(loadstring(part)), setmetatable({ cfg = { CivvisDecides = true }, awaiting = { turn = 90 }, finished = false, inTick = false,
		CivvisK = { considerOwed = function() end }, CivvisBoard = { hold = {} }, CivvisTiles = {}, emit = function() end,
		CivvisClock = { now = function() end, stamp = function() end },
		tick = function() ticks = ticks + 1 end }, { __index = _G }))()
	local seat = peek
	local function both(glance) seat(0.01, glance); CivvisQueue.onPeekPulse(); return ticks end
	CivvisFrames.wakeHeld = true
	check(both(true), 0, "not at a glance"); check(both(true), 0, "nor at the next"); check(both(), 1, "at the peek")
	CivvisQueue.carriedOut = function() return true end
	check(both(true), 2, "the seat saw the orders carried out"); CivvisQueue.carriedOut = plain
	check(both(true), 2, "once"); landed = true; check(both(true), 3, "an answer is taken up at a glance")
	-- And an answer there is, however soon it is asked for again. The desktop app's comes
	-- from a file, which is read every 20 ms at most.
	part = assert(source:match("\n(CivvisQueue%.ordersLanded = function%(.-\nend;)"))
	for _, embedded in ipairs({ true, false }) do
		local now, answer = 5, nil
		setfenv(assert(loadstring(part)), setmetatable({ cfg = { CivvisDecides = true, SoloEmbedded = embedded }, awaiting = { turn = 90 },
			CivvisClock = { now = function() return now end }, ordersReady = function() return answer end }, { __index = _G }))()
		CivvisQueue.peekSeconds, CivvisQueue.ordersPeekAt = function() return 0.02 end, nil
		check(CivvisQueue.ordersLanded(), false, "no answer yet")
		now, answer = 5.008, 3; check(CivvisQueue.ordersLanded(), embedded, "8 ms later it is there")
		now = 5.021; check(CivvisQueue.ordersLanded(), true, "and 21 ms later for both")
	end
end

-- The game's side: only the seat whose turn it is, and only this turn.
do
	local hooks = {}
	GameEvents = setmetatable({}, { __index = function(_, name) return { Add = function(f) hooks[name] = f end } end })
	local X = { CivvisSoloOpen = { seat = 3, turn = 90 } }
	ExposedMembers = X
	pcall(assert(loadfile(here .. "/CivvisSolo.lua")))
	local done = assert(hooks.CivvisSoloDone, "the game's side listens")
	local open = { seat = 3, turn = 90 }
	X.CivvisSoloOpen = open
	done(2, { Turn = 90, Id = 1 }); check(open.done, nil, "another seat")
	done(3, { Turn = 89, Id = 1 }); check(open.done, nil, "another turn")
	done(3, nil); check(open.done, nil, "no order")
	done(3, { Turn = 90, Id = 4 }); check(open.done, 4, "this one")
	X.CivvisSoloOpen = nil; done(3, { Turn = 90, Id = 5 })
end

-- The desktop app's rivals keep to the fifth peek.
game(nil)
CivvisQueue.waiting = true
check(CivvisSolo.allDone, nil, "the app's rivals have none of it")
draw(); fire("GameCoreEventPlaybackComplete"); check(draw(), nil, "no extra tick")
io.write("solo_playback_test: " .. checks .. " checks passed\n")
