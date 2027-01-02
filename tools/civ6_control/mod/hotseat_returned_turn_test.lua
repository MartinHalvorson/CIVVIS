-- A hotseat turn the engine hands back (CivvisControlAutoClose.lua
-- `CivvisHotseatScreen.onBuild`, CivvisHotseatCover.lua `handedBack`).
--
-- The engine gives a seat its turn back by itself when, at the turn
-- complete, a unit's walk ends short with movement left
-- (live-6p-20261128T0819Zg turn 6, net_message_debug.log: `Player 0 Unit
-- 262146 has movement remaining after completing automation.  Attempting to
-- turn active player.`, `AppRequestTurnUnready: Player 0`). The same seat's
-- turn then begins again; PlayerChange.lua built its hand-over again
-- (BuildTurnControls :121-140, `SetPause(true)` :125), the hand-over was
-- pressed a second time (`again:true`, `via:"cover"`), and Civ VI died, in all
-- three games of 2026-11-28 that had one. Checked here:
--   1. an ordinary seat change and the World Congress's second round are no
--      hand-back; the shipped hand-over is built as before;
--   2. a hand-back (end and begin of the same seat and turn, no other begin
--      between, whichever of the two turn-begin handlers runs first): the
--      shipped hand-over is NOT built, nothing pauses, the "please wait"
--      screen is closed once by the shipped Start Turn (`OnOk`), the agent is
--      told (`ExposedMembers.CivvisTurnReturned`, counting hand-backs), and
--      the cover's backstop cannot press it (no second press);
--   3. the diagnostic reactions a crash check game can ask for
--      (`HotseatReturnedTurn`): `legacy` is the old hand-over, `press` keeps
--      the pause and presses it as a first press;
--   4. outside hotseat nothing is wrapped;
--   5. the cover lifts for a person's turn handed back, with no hand-over,
--      no camera move and no backstop press; a CIVVIS seat's stays covered.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_returned_turn_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(name)
	local handle = assert(io.open(here .. "/" .. name, "r"))
	local text = handle:read("*a")
	handle:close()
	return text
end
local closer = read("CivvisControlAutoClose.lua")
local screenBlock = assert(closer:match("(CivvisHotseatScreen = { .-\n)if NAME == \"PlayerChange\" then"),
	"AutoClose defines CivvisHotseatScreen before the PlayerChange arm")

local FRAME = 1 / 60
-- The PlayerChange context: the shipped script's globals (PlayerChange.lua),
-- as far as they matter here, and this file's block on top.
local function handover(cfg)
	local h = { player = 0, turn = 6, paused = false, active = true, hidden = true,
		built = 0, oks = 0, reports = {}, handlers = { begin = {}, ["end"] = {} } }
	local env
	env = {
		cfg = cfg, RUN = "returned-test",
		tonumber = tonumber, tostring = tostring, type = type, pcall = pcall,
		ipairs = ipairs, string = string,
		report = function(kind, fields) h.reports[#h.reports + 1] = { kind = kind, fields = fields or "" } end,
		Game = { GetLocalPlayer = function() return h.player end,
		         GetCurrentGameTurn = function() return h.turn end },
		Controls = {
			PopupAlphaIn = { IsHidden = function() return h.hidden end,
			                 SetHide = function(_, hide) h.hidden = hide end },
			PlayerChangingText = { IsHidden = function() return true end, SetHide = function() end },
		},
		PlayerConfigurations = setmetatable({}, { __index = function()
			return { GetWantsPause = function() return h.paused end,
			         GetHotseatPassword = function() return "" end }
		end }),
		Players = setmetatable({}, { __index = function()
			return { IsTurnActive = function() return h.active end }
		end }),
		ExposedMembers = {},
		-- PlayerChange.lua:54-64: unpause, close, dequeue, hide the dialog.
		OnOk = function() h.oks = h.oks + 1; h.paused, h.hidden = false, true end,
		-- :121-140: pause, then the dialog shows.
		BuildTurnControls = function() h.built = h.built + 1; h.paused, h.hidden = true, false end,
		SaveLocations = { LOCAL_STORAGE = 7 },
		Network = { GetGameConfigurationSaveType = function() return 3 end, SaveGame = function() end },
		Events = {
			LocalPlayerTurnBegin = { Add = function(fn) table.insert(h.handlers.begin, fn) end },
			LocalPlayerTurnEnd = { Add = function(fn) table.insert(h.handlers["end"], fn) end },
		},
		LuaEvents = { CivvisHotseatStartTurn = { Add = function(fn) h.backstop = fn end } },
		ContextPtr = { SetUpdate = function(_, fn) h.update = fn end },
		table = table,
	}
	local chunk = assert(loadstring(screenBlock))
	setfenv(chunk, env)
	chunk()
	h.env, h.screen = env, env.CivvisHotseatScreen
	h.screen.arm()
	-- The shipped OnLocalPlayerTurnBegin (:83-91) was registered first, at the
	-- shipped Initialize; it calls the global BuildTurnControls by name.
	local shippedBegin = function() env.BuildTurnControls() end
	table.insert(h.handlers.begin, 1, shippedBegin)
	function h.finish() h.active = false; for _, fn in ipairs(h.handlers["end"]) do fn() end end
	function h.begin(player, turn, oursFirst)
		h.player, h.turn, h.active = player, turn or h.turn, true
		local order = h.handlers.begin
		if oursFirst then order = { order[2], order[1] } end
		for _, fn in ipairs(order) do fn() end
	end
	function h.kinds(kind)
		local out = {}
		for _, r in ipairs(h.reports) do if r.kind == kind then out[#out + 1] = r end end
		return out
	end
	return h
end
local function covered(extra)
	local cfg = { Hotseat = true, HotseatCover = true, HotseatHumanSeats = { 0 }, HotseatStubSeats = { 0 },
	              HotseatSeats = { 1, 2 }, HotseatAutoStart = true, HotseatFastTurns = true }
	for k, v in pairs(extra or {}) do cfg[k] = v end
	return cfg
end

-- 1. Ordinary seat changes, and the World Congress's second round. -----------
do
	local h = handover(covered())
	assert(h.screen.wrapBuild ~= nil and h.env.BuildTurnControls ~= nil)
	h.begin(0, 6); h.update(FRAME)
	assert(h.built == 1 and h.oks == 1, "the person's own turn: the hand-over built and pressed")
	h.finish(); h.begin(1, 6); h.update(FRAME)
	assert(h.built == 2 and h.oks == 2, "the next seat's: built and pressed")
	h.finish(); h.begin(2, 6); h.update(FRAME)
	h.finish(); h.begin(0, 7); h.update(FRAME)
	assert(h.built == 4 and #h.kinds("hotseat_turn_returned") == 0, "a new turn is no hand-back")
	-- selfplay-duel-20261127T0654Z turn 61: end(0), begin(1), end(1), begin(0)
	-- on the same game turn, the congress's round: every seat's hand-over again.
	h.turn = 61
	h.finish(); h.begin(1, 61); h.update(FRAME)
	h.finish(); h.begin(0, 61); h.update(FRAME)
	assert(h.built == 6 and #h.kinds("hotseat_turn_returned") == 0, "another seat began between: no hand-back")
end

-- 2. A hand-back, as live-6p-20261128T0819Zg turn 6 had it. ------------------
for _, oursFirst in ipairs({ false, true }) do
	local h = handover(covered())
	h.begin(0, 6); h.update(FRAME)
	assert(h.oks == 1 and h.built == 1)
	h.finish()
	h.begin(0, 6, oursFirst)                       -- the same seat and turn, again
	assert(h.built == 1, "the shipped hand-over is not built again (handler order flipped: "
		.. tostring(oursFirst) .. ")")
	assert(not h.paused, "nothing pauses")
	assert(h.oks == 2, "the please-wait screen is closed once, the way Start Turn closes it")
	local r = h.kinds("hotseat_turn_returned")
	assert(#r == 1 and r[1].fields:find('"player":0,"turn":6,"returned":1,"reaction":"safe","closed":true', 1, true),
		r[1] and r[1].fields)
	assert(r[1].fields:find('"pressed_before":true', 1, true) and r[1].fields:find('"person":true', 1, true))
	local told = h.env.ExposedMembers.CivvisTurnReturned
	assert(told and told.player == 0 and told.turn == 6 and told.n == 1, "the agent is told")
	for _ = 1, 300 do h.update(FRAME) end
	assert(h.oks == 2 and #h.kinds("hotseat_start_turn") == 1, "no press of the hand-back, at any time")
	-- The cover's backstop on a hand-over that stands paused anyway: refused.
	h.paused = true
	h.backstop(0, 6)
	assert(h.oks == 2, "the backstop does not press a turn handed back")
	h.paused = false
	-- Handed back a second time in the same turn: counted.
	h.finish(); h.begin(0, 6)
	assert(h.built == 1 and h.oks == 3 and h.env.ExposedMembers.CivvisTurnReturned.n == 2)
	-- The next seat is ordinary again.
	h.finish(); h.begin(1, 6); h.update(FRAME)
	assert(h.built == 2 and h.oks == 4)
	h.paused = true
	h.backstop(1, 6)
	assert(h.oks == 5, "and its backstop is as it was")
end

-- 3. The diagnostic reactions a crash check game can ask for. ----------------
do
	-- `legacy`: the hand-over as it was built, its press a retry at 2 s.
	local h = handover(covered({ HotseatReturnedTurn = "legacy" }))
	h.begin(0, 6); h.update(FRAME)
	h.finish(); h.begin(0, 6)
	assert(h.built == 2 and h.paused and h.oks == 1, "legacy: built again, paused")
	assert(h.kinds("hotseat_turn_returned")[1].fields:find('"reaction":"legacy","closed":false', 1, true))
	for _ = 1, 100 do h.update(FRAME) end
	assert(h.oks == 1, "legacy: no press before the retry's 2 s")
	h.backstop(0, 6)
	assert(h.oks == 2 and h.kinds("hotseat_start_turn")[2].fields:find('"again":true,"person":true,"via":"cover"', 1, true),
		"legacy: the backstop's second press, as in the three crashes")
	-- `press`: the pause kept, pressed on its first frame as a first press.
	local p = handover(covered({ HotseatReturnedTurn = "press" }))
	p.begin(0, 6); p.update(FRAME)
	p.finish(); p.begin(0, 6)
	assert(p.built == 2 and p.paused and p.oks == 1)
	p.update(FRAME)
	assert(p.oks == 2 and not p.paused, "press: pressed on the first frame")
	p.hidden, p.paused = false, true            -- still up: a later retry waits its 2 s
	for _ = 1, 60 do p.update(FRAME) end
	assert(p.oks == 2, "press: one first press only")
end

-- 4. Outside hotseat nothing is wrapped; the person-facing install with no
--    live harness keeps the shipped hand-over. --------------------------------
do
	local h = handover({ HotseatCover = true })
	h.begin(0, 6); h.finish(); h.begin(0, 6)
	assert(h.built == 2 and #h.kinds("hotseat_turn_returned") == 0, "no hotseat, no wrap")
	local live = false
	local m = handover(covered({ RequireHarness = true }))
	m.env.CivvisHarness = { live = function() return live end }
	m.begin(0, 6); m.finish(); m.begin(0, 6)
	assert(m.built == 2 and m.oks == 0, "no live harness: the shipped hand-over")
	live = true
	m.finish(); m.begin(0, 6)
	assert(m.built == 2 and m.oks == 1, "a live harness: not handed over again")
end
print("hand-over checks passed")

-- 4b. A CIVVIS seat's defeat screen (EndGameMenu, `CivvisSeatDefeat`): closed
--     by the shipped Next Player once its movie is over and 8 s have passed,
--     on a turn that is not a person's; never a person's defeat, never on a
--     person's turn, never after a victory, never outside hotseat. --------------
do
	local function endScreen(cfgExtra, localPlayer)
		local h = handover(covered(cfgExtra))
		h.player = localPlayer or 2
		h.nexts = 0
		h.env.OnNextPlayer = function() h.nexts = h.nexts + 1 end
		return h, h.env.CivvisSeatDefeat
	end
	local h, d = endScreen()
	d.onDefeat(1)                               -- seat 1 out, on seat 2's turn
	for _ = 1, 7 do assert(d.tick(1.0) == false) end
	assert(h.nexts == 0, "the person may read it first")
	assert(d.tick(1.0) == true and h.nexts == 1, "Next Player at 8 s")
	local r = h.kinds("hotseat_defeat_closed")[1]
	assert(r and r.fields:find('"defeated":1,"player":2,"turn":6,"closed":true', 1, true), r and r.fields)
	assert(d.tick(1.0) == false and h.nexts == 1, "once")
	-- The defeat movie first (EndGameMenu's own movie, reported as it plays).
	local m, dm = endScreen()
	dm.onDefeat(1); dm.movie = true
	for _ = 1, 20 do dm.tick(1.0) end
	assert(m.nexts == 0, "not over its movie")
	dm.movie = false
	dm.tick(1.0)
	assert(m.nexts == 1, "pressed once the movie is over")
	local c, dc = endScreen()
	dc.onDefeat(1); dc.movie = true
	for _ = 1, 40 do dc.tick(1.0) end
	assert(c.nexts == 1, "a movie that never says it ended holds it 40 s at most")
	-- Never a person's defeat, on a person's turn, after a victory, outside hotseat.
	local p, dp = endScreen()
	dp.onDefeat(0)
	for _ = 1, 30 do dp.tick(1.0) end
	assert(p.nexts == 0, "a person's defeat is theirs to read")
	local q, dq = endScreen({ HotseatStubSeats = {} }, 0)
	dq.onDefeat(1)
	for _ = 1, 30 do dq.tick(1.0) end
	assert(q.nexts == 0, "on a person's turn the screen is theirs")
	local g, dg = endScreen({}, 0)               -- the gated stand-in's turn: nobody there
	dg.onDefeat(1)
	for _ = 1, 8 do dg.tick(1.0) end
	assert(g.nexts == 1, "on the stand-in's turn it is pressed")
	local v, dv = endScreen()
	dv.onDefeat(1); dv.over = true
	for _ = 1, 30 do dv.tick(1.0) end
	assert(v.nexts == 0, "after a victory the screen is the harness's")
	local n, dn = endScreen({ Hotseat = false })
	dn.onDefeat(1)
	for _ = 1, 30 do dn.tick(1.0) end
	assert(n.nexts == 0, "not outside hotseat")
	assert(closer:find('\t\tif END_SCREENS[NAME] then\n\t\t\t-- A CIVVIS seat\'s defeat shown on a CIVVIS turn is not left standing\n'
		.. '\t\t\t-- (`CivvisSeatDefeat`); a victory stays the harness\'s.\n\t\t\tpcall(CivvisSeatDefeat.tick, realDT);', 1, true),
		"the end screen's tick asks it")
	assert(closer:find("if END_SCREENS[NAME] and cfg.Hotseat == true then CivvisSeatDefeat.arm(); end", 1, true))
end
print("defeat screen checks passed")

-- 5. The cover. ---------------------------------------------------------------
local coverText = read("CivvisHotseatCover.lua")
local function cover(cfg)
	local w = { pid = 0, turn = 6, active = { [0] = true }, paused = {}, did = {}, queued = 0, looked = 0, started = 0 }
	local env = setmetatable({}, { __index = function(_, k) return rawget(_G, k) end })
	env.CivvisControlConfig = cfg
	env.include = function() end
	env.PopupPriority = { Utmost = 100 }
	env.Game = { GetLocalPlayer = function() return w.pid end, GetCurrentGameTurn = function() return w.turn end }
	env.Players = setmetatable({}, { __index = function(_, pid)
		return { IsTurnActive = function() return w.active[pid] == true end }
	end })
	env.PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
		return { GetWantsPause = function() return w.paused[pid] == true end,
		         GetHotseatPassword = function() return "" end,
		         GetPlayerName = function() return "seat" .. pid end }
	end })
	env.UIManager = {
		QueuePopup = function() w.queued = w.queued + 1 end,
		DequeuePopup = function() w.queued = w.queued - 1 end,
		IsInPopupQueue = function() return false end,
	}
	env.UI = { GetElapsedTime = function() return 100 end,
		LookAtPlot = function() w.looked = w.looked + 1 end, SetMapZoom = function() end,
		GetMapLookAtWorldTarget = function() return 0, 0 end, GetPlotCoordFromWorld = function() return 3, 4 end,
		GetMapZoom = function() return 1 end, GetHeadSelectedUnit = function() return nil end,
		GetHeadSelectedCity = function() return nil end, GetInterfaceMode = function() return 1 end }
	env.InterfaceModeTypes = { SELECTION = 1 }
	env.Automation = { Log = function(line) w.did[#w.did + 1] = line end }
	env.Options = { GetAudioOption = function() return 100 end, SetAudioOption = function() end }
	local handlers = {}
	local function events(name)
		return { Add = function(fn) handlers[name] = fn end }
	end
	env.Events = setmetatable({}, { __index = function(_, name) return events(name) end })
	env.LuaEvents = setmetatable({}, { __index = function(_, name)
		if name == "CivvisHotseatStartTurn" then
			return setmetatable({}, { __call = function() w.started = w.started + 1 end })
		end
		return setmetatable({ Add = function(fn) handlers[name] = fn end }, { __call = function() end })
	end })
	env.ContextPtr = { SetUpdate = function(_, fn) handlers.update = fn end, SetHide = function() end,
		SetInputHandler = function() end, SetShutdown = function() end,
		LookUpControl = function() return nil end }
	env.Controls = setmetatable({}, { __index = function()
		return setmetatable({}, { __index = function() return function() end end })
	end })
	local chunk = assert(loadstring(coverText))
	setfenv(chunk, env)
	chunk()
	w.cover, w.handlers = env.CivvisHotseatCover, handlers
	return w
end
local function personCfg(extra)
	local cfg = { Hotseat = true, HotseatCover = true, HotseatHumanSeats = { 0 }, HotseatSeats = { 1, 2 },
	              HotseatAutoStart = true, RunTag = "returned-test" }
	for k, v in pairs(extra or {}) do cfg[k] = v end
	return cfg
end
local function lastCover(w)
	for i = #w.did, 1, -1 do
		if w.did[i]:find('"kind":"hotseat_cover"', 1, true) then return w.did[i] end
	end
end
do
	local w = cover(personCfg())
	-- The person's turn ends: the cover comes up.
	w.handlers.LocalPlayerTurnEnd()
	assert(w.cover.up, "up at the person's end of turn")
	-- Handed back: the same seat's turn begins again.
	w.handlers.LocalPlayerTurnBegin()
	assert(not w.cover.up and lastCover(w):find('"reason":"person_returned"', 1, true),
		"the cover lifts for their turn handed back")
	assert(w.looked == 0, "the camera is left where they had it")
	-- The please-wait screen closing (PlayerChange.lua:59) is no hand-over.
	w.handlers.PlayerChange_Close(0)
	assert(w.looked == 0 and not w.cover.up)
	-- No backstop press, whatever the pause reads.
	w.cover.up, w.paused[0] = true, true
	for _ = 1, 200 do w.handlers.update(FRAME) end
	assert(w.started == 0, "the backstop never presses a turn handed back")
	-- A CIVVIS seat's turn handed back stays covered.
	local c = cover(personCfg())
	c.pid = 1
	c.handlers.LocalPlayerTurnBegin()
	c.handlers.LocalPlayerTurnEnd()
	c.handlers.LocalPlayerTurnBegin()
	assert(c.cover.up, "a CIVVIS seat's turn handed back stays covered")
	-- An ordinary person turn: the hand-over, then the camera put back.
	local o = cover(personCfg())
	o.pid = 1
	o.handlers.LocalPlayerTurnBegin()
	o.handlers.LocalPlayerTurnEnd()
	o.pid = 0
	o.paused[0] = true
	o.handlers.LocalPlayerTurnBegin()
	assert(o.cover.up, "over the person's own hand-over")
	o.paused[0] = false
	o.handlers.PlayerChange_Close(0)
	assert(not o.cover.up and lastCover(o):find('"reason":"person_start"', 1, true))
	-- The old reaction, asked for by a crash check game: covered over the
	-- hand-over again, the backstop free to press.
	local l = cover(personCfg({ HotseatReturnedTurn = "legacy" }))
	l.handlers.LocalPlayerTurnEnd()
	l.paused[0] = true
	l.handlers.LocalPlayerTurnBegin()
	assert(l.cover.up, "legacy: up over the hand-over that came back")
	for _ = 1, 100 do l.handlers.update(FRAME) end
	assert(l.started == 1, "legacy: the backstop presses at 1.5 s")
end
print("cover checks passed")

-- 6. The seat's own end of turn (CivvisControlAgent.lua): no end in the same
--    breath as a walk, and a turn handed back has its units settled first. --
local agent = read("CivvisControlAgent.lua")
local function agentHost(cfg)
	local a = { now = 100, events = {}, units = {}, cancels = 0, holds = 0, pid = 0 }
	local env = {
		cfg = cfg, tonumber = tonumber, type = type, pcall = pcall, math = math, ipairs = ipairs,
		CivvisQueue = {}, CivvisClock = { now = function() return a.now end },
		CivvisSeat = { diag = { hold = { [1] = true } } },
		emit = function(kind, payload) payload = payload or {}; payload.kind = kind; a.events[#a.events + 1] = payload end,
		try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
		ExposedMembers = {},
		localPlayer = function() return {}, a.pid end,
		eachUnit = function(_, fn) for _, u in ipairs(a.units) do fn(u) end end,
		CMD = { UNITCOMMAND_CANCEL = "cmd:cancel" },
		ActivityTypes = { ACTIVITY_OPERATION = "operation" },
		UnitManager = {
			GetQueuedDestination = function(u) return u.queued and 1 or nil end,
			GetActivityType = function(u) return u.activity end,
			CanStartCommand = function(u) return u.queued or u.activity == "operation" end,
			RequestCommand = function(u) a.cancels = a.cancels + 1; u.cancelled = true end,
		},
		orderIdle = function(u) a.holds = a.holds + 1; u.held = true; return "UNITOPERATION_SKIP_TURN" end,
	}
	for _, pattern in ipairs({ "(CivvisQueue%.unitsSettling = function%(.-\nend;)",
	                           "(CivvisQueue%.settleReturned = function%(.-\nend;)" }) do
		local chunk = assert(loadstring(assert(agent:match(pattern), pattern)))
		setfenv(chunk, env)
		chunk()
	end
	a.env, a.q = env, env.CivvisQueue
	return a
end
do
	local a = agentHost({ Hotseat = true })
	assert(a.q.unitsSettling(6, 100) == false, "no walk yet: no hold")
	a.q.unitOrderAt = 100
	assert(a.q.unitsSettling(6, 100) == true, "an end in the same breath as a walk waits")
	assert(a.events[1].kind == "end_turn_settle_hold" and a.events[1].since_order_ms == 0)
	assert(a.q.unitsSettling(6, 100.149) == true, "for 0.15 s")
	assert(a.q.unitsSettling(6, 100.15) == false, "and no longer")
	assert(#a.events == 1, "said once a turn")
	a.q.unitOrderAt = 200
	for _ = 1, 18 do assert(a.q.unitsSettling(6, 200)) end   -- two held above
	assert(a.q.unitsSettling(6, 200) == false, "twenty holds a turn at most")
	assert(a.q.unitsSettling(7, 200) == true, "a new turn its own")
	local set = agentHost({ Hotseat = true, HotseatOrderSettleSeconds = 0.5 })
	set.q.unitOrderAt = 100
	assert(set.q.unitsSettling(3, 100.4) == true, "the config's own window")
	-- Single Player: a rival's turn ends behind a script the core runs last, so
	-- an idle core on a later draw is enough, and a busy one still holds.
	for _, name in ipairs({ "noteOrder", "ordersDone", "carriedOut" }) do
		assert(agent:match("(CivvisQueue%." .. name .. " = function%(.-\nend;)"), name)
	end
	local function solo(config)
		local s = agentHost(config)
		s.busy, s.talking, s.queued = false, false, 0
		local awaiting = { done = true }
		s.awaiting, s.env.awaiting = awaiting, awaiting
		s.env.CivvisSolo = { beats = 7, draws = 7, time = 1 }
		s.env.ExposedMembers.CivvisSoloOpen = { polling = true }
		s.env.UI = { IsGameCoreBusy = function() return s.busy end,
			IsProcessingMessages = function() return s.talking end }
		s.q.pendingCount = function() return s.queued end
		for _, name in ipairs({ "noteOrder", "ordersDone", "carriedOut" }) do
			local chunk = assert(loadstring(agent:match("(CivvisQueue%." .. name .. " = function%(.-\nend;)")))
			setfenv(chunk, s.env)
			chunk()
		end
		-- So many draws pass, of a 50 Hz display unless told otherwise.
		function s.pass(draws, dt)
			local c = s.env.CivvisSolo
			c.draws, c.time = c.draws + draws, c.time + draws * (dt or 0.02)
		end
		s.q.unitOrderAt = 100
		s.q.noteOrder()
		return s
	end
	local s = solo({ Hotseat = true, SoloSeat = true })
	assert(s.q.carriedOut() == false, "the core has not taken the orders up yet")
	assert(s.q.unitsSettling(6, 100.001) == true, "nor may the turn end in the same breath")
	s.pass(1)
	s.busy = true
	assert(s.q.carriedOut() == false and s.q.unitsSettling(6, 100.03) == true, "a busy core still holds")
	s.busy, s.talking = false, true
	assert(s.q.carriedOut() == false and s.q.unitsSettling(6, 100.03) == true, "so does one with news for us")
	s.talking, s.queued = false, 1
	assert(s.q.carriedOut() == true and s.q.early == true, "a queued order gets one early look")
	s.q.early = nil
	assert(s.q.carriedOut() == false and s.q.early == nil, "...and keeps the usual pace after it")
	s.pass(4)
	assert(s.q.carriedOut() == false, "on every later draw too")
	s.q.noteOrder()
	assert(s.q.carriedOut() == false, "a follow-up has gone out: not in its own draw")
	s.pass(1); s.busy = true
	assert(s.q.carriedOut() == false and s.q.early == nil, "nor while the core is busy with it")
	s.busy = false
	assert(s.q.carriedOut() == true and s.q.early == true, "then it brings an early look of its own")
	s.q.early, s.queued = nil, 0
	assert(s.q.carriedOut() == true, "carried out: look or end at once")
	assert(s.q.carriedOut() == false, "once an answer")
	assert(s.q.unitsSettling(6, 100.03) == false, "and the end does not wait out the 0.15 s")
	s.busy = true
	assert(s.q.unitsSettling(6, 100.03) == true, "a walk still running holds the end...")
	s.busy = false
	assert(s.q.carriedOut() == true, "...and the next idle draw asks again")
	s.awaiting.done, s.awaiting.carriedOut = false, nil
	assert(s.q.carriedOut() == false, "no answer yet: nothing to carry out")
	-- Outside a peek another one can still follow in the same draw.
	s.env.ExposedMembers.CivvisSoloOpen.polling = nil
	s.awaiting.done = true
	s.q.noteOrder()
	s.pass(1)
	assert(s.q.carriedOut() == false, "that peek may be of the same draw")
	s.pass(1)
	assert(s.q.carriedOut() == true, "the one after is not")
	s.env.UI.IsGameCoreBusy = function() error("no such question") end
	s.awaiting.carriedOut = nil
	assert(s.q.carriedOut() == false, "a core that cannot be asked counts as busy")
	-- A quick display: the next draw, but never sooner than 15 ms after the order.
	for _, case in ipairs({ { 1/60, 1 }, { 1/100, 2 }, { 1/120, 2 }, { 1/144, 3 }, { 1/20, 1 } }) do
		local q = solo({ Hotseat = true, SoloSeat = true })
		for n = 1, case[2] do
			assert(q.q.carriedOut() == false, "too soon at " .. 1 / case[1] .. " Hz, draw " .. n)
			q.pass(1, case[1])
		end
		assert(q.q.carriedOut() == true, "too late at " .. 1 / case[1] .. " Hz")
	end
	local h = solo({ Hotseat = true })
	h.pass(13)
	h.queued = 1
	assert(h.q.carriedOut() == false and h.q.early == nil, "no early look in a Hot Seat game")
	h.queued = 0
	assert(h.q.orderBeat == nil and h.q.unitsSettling(6, 100.03) == true, "a Hot Seat turn keeps its 0.15 s")
	-- Handed back: every unit with movement left is held where it stands,
	-- its running path or operation cancelled first, once per hand-back.
	local b = agentHost({ Hotseat = true })
	b.units = {
		{ id = 1, GetMovesRemaining = function() return 2 end, queued = true },
		{ id = 2, GetMovesRemaining = function() return 3 end, activity = "operation" },
		{ id = 3, GetMovesRemaining = function() return 1 end },
		{ id = 4, GetMovesRemaining = function() return 0 end, queued = true },
	}
	assert(b.q.settleReturned(6) == false, "nothing handed back: nothing to do")
	b.env.ExposedMembers.CivvisTurnReturned = { player = 0, turn = 6, n = 1 }
	assert(b.q.settleReturned(5) == false, "another turn's hand-back is not this one's")
	assert(b.env.CivvisSeat.diag.hold[1] == true, "a check game's diagnostic walk is held...")
	assert(b.q.settleReturned(6) == true, "this turn's: settled, and this request waits")
	assert(next(b.env.CivvisSeat.diag.hold) == nil, "...until its hand-back releases it")
	assert(b.cancels == 2 and b.holds == 3, "cancelled " .. b.cancels .. ", held " .. b.holds)
	assert(b.units[1].held and b.units[2].held and b.units[3].held and not b.units[4].held)
	local e = b.events[#b.events]
	assert(e.kind == "turn_returned_units" and e.moving == 3 and e.cancelled == 2 and e.held == 3 and e.returned == 1)
	assert(b.q.unitOrderAt == b.now, "and the settle hold covers the holds")
	assert(b.q.settleReturned(6) == false, "once per hand-back")
	b.env.ExposedMembers.CivvisTurnReturned = { player = 0, turn = 6, n = 2 }
	assert(b.q.settleReturned(6) == true, "a second hand-back: again")
	b.env.ExposedMembers.CivvisTurnReturned = { player = 1, turn = 6, n = 3 }
	assert(b.q.settleReturned(6) == false, "another seat's hand-back is not this seat's")
end
-- Wired into `requestEndTurn` for a hotseat game only, after its own guards.
do
	local body = assert(agent:match("(CivvisQueue%.requestEndTurn = function%(turn, parameters%).-\nend;)"))
	local wired = body:find("\t\tif diagHeld or CivvisQueue.settleReturned(turn) "
		.. "or CivvisQueue.unitsSettling(turn, now) then", 1, true)
		and body:find("\tif cfg.Hotseat == true then\n\t\tlocal diagHeld = false;", 1, true)
	assert(wired, "requestEndTurn holds a hotseat end of turn behind both")
	assert(body:find("HasSentTurnComplete", 1, true) < wired, "after the sent-turn guard")
	-- The stamp: walks only.
	assert(agent:find('if (hash == OP["UNITOPERATION_MOVE_TO"] or hash == OP["UNITOPERATION_SWAP_UNITS"])\n'
		.. '\t\t\tand CivvisQueue ~= nil and CivvisClock ~= nil then\n\t\tCivvisQueue.unitOrderAt = CivvisClock.now();', 1, true),
		"operate stamps a walk")
end
print("seat checks passed")
print("all returned-turn checks passed")
