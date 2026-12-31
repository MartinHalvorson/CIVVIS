pcall(function() include("CivvisControlMapView"); end);
-- Keep the shipped HUD (and CQUI's VFS-exported TopPanel wrapper when present)
-- and its expansion chain, then borrow its visible UI clock. Popup clocks stop
-- when hidden; the script-only agent has no clock.
-- TopPanel_Expansion2.lua:5 includes Expansion1, which includes TopPanel.
for _, script in ipairs({
	"toppanel_CQUI_expansion2", "TopPanel_Expansion2",
	"toppanel_CQUI_expansion1", "TopPanel_Expansion1",
	"toppanel_CQUI_basegame",
}) do
	if type(LateInitialize) ~= "function" then pcall(function() include(script); end); end
end
if type(LateInitialize) ~= "function" then include("TopPanel"); end

local cfg = CivvisControlConfig or {};

-- >>> CivvisHarness: the same block in CivvisControlAgent.lua,
-- CivvisControlAutoClose.lua and CivvisControlHeartbeat.lua (harness_gate_test.lua).
-- ★★ THE PERSON-FACING INSTALL DOES NOTHING WITHOUT A LIVE HARNESS.
-- `RequireHarness` is set only by `tools/civ6_hotseat.py --manual-lobby`, the
-- install a person who is not this project's operator may leave in place and
-- play every other game with. Two rules keep it stock for them:
--   * outside a hotseat game it is dormant (`dormant`): the shipped screen or
--     HUD and nothing of ours, and no agent context registers anything;
--   * in a hotseat game it acts and writes only while the harness that
--     installed it is live (`live`): a `harness` row under `HarnessRun` in the
--     orders database whose `beat` (Unix seconds, rewritten every 2 s) is at
--     most `HarnessFreshSeconds` old by SQLite's own clock. A stopped harness
--     deletes the row and a killed one goes stale; either way every seat is a
--     person's again, as Civ VI ships it.
-- Read at most every 3 s of `Automation.GetTime()`, never per tick: a
-- `DB.Query` per game-core tick starves the log flush. Unset, `live` is true,
-- `dormant` false, and nothing here runs.
CivvisHarness = { ok = false, calls = 0 };
function CivvisHarness.hotseat()
	local on = false;
	pcall(function() on = GameConfiguration.IsHotseat() == true; end);
	return on;
end
function CivvisHarness.dormant()
	return cfg.RequireHarness == true and not CivvisHarness.hotseat();
end
-- UI contexts share the connection. SQLite resolves CiVVis as civvis,
-- even though the list preserves the spelling used by the first opener.
-- A result of nil, true means the list is readable and the name is free.
function CivvisHarness.channel(path)
	local ok, rows = pcall(function() return DB.Query("PRAGMA database_list"); end);
	local listed = false;
	if ok and type(rows) == "table" then
		for _, row in ipairs(rows) do
			if type(row) ~= "table" then return false; end
			if string.lower(tostring(row.name)) == "civvis" then
				local file = string.gsub(tostring(row.file or ""), "\\", "/");
				if path:match("^%a:/") then return file:lower() == path:lower(); end
				return file == path;
			end
			if row.name == "main" then listed = true; end
		end
	end
	if not listed and CivvisHarness.unlisted == path then return true; end
	return nil, listed;
end
-- Return permission to probe the table, whether a seat is sharing the
-- connection, and whether a host without a list needs a successful read
-- to remember this attachment.
function CivvisHarness.open(path, attempt, share)
	local existing, listed = CivvisHarness.channel(path);
	if existing ~= nil then return existing, existing; end
	local ok = attempt(function() DB.Query("ATTACH DATABASE '" .. path .. "' AS civvis"); end);
	-- ATTACH can fail quietly. Check who actually has the name before
	-- reading any rows, even when another seat opened it in the meantime.
	if listed then return CivvisHarness.channel(path) == true, false; end
	-- Hosts without a list still have to supply a real row below.
	return ok or share, not ok and share, true;
end
function CivvisHarness.read()
	if not CivvisHarness.hotseat() then return false; end
	local path = string.gsub(tostring(cfg.OrdersDb or ""), "['\\]", "");
	local run = string.gsub(tostring(cfg.HarnessRun or ""), "['\\]", "");
	if path == "" or run == "" then return false; end
	local attached, _, unlisted = CivvisHarness.open(path, pcall, true);
	if not attached then return false; end
	local fresh = tonumber(cfg.HarnessFreshSeconds) or 20;
	local live = false;
	local rows = DB.Query("SELECT CAST(strftime('%s','now') AS INTEGER) - beat AS age"
			.. " FROM civvis.harness WHERE run = '" .. run .. "'");
	-- Try again on the next reading if the database did not answer.
	if type(rows) ~= "table" then return false; end
	for _, row in ipairs(rows) do
		local age = tonumber(row.age);
		if age ~= nil and unlisted then CivvisHarness.unlisted = path; end
		if age ~= nil and age >= -5 and age <= fresh then live = true; end
	end
	return live;
end
function CivvisHarness.live()
	if cfg.RequireHarness ~= true then return true; end
	local h = CivvisHarness;
	if h.checking then return h.ok; end
	local now = nil;
	pcall(function() now = Automation.GetTime(); end);
	h.calls = h.calls + 1;
	if h.at ~= nil then
		if type(now) == "number" and now >= h.at and now - h.at < 3 then return h.ok; end
		if type(now) ~= "number" and h.calls % 200 ~= 0 then return h.ok; end
	end
	local run = string.gsub(tostring(cfg.HarnessRun or ""), "['\\]", "");
	if type(now) == "number" and run ~= "" and type(ExposedMembers) == "table" then
		local cache = nil;
		pcall(function() cache = ExposedMembers.CivvisHarnessCache; end);
		if type(cache) == "table" and cache.run == run and cache.path == cfg.OrdersDb and type(cache.at) == "number"
				and now >= cache.at and now - cache.at < 3 then
			h.ok, h.at = cache.ok == true, cache.at;
			return h.ok;
		end
	end
	h.checking, h.at = true, type(now) == "number" and now or -1;
	local ok, live = pcall(h.read);
	h.ok, h.checking = ok and live == true, false;
	if type(now) == "number" and run ~= "" and type(ExposedMembers) == "table" then
		pcall(function() ExposedMembers.CivvisHarnessCache = { run = run, path = cfg.OrdersDb, at = now, ok = h.ok }; end);
	end
	return h.ok;
end
-- Whether the local player's turn is CIVVIS's: one of the installed seats (or
-- the test stub) while the harness is live. Every other turn is a person's.
function CivvisHarness.mine(pid)
	if not CivvisHarness.live() then return false; end
	for _, list in ipairs({ cfg.HotseatSeats or {}, cfg.HotseatStubSeats or {} }) do
		for _, seat in ipairs(list) do
			if tonumber(seat) == pid then return true; end
		end
	end
	return false;
end
-- <<< CivvisHarness

-- The person-facing install outside a hotseat game: the shipped HUD, as
-- included above, and nothing of ours after it.
if CivvisHarness.dormant() then return; end

-- ★ AN IN-GAME VSYNC A/B, OFF UNLESS `VSyncABTurns` IS SET. The rival-AI
-- phase is ~3 s of a 7-9 s turn, and during it the Game Core thread sits in
-- its message wait 82-91% of the time while this app's frame loop runs at the
-- 120 Hz panel's vsync (G63, `sample` at end turn). Whether frames pace that
-- phase is the question; across games the answer drowns in map and war
-- differences, so this alternates VSync in blocks of `VSyncABTurns` turns
-- (even blocks on, odd blocks off) inside ONE game, and writes the frame
-- rate each turn ran at. The switch is the shipped options screen's own
-- (Options.lua:871-874, `SetGraphicsOption("Video", "VSync", v)`, then
-- :254 `Options.ApplyGraphicsOptions()`), which changes the running engine
-- without saving; `civ6_setup.VERIFICATION_OPTIONS` pins the launch value so
-- a block's setting written back on exit cannot leak into the next game.
CivvisVSyncAB = { frames = 0, seconds = 0 };
function CivvisVSyncAB.log(kind, fields)
	-- The person-facing install writes nothing without a live harness.
	if not CivvisHarness.live() then return; end
	pcall(function()
		local line = "CIVVISJSON " .. string.format(
			'{"ctx":"heartbeat","kind":"%s","run":"%s",%s}\n',
			kind, tostring(cfg.RunTag or "unset"), fields);
		if line:find("%", 1, true) then line = line:gsub("%%", "\\u0025"); end
		Automation.Log(line);
	end);
end
function CivvisVSyncAB.frame(dt)
	CivvisVSyncAB.frames = CivvisVSyncAB.frames + 1;
	CivvisVSyncAB.seconds = CivvisVSyncAB.seconds + dt;
end
function CivvisVSyncAB.pulse(blockTurns)
	local ab = CivvisVSyncAB;
	local turn = tonumber(Game.GetCurrentGameTurn());
	if turn == nil then return; end
	if ab.turn ~= nil and turn ~= ab.turn then
		if ab.seconds > 0 then
			ab.log("frame_rate", string.format('"turn":%d,"vsync":%s,"fps":%.1f,"seconds":%.1f',
				ab.turn, tostring(ab.vsync), ab.frames / ab.seconds, ab.seconds));
		end
		ab.frames, ab.seconds = 0, 0;
	end
	ab.turn = turn;
	local want = (math.floor(turn / blockTurns) % 2 == 1) and 0 or 1;
	if want == ab.vsync then return; end
	-- Recorded before the call, so a throwing API is tried once per block,
	-- not once a second.
	ab.vsync = want;
	local applied = pcall(function()
		Options.SetGraphicsOption("Video", "VSync", want);
		Options.ApplyGraphicsOptions();
	end);
	local readBack = nil;
	pcall(function() readBack = Options.GetGraphicsOption("Video", "VSync"); end);
	ab.log("vsync_ab", string.format('"turn":%d,"vsync":%d,"applied":%s,"read_back":%s',
		turn, want, tostring(applied), tostring(tonumber(readBack) or "null")));
end

-- ★ REAL SECONDS. The engine's debug `timescale` speeds this context's frame
-- deltas up with the UI clock, and every pulse the agent counts (the stall
-- probe's 8 ticks among them) is paced from here. So each delta is divided by
-- the scale the agent shares in `ExposedMembers.CivvisTimeScale` (1 when it
-- is missing or nonsense), and this context says what it read
-- (`CivvisClockAck`) and how its frame deltas compare with the UI clock over
-- 10 s windows (`CivvisFrameClock`); the agent reverts the timescale if
-- either disagrees (`CivvisQueue.checkTimescaleClock`).
-- ⚠ Only CONSECUTIVE frames are compared: a frame counts when the UI clock
-- moved 0 < dui <= 0.5 s since this context's previous frame. A leader screen
-- hides TopPanel and stops this SetUpdate while the UI clock runs on (G98
-- 04:12:15-20, a first meeting), and a long hitch caps its frame delta; both
-- read as missing frame time (G98: 0.48, the very signature of unscaled
-- deltas) though nothing is wrong. Deltas the timescale does not scale still
-- read ~0.5 in every ordinary frame.
CivvisFrameClock = { raw = 0, ui = 0, scale = 1 };
function CivvisFrameClock.scaleNow()
	local s = nil;
	pcall(function() s = tonumber(ExposedMembers.CivvisTimeScale); end);
	if s == nil or s ~= s or s < 1 or s > 8 then return 1; end
	return s;
end
function CivvisFrameClock.frame(raw)
	local fc = CivvisFrameClock;
	local scale = fc.scaleNow();
	local ui = nil;
	pcall(function() ui = UI.GetElapsedTime(); end);
	if type(ui) ~= "number" then return raw / scale; end
	if scale ~= fc.scale then
		fc.scale, fc.raw, fc.ui = scale, 0, 0;
	elseif type(fc.last) == "number" and ui - fc.last > 0 and ui - fc.last <= 0.5 then
		fc.raw = fc.raw + raw;
		fc.ui = fc.ui + (ui - fc.last);
		if fc.ui >= 10 then
			local ratio = math.floor(fc.raw / fc.ui * 100 + 0.5) / 100;
			pcall(function()
				ExposedMembers.CivvisFrameClock = { scale = scale, ratio = ratio, at = ui };
			end);
			fc.raw, fc.ui = 0, 0;
		end
	end
	fc.last = ui;
	pcall(function()
		local ack = ExposedMembers.CivvisClockAck;
		ack.scale.Heartbeat = scale;
		ack.at.Heartbeat = ui;
	end);
	return raw / scale;
end

-- ★★ HOTSEAT `--fast-animations`: NO FRAME OF A PERSON'S TURN AT ANY SCALE BUT 1.
-- `HotseatFastAnimations` runs CIVVIS seats' covered turns at the console's
-- `timescale N` (CivvisControlAgent.lua, `CivvisClock.fastWant` and its
-- resets). This HUD draws every frame of a person's turn (a person's seat:
-- `HotseatHumanSeats`, and the test stub's, `HotseatStubSeats`, which stands
-- in for them), so it is the last guard, and two readings are its own:
--   * the scale the table shares reads anything but 1 on such a frame: every
--     agent context is asked to put it back (`CivvisFastAnimations("reset")`,
--     the first one commands it), and, if it still does not read 1, this
--     context's own console where it has one. Once per turn it says so
--     (`fast_animations_guard`, `why` `scale`);
--   * the UI clock against the wall clock (`Automation.GetTime`, whole
--     seconds, which no timescale moves) over every `WINDOW` seconds of the
--     person's turn: more than `RATIO` times faster means the engine still
--     runs scaled whatever the table says, so `timescale 1` is commanded again
--     (`force`) and the feature stands down for the rest of the game
--     (`why` `clock`).
-- A reset that does not take stands the feature down the same way. Without
-- the key, outside hotseat, and on every CIVVIS seat's frame, nothing here runs.
CivvisFastGuard = { WINDOW = 10, RATIO = 1.5, frames = 0 };
function CivvisFastGuard.want()
	if cfg.Hotseat ~= true or cfg.HotseatCover ~= true then return false; end
	local want = tonumber(cfg.HotseatFastAnimations);
	return want ~= nil and want == want and want > 1;
end
function CivvisFastGuard.person(pid)
	for _, list in ipairs({ cfg.HotseatHumanSeats or {}, cfg.HotseatStubSeats or {} }) do
		for _, seat in ipairs(list) do
			if tonumber(seat) == pid then return true; end
		end
	end
	return false;
end
-- The shared scale; never set reads 1, anything not a number reads -1.
function CivvisFastGuard.shared()
	local s = nil;
	pcall(function() s = ExposedMembers.CivvisTimeScale; end);
	if s == nil then return 1; end
	return tonumber(s) or -1;
end
-- Back to 1. Returns whether the table reads 1 now, and who put it there.
function CivvisFastGuard.reset(why, op)
	local g = CivvisFastGuard;
	pcall(function() LuaEvents.CivvisFastAnimations(op or "reset", why); end);
	if op ~= "force" and g.shared() == 1 then return true, "agents"; end
	local ran = pcall(function() AutoProfiler.RunCommand("timescale 1"); end);
	if ran then
		pcall(function() ExposedMembers.CivvisTimeScale = 1; end);
		pcall(function() LuaEvents.CivvisFastAnimations("follow", why); end);
		return true, "heartbeat";
	end
	return g.shared() == 1, g.shared() == 1 and "agents" or "none";
end
function CivvisFastGuard.standDown(why)
	pcall(function()
		local st = ExposedMembers.CivvisFastAnim;
		if type(st) ~= "table" then
			st = { on = false };
			ExposedMembers.CivvisFastAnim = st;
		end
		st.off = st.off or why;
	end);
end
function CivvisFastGuard.say(why, pid, turn, fields)
	local f = CivvisSeatWatch.field;
	local parts = { string.format('"why":"%s","player":%s,"turn":%s', why, f(pid), f(turn)) };
	for _, pair in ipairs(fields) do
		parts[#parts + 1] = string.format('"%s":%s', pair[1], f(pair[2]));
	end
	CivvisVSyncAB.log("fast_animations_guard", table.concat(parts, ","));
end
function CivvisFastGuard.frame()
	local g = CivvisFastGuard;
	if not g.want() then return; end
	local pid, turn = -1, -1;
	pcall(function() pid = Game.GetLocalPlayer(); end);
	if not g.person(pid) then
		g.window = nil;
		return;
	end
	pcall(function() turn = Game.GetCurrentGameTurn(); end);
	local key = tostring(pid) .. ":" .. tostring(turn);
	local ui, wall = nil, nil;
	pcall(function() ui = UI.GetElapsedTime(); end);
	pcall(function() wall = Automation.GetTime(); end);
	local scale = g.shared();
	if scale ~= 1 then
		g.frames = g.frames + 1;
		local ok, by = g.reset("guard");
		if not ok then g.standDown("guard_reset_failed"); end
		if g.said ~= key then
			g.said = key;
			g.say("scale", pid, turn, { { "scale", scale }, { "reset", ok }, { "by", by },
				{ "frames", g.frames }, { "ui", ui } });
		end
		g.window = nil;
		return;
	end
	if type(ui) ~= "number" or type(wall) ~= "number" then return; end
	local w = g.window;
	if w == nil or w.key ~= key or ui < w.ui or wall < w.wall then
		g.window = { key = key, ui = ui, wall = wall };
		return;
	end
	local elapsed = wall - w.wall;
	if elapsed < g.WINDOW then return; end
	local ratio = (ui - w.ui) / elapsed;
	g.window = { key = key, ui = ui, wall = wall };
	if ratio <= g.RATIO then return; end
	local ok, by = g.reset("guard_clock", "force");
	g.standDown("clock_fast");
	g.say("clock", pid, turn, { { "ratio", math.floor(ratio * 100 + 0.5) / 100 },
		{ "wall_seconds", elapsed }, { "reset", ok }, { "by", by }, { "ui", ui } });
end

-- RECORD-ONLY: how long this frame loop stops. G115 (civvis-20261005T091120Z)
-- went silent 18 times for 2.5-5.4 s, 13 of them inside our own turn. At t20
-- a strike's 30 grace ticks then landed in the same instant as the next board,
-- so the UI thread had stopped, not the relay; the same hosts' screen
-- captures stall for exactly 5 s while systemstatusd spins. The engine caps a
-- long frame's `dt`, so the wall clock decides: two or more whole seconds of
-- `Automation.GetTime()` between consecutive frames is a stop of over a
-- second. `ui` is the UI clock's jump across it and `dt` the frame's own
-- delta, so a hidden TopPanel (a leader screen stops this SetUpdate while the
-- UI clock runs on) reads apart from a frozen loop.
CivvisUiGap = {};
function CivvisUiGap.frame(dt, uiBefore)
	local wall = nil;
	pcall(function() wall = Automation.GetTime(); end);
	if type(wall) ~= "number" then return; end
	local g = CivvisUiGap;
	if type(g.wall) == "number" and wall - g.wall >= 2 then
		local ui = CivvisFrameClock.last;
		local turn = nil;
		pcall(function() turn = tonumber(Game.GetCurrentGameTurn()); end);
		CivvisVSyncAB.log("ui_gap", string.format('"wall":%.0f,"ui":%.2f,"dt":%.3f,"turn":%d',
			wall - g.wall,
			(type(ui) == "number" and type(uiBefore) == "number") and (ui - uiBefore) or -1,
			tonumber(dt) or -1, turn or -1));
	end
	g.wall = wall;
end

-- ★★★ A CIVVIS HOTSEAT SEAT WHOSE TURN IS UP AND NOTHING IS PLAYING IT.
--
-- Tournament 6, 2026-11-21, twice in two games: the map on a CIVVIS seat's
-- turn, NEXT TURN lit, and the seat's controller silent -- 12 minutes at
-- civvis-t6-20261121T131243Z t61 (the World Congress phase gives a seat a
-- second turn inside the same game turn, which the controller had already
-- booked as played; its own record said `ai_phase_stall`, `active_players:
-- [1]`, on its own seat) and 7 minutes at civvis-t6-20261121T135836Z t180
-- (the first turn after a save was loaded: a forced end turn, 84
-- `turn_retry_settled`, then not one record). The outside harness can only
-- click NEXT TURN with Civ VI in front and nobody at the Mac, so both tables
-- sat until a watchdog killed them or somebody looked.
--
-- The controller cannot see this from inside: every one of its entry points
-- goes through `CivvisSeat.gate`, which is shut while the hand-over's pause
-- stands (`PlayerConfigurations[pid]:GetWantsPause()`, set by the shipped
-- Base/Assets/UI/Popups/PlayerChange.lua:229 `SetWantsPause(bNewPause)` and
-- released only by its Start Turn, :54 `OnOk` -> :57 `SetPause(false)`), and
-- a game waiting on input publishes no game-core events to tick it. Hotseat
-- hides the pause banner too (Panels/PausePanel.lua:77), so a pause left
-- standing with no hand-over on screen looks exactly like a game waiting for
-- NEXT TURN.
--
-- So the HUD watches the seat instead, from the two clocks that kept running
-- through both stalls: this context's frame update, and the shipped clock
-- label's own two-second timer (TopPanel.lua:516
-- `Controls.TimeCallback:RegisterEndCallback( OnRefreshTimeTick )`, which was
-- still repainting the time through the t180 stall). The seat's controller
-- stamps `ExposedMembers.CivvisSeatBeat[seat]` on every pass
-- (`CivvisSeat.beat`); while the seat's turn is active and that stamp does
-- not move:
--
--   * the hand-over's pause standing WITHOUT its Start Turn dialog on screen
--     for `SeatPauseGraceSeconds` (6) is released the way the dialog itself
--     would (`SetWantsPause(false)` and `Network.BroadcastPlayerInfo()`,
--     PlayerChange.lua:229-230) -> `hotseat_pause_released`;
--   * `SeatQuietSeconds` (45) of a quiet controller is reported with what
--     the engine says about the turn (`seat_quiet`: paused, turn complete
--     sent, the first end-turn blocker, whether the hand-over is up), and
--     the turn is ended with the shipped SHIFT+ENTER request
--     (ActionPanel.lua:1099 `UI.RequestAction(ActionTypes.ACTION_ENDTURN,
--     { REASON = "UserForced" } )`) -> `seat_quiet_end_turn`. Today's 4,000
--     seat turns took 5-8 s each; a seat idle 45 s on its own active turn is
--     not thinking.
--
-- ★★ A TURN CAN STAND WITH ITS CONTROLLER STILL BEATING. A controller that has
-- spent its forfeit ladder keeps ticking on the HUD's pulse (CIVVIS seats:
-- `controller_wake`; the test stub: `CivvisSeat.standInPulse`), so its stamp
-- moves every second and the quiet rule above never fires, and neither does
-- the cover's own stand-aside (`yield_quiet` reads the same stamp). And the
-- check games' stand-in wedged on its turn three times in a row
-- (smoke-6p-20261128T0244Zb t2 for ten minutes, manual-live-1 and
-- manual-cover-1 t5) without one seat-watch record. So the watch also counts
-- how long the seat's turn has stood, beat or no beat:
--
--   * a test stub's turn (`HotseatStubSeats`; its turns take half a second and
--     its stand-in steps in after 4) standing `StubTurnSeconds` (30), and
--   * any watched seat's turn standing `SeatLongTurnSeconds` (180: 600 CIVVIS
--     seat turns on this Mac took 0.5-36 s, and the cover stands aside after
--     180 s with no seat active)
-- are reported as `seat_stuck` (`why`: `stub_turn` or `long_turn`, with the
-- same fields as `seat_quiet` and the first unit still waiting for orders)
-- and ended the same way, on the same budget (`seat_stuck_end_turn`).
--   * A watched seat that is the local player while its turn is NOT active for
--     `SeatBetweenSeconds` (60) is reported once a minute (`seat_between`:
--     turn complete sent, core busy, processing, the event locks a screen
--     holds) and left to the engine, which nothing in the shipped game can end.
--
-- Only seconds this watch itself saw pass are counted (at most 3 a reading),
-- so a leader screen that hides the HUD for a minute is not a quiet minute.
-- A person's seat (`HotseatHumanSeats`, unless a test stub plays it), a game held by the operator
-- (`CivvisOperatorHold`), a finished game and every single-player run are
-- left alone: the watch arms only when `cfg.Hotseat` is set.
CivvisSeatWatch = { quiet = 0, forces = 0, over = false };
function CivvisSeatWatch.now()
	local t = nil;
	pcall(function() t = Automation.GetTime(); end);
	if type(t) ~= "number" then pcall(function() t = os.time(); end); end
	if type(t) ~= "number" or t ~= t then return nil; end
	return t;
end
function CivvisSeatWatch.listed(list, pid)
	if type(list) ~= "table" then return false; end
	for _, seat in ipairs(list) do
		if tonumber(seat) == pid then return true; end
	end
	return false;
end
-- The seats this watches: every CIVVIS seat, and a test stub's
-- (`HotseatStubSeats`, only ever listed by `civ6_hotseat.py --auto-human`)
-- even where `--auto-human gated` also lists it as the person's, because no
-- person is there to end its turn (run cover-live-6, 2026-11-27: the stub
-- went quiet on turn 1 and nothing ended it). A real person's seat, listed
-- human and played by no stub, is never watched.
function CivvisSeatWatch.watched(pid)
	local w = CivvisSeatWatch;
	if w.listed(cfg.HotseatStubSeats, pid) then return true; end
	return w.listed(cfg.HotseatSeats, pid) and not w.listed(cfg.HotseatHumanSeats, pid);
end
function CivvisSeatWatch.reset()
	local w = CivvisSeatWatch;
	w.key, w.prev, w.lastBeat, w.pausedFor = nil, nil, nil, nil;
	w.congressWait = nil;
	w.quiet, w.age, w.forces, w.reported, w.forced = 0, 0, 0, nil, nil;
end
-- What the engine says about the seat's turn; every read guarded, a failed
-- one left nil (and written as null).
function CivvisSeatWatch.read(pid)
	local s = { player = pid };
	pcall(function() s.turn = Game.GetCurrentGameTurn(); end);
	pcall(function() s.active = Players[pid]:IsTurnActive() == true; end);
	pcall(function() s.paused = PlayerConfigurations[pid]:GetWantsPause() == true; end);
	pcall(function() s.sent = UI.HasSentTurnComplete() == true; end);
	pcall(function() s.can_end = UI.CanEndTurn() == true; end);
	pcall(function() s.busy = UI.IsGameCoreBusy() == true; end);
	pcall(function() s.processing = UI.IsProcessingMessages() == true; end);
	-- The game's own pause, which a seat's Start Turn lifts a message after it
	-- releases the seat's (`paused`); a turn complete sent between is dropped.
	pcall(function() s.game_paused = GameConfiguration.IsPaused() == true; end);
	-- The event locks the AutoClose contexts' screens hold (their ledger).
	pcall(function() s.locks = tonumber(ExposedMembers.CivvisEventLocks.count); end);
	pcall(function()
		s.handover_hidden = ContextPtr:LookUpControl("/InGame/PlayerChange"):IsHidden() == true;
	end);
	pcall(function()
		s.dialog_hidden = ContextPtr:LookUpControl("/InGame/PlayerChange/PopupAlphaIn"):IsHidden() == true;
	end);
	pcall(function()
		s.end_game = ContextPtr:LookUpControl("/InGame/EndGameMenu"):IsHidden() == false;
	end);
	pcall(function() s.held = ExposedMembers.CivvisOperatorHold == true; end);
	return s;
end
-- What a report adds: the first unit the engine still waits on for orders, and
-- the first thing that keeps the turn from ending.
--
-- ⚠ NEVER ON EVERY BEAT. Both walk a list of the game core's from the interface's
-- thread. Civ VI died in that walk while the core changed the list (SIGSEGV at 0x10
-- in `GetFirstEndTurnBlocking`, called from `beat`, which no pcall catches:
-- rhai5-match-20261217T191328Z t149, one second into carrying out a seat's orders).
-- The watch asked every second of every CIVVIS turn, about 270,000 times in 32
-- matches, for the three reports it wrote in them.
function CivvisSeatWatch.detail(s)
	if s.busy == true then return; end
	pcall(function()
		local unit = Players[s.player]:GetUnits():GetFirstReadyUnit();
		if unit ~= nil then s.ready = tostring(GameInfo.Units[unit:GetUnitType()].UnitType); end
	end);
	pcall(function()
		local blocker = NotificationManager.GetFirstEndTurnBlocking(s.player);
		if blocker ~= nil and blocker ~= EndTurnBlockingTypes.NO_ENDTURN_BLOCKING then
			s.blocker = tostring(blocker);
			for name, value in pairs(EndTurnBlockingTypes) do
				if value == blocker then s.blocker = tostring(name); end
			end
		end
	end);
end
function CivvisSeatWatch.field(value)
	if type(value) == "boolean" then return tostring(value); end
	if type(value) == "number" and value == value then return string.format("%.14g", value); end
	if type(value) == "string" then
		return '"' .. value:gsub('[%z\1-\31"\\]', "_") .. '"';
	end
	return "null";
end
function CivvisSeatWatch.report(kind, s, extra)
	CivvisSeatWatch.detail(s);
	-- `t` first: it dates the record, and keeps the event bridge from taking
	-- a later turn's identical report for one it has already copied.
	local parts = { string.format('"t":%s', CivvisSeatWatch.field(CivvisSeatWatch.now())) };
	for _, key in ipairs({ "turn", "player", "active", "paused", "game_paused", "sent", "can_end",
			"busy", "processing", "blocker", "ready", "locks", "handover_hidden", "dialog_hidden" }) do
		parts[#parts + 1] = string.format('"%s":%s', key, CivvisSeatWatch.field(s[key]));
	end
	for _, pair in ipairs(extra or {}) do
		parts[#parts + 1] = string.format('"%s":%s', pair[1], CivvisSeatWatch.field(pair[2]));
	end
	CivvisVSyncAB.log(kind, table.concat(parts, ","));
	-- The game writes its latest Automation.Log record only when the next one
	-- is logged, and a stalled game logs nothing else: this delivers it.
	CivvisVSyncAB.log("seat_watch_flush", string.format('"turn":%s', CivvisSeatWatch.field(s.turn)));
end
-- In a special session with no choices the stock popup submits and ends
-- the turn immediately (WorldCongressPopup.lua, SetPhase). The completion
-- can arrive before PlayerChange's unpause. In Series 5 Game 10 on turn
-- 143 the host ignored it and Next Turn stayed enabled for 307 seconds.
-- Give a filmed free-for-all seat one ordinary Next Turn retry after the
-- game has continuously allowed it for 12 seconds. Never submit a ballot.
function CivvisSeatWatch.retryCongress(s, beat, dt)
	local w = CivvisSeatWatch;
	if cfg.HotseatFreeForAll ~= true or cfg.HotseatWatch ~= true then return; end
	local eligible = s.sent == true and s.can_end == true and type(beat) == "number"
		and type(s.turn) == "number" and w.forces == 0
		and s.paused == false and s.game_paused == false and s.end_game == false and s.held == false
		and s.busy == false and s.processing == false
		and (s.locks == nil or s.locks == 0)
		and (s.handover_hidden == true or s.dialog_hidden == true)
		and not w.listed(cfg.HotseatStubSeats, s.player)
		and not (w.congressRetried and w.congressRetried[s.player] == s.turn);
	if eligible then
		local ok, special = pcall(function()
			local segment = Game.GetCurrentTurnSegment();
			return type(segment) == "number" and segment == DB.MakeHash("TURNSEG_WORLDCONGRESS_2");
		end);
		eligible = ok and special;
	end
	if not eligible then w.congressWait = nil; return; end
	w.congressWait = w.congressWait and w.congressWait + dt or 0;
	if w.congressWait < 12 then return; end
	w.congressRetried = w.congressRetried or {};
	w.congressRetried[s.player] = s.turn;
	local asked = pcall(function() UI.RequestAction(ActionTypes.ACTION_ENDTURN); end);
	CivvisVSyncAB.log("congress_end_retry", string.format(
		'"player":%d,"turn":%d,"seconds":%d,"asked":%s', s.player, s.turn, w.congressWait, tostring(asked)));
	return true;
end
function CivvisSeatWatch.beat(source)
	local w = CivvisSeatWatch;
	if w.over then return; end
	local now = w.now();
	if now == nil or w.checked == now then return; end
	w.checked = now;
	local pid = -1;
	pcall(function() pid = Game.GetLocalPlayer(); end);
	if type(pid) ~= "number" or pid < 0 or not w.watched(pid)
			or (cfg.RequireHarness == true and not CivvisHarness.mine(pid)) then
		w.reset();
		w.waiting = nil;
		return;
	end
	local s = w.read(pid);
	if s.active ~= true or s.end_game == true or s.held == true then
		w.reset();
		if s.active == false and s.end_game ~= true and s.held ~= true then
			w.between(pid, s, now, source);
		else
			w.waiting = nil;
		end
		return;
	end
	w.waiting = nil;
	local key = pid .. ":" .. tostring(s.turn);
	if w.key ~= key then
		w.reset();
		w.key = key;
	end
	-- Seconds this watch saw pass since its last reading, never a gap it slept through.
	local dt = (type(w.prev) == "number" and now > w.prev) and math.min(now - w.prev, 3) or 0;
	w.prev = now;
	if s.paused == true then
		w.congressWait = nil;
		-- The Start Turn dialog is up: the hand-over owns the pause and
		-- CivvisControlAutoClose presses it (0.3 s, then every 2 s). A screen
		-- that could not be read is taken as up: the pause is released only
		-- when the hand-over, or its dialog, is known to be hidden.
		if not (s.handover_hidden == true or s.dialog_hidden == true) then
			w.pausedFor, w.quiet = nil, 0;
			return;
		end
		w.pausedFor = (w.pausedFor or 0) + dt;
		w.quiet = 0;
		if w.pausedFor >= (tonumber(cfg.SeatPauseGraceSeconds) or 6) then
			local waited = w.pausedFor;
			w.pausedFor = nil;
			local released = pcall(function()
				PlayerConfigurations[pid]:SetWantsPause(false);
				Network.BroadcastPlayerInfo();
			end);
			local still = nil;
			pcall(function() still = PlayerConfigurations[pid]:GetWantsPause() == true; end);
			w.report("hotseat_pause_released", s, {
				{ "waited", waited }, { "released", released }, { "still_paused", still },
				{ "source", source } });
		end
		return;
	end
	w.pausedFor = nil;
	-- How long this turn has stood (its hand-over's pause not counted).
	w.age = w.age + dt;
	local beat = nil;
	pcall(function() beat = ExposedMembers.CivvisSeatBeat[pid]; end);
	if w.retryCongress(s, beat, dt) then return; end
	if beat ~= w.lastBeat then
		w.lastBeat, w.quiet = beat, 0;
	else
		w.quiet = w.quiet + dt;
	end
	local aged = nil;
	if w.listed(cfg.HotseatStubSeats, pid) and w.age >= (tonumber(cfg.StubTurnSeconds) or 30) then
		aged = "stub_turn";
	elseif w.age >= (tonumber(cfg.SeatLongTurnSeconds) or 180) then
		aged = "long_turn";
	end
	local why = w.quiet >= (tonumber(cfg.SeatQuietSeconds) or 45) and "quiet" or aged;
	if why == nil then return; end
	local kind = why == "quiet" and "seat_quiet" or "seat_stuck";
	-- ★ A SENT TURN THAT STANDS WAS DROPPED. A turn complete sent while the
	-- game is still paused is ignored by the engine (live-6p-20261128T0405Z t3,
	-- net_message_debug.log: `PlayerTurnComplete ignored due to game paused.`)
	-- and `UI.HasSentTurnComplete()` keeps answering true. So once a turn has
	-- stood its age limit, sent or not, it is asked again with SHIFT+ENTER's
	-- request, which goes past that flag. Within the quiet rule alone a sent
	-- turn is still the engine's to finish.
	-- ★★ NEVER AN UNREADY. #6007 unreadied a sent turn first where the game
	-- allowed (ActionPanel.lua:535-537 `UI.RequestAction(ActionTypes.ACTION_UNREADYTURN)`).
	-- An unready of a turn complete the engine did take hands the turn back,
	-- and in hotseat a turn handed back begins again: three games crashed right
	-- after one on 2026-11-28 (CivvisControlAgent.lua `CivvisQueue.unitsSettling`).
	local forceNow = type(beat) == "number" and (s.sent ~= true or aged ~= nil)
		and w.forces < (tonumber(cfg.SeatQuietMaxForces) or 6)
		and (w.forced == nil or now - w.forced >= (tonumber(cfg.SeatQuietForceEvery) or 20));
	if w.reported == nil or now - w.reported >= 60 then
		w.reported = now;
		w.report(kind, s, {
			{ "why", why }, { "quiet", w.quiet }, { "age", w.age },
			{ "controller_ran", type(beat) == "number" },
			{ "forces", w.forces }, { "source", source } });
	end
	-- A seat no controller ever ran on has nothing of ours to end, and a turn
	-- already sent complete is the engine's to finish.
	if not forceNow then return; end
	w.forced, w.forces = now, w.forces + 1;
	local asked = pcall(function()
		UI.RequestAction(ActionTypes.ACTION_ENDTURN, { REASON = "UserForced" });
	end);
	w.report(kind .. "_end_turn", s, {
		{ "why", why }, { "quiet", w.quiet }, { "age", w.age }, { "asked", asked },
		{ "how", s.sent == true and "resent" or "end_turn" },
		{ "forces", w.forces }, { "source", source } });
end
-- A watched seat that is the local player with its turn not active: between
-- its end of turn and the next seat's start, normally a moment. Reported, not
-- acted on: no shipped request ends a turn that is not active.
function CivvisSeatWatch.between(pid, s, now, source)
	local w = CivvisSeatWatch;
	local key = pid .. ":" .. tostring(s.turn);
	local idle = w.waiting;
	if idle == nil or idle.key ~= key then
		idle = { key = key, seconds = 0 };
		w.waiting = idle;
	end
	local dt = (type(idle.prev) == "number" and now > idle.prev) and math.min(now - idle.prev, 3) or 0;
	idle.prev = now;
	idle.seconds = idle.seconds + dt;
	if idle.seconds < (tonumber(cfg.SeatBetweenSeconds) or 60) then return; end
	if idle.said ~= nil and now - idle.said < 60 then return; end
	idle.said = now;
	w.report("seat_between", s, { { "between", idle.seconds }, { "source", source } });
end
function CivvisSeatWatch.arm()
	-- The shipped clock label's timer, kept: LateInitialize registers whatever
	-- `OnRefreshTimeTick` names when the context initializes, after this file.
	local stockTick = OnRefreshTimeTick;
	if type(stockTick) == "function" then
		OnRefreshTimeTick = function(...)
			pcall(CivvisSeatWatch.beat, "clock");
			return stockTick(...);
		end;
	end
	pcall(function()
		Events.TeamVictory.Add(function() CivvisSeatWatch.over = true; end);
	end);
	-- "Just One More Turn" (EndGameMenu.lua:349-351 `OnBack` raises
	-- `LuaEvents.EndGameMenu_OneMoreTurn()`) plays the game on, so the watch
	-- watches again: before 2026-11-28 it stood down for the rest of the game.
	pcall(function()
		LuaEvents.EndGameMenu_OneMoreTurn.Add(function() CivvisSeatWatch.over = false; end);
	end);
	CivvisVSyncAB.log("seat_watch_armed", string.format('"clock":%s,"quiet_seconds":%s',
		tostring(type(stockTick) == "function"),
		CivvisSeatWatch.field(tonumber(cfg.SeatQuietSeconds) or 45)));
end
-- ★ THE LOBBY THE PERSON MADE, READ BACK ONCE A GAME (`RequireHarness` only).
-- `tools/civ6_hotseat.py --manual-lobby` leaves the Hot Seat setup to the
-- person and learns what the game is from this record: each participating
-- full civ (StagingRoom.lua:1122, `GetCivilizationLevelTypeID() ==
-- CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV`), whether its slot is a
-- person's (`SlotStatus.SS_TAKEN`, :1397) or Civ VI's AI (`SS_COMPUTER`,
-- :880), its own difficulty (hotseat difficulty is per player:
-- InGameTopOptionsMenu.lua:437-438, `GetHandicapTypeID()` into
-- `GameInfo.Difficulties`), and the map, size and speed (:442). Written on the
-- first HUD pulse of a started game while the harness is live, then a second
-- line so the game writes the first one out at once.
CivvisLobby = { sent = false };
function CivvisLobby.typeOf(rows, hash, column)
	local name = nil;
	pcall(function()
		local row = rows[hash];
		if row ~= nil then name = row[column]; end
	end);
	return name;
end
function CivvisLobby.player(id)
	local f = CivvisSeatWatch.field;
	local pc = PlayerConfigurations[id];
	if pc == nil then return nil; end
	local full = false;
	pcall(function()
		full = pc:GetCivilizationLevelTypeID() == CivilizationLevelTypes.CIVILIZATION_LEVEL_FULL_CIV;
	end);
	if not full then return nil; end
	local slot = "other";
	pcall(function()
		local status = pc:GetSlotStatus();
		if status == SlotStatus.SS_TAKEN then slot = "human";
		elseif status == SlotStatus.SS_COMPUTER then slot = "computer"; end
	end);
	if slot == "other" then return nil; end
	local human, alive, name, civ, leader, handicap = nil, nil, nil, nil, nil, nil;
	pcall(function() human = pc:IsHuman() == true; end);
	pcall(function() alive = Players[id]:IsAlive() == true; end);
	pcall(function() name = pc:GetPlayerName(); end);
	pcall(function() civ = pc:GetCivilizationTypeName(); end);
	pcall(function() leader = pc:GetLeaderTypeName(); end);
	pcall(function() handicap = pc:GetHandicapTypeID(); end);
	return string.format(
		'{"id":%s,"slot":%s,"human":%s,"alive":%s,"name":%s,"civ":%s,"leader":%s,"difficulty":%s}',
		f(id), f(slot), f(human), f(alive), f(name), f(civ), f(leader),
		f(CivvisLobby.typeOf(GameInfo.Difficulties, handicap, "DifficultyType")));
end
function CivvisLobby.players()
	local ids = nil;
	pcall(function() ids = GameConfiguration.GetParticipatingPlayerIDs(); end);
	if type(ids) ~= "table" or #ids == 0 then
		ids = {};
		for id = 0, 63 do ids[#ids + 1] = id; end
	end
	local out = {};
	for _, id in ipairs(ids) do
		local row = nil;
		pcall(function() row = CivvisLobby.player(id); end);
		if row ~= nil then out[#out + 1] = row; end
	end
	return out;
end
function CivvisLobby.pulse()
	if CivvisLobby.sent or cfg.RequireHarness ~= true or not CivvisHarness.live() then return; end
	local turn = nil;
	pcall(function() turn = tonumber(Game.GetCurrentGameTurn()); end);
	if turn == nil or turn < 1 then return; end
	CivvisLobby.sent = true;
	local f = CivvisSeatWatch.field;
	local pid, script, size, speed, ruleset, maxTurns = nil, nil, nil, nil, nil, nil;
	local start = nil;
	pcall(function() pid = Game.GetLocalPlayer(); end);
	pcall(function() script = MapConfiguration.GetScript(); end);
	pcall(function() size = MapConfiguration.GetMapSize(); end);
	-- The start position the map script placed the civs by (1 Balanced,
	-- 2 Standard, 3 Legendary: AssignStartingPlots.lua reads "start").
	pcall(function() start = tonumber(MapConfiguration.GetValue("start")); end);
	pcall(function() speed = GameConfiguration.GetGameSpeedType(); end);
	pcall(function() ruleset = GameConfiguration.GetRuleSet(); end);
	pcall(function() maxTurns = Game.GetMaxGameTurns(); end);
	CivvisVSyncAB.log("hotseat_lobby", string.format(
		'"t":%s,"turn":%d,"local_player":%s,"hotseat":%s,"map":%s,"size":%s,"start":%s,"speed":%s,'
		.. '"ruleset":%s,"max_turns":%s,"players":[%s]',
		f(CivvisSeatWatch.now()), turn, f(pid), f(CivvisHarness.hotseat()), f(script),
		f(CivvisLobby.typeOf(GameInfo.Maps, size, "MapSizeType")), f(start),
		f(CivvisLobby.typeOf(GameInfo.GameSpeeds, speed, "GameSpeedType")),
		f(type(ruleset) == "string" and ruleset or nil), f(maxTurns),
		table.concat(CivvisLobby.players(), ",")));
	CivvisVSyncAB.log("hotseat_lobby_flush", string.format('"turn":%d', turn));
end

-- ★★★ THE GAME'S ENDING, WRITTEN BY THE TABLE (hotseat only).
--
-- Each seat's agent context writes `victory` and `defeat` only while its own
-- seat is the local player: CivvisControlAgent.lua registers `TeamVictory`
-- and `PlayerDefeat` through `CivvisSeat.gate`, like every other entry point.
-- In a person's game nobody's context is open on the person's own turn, so a
-- victory raised there (a capital taken, a last spaceport project landing, a
-- culture or religion win) was written by no one, the harness never heard of
-- it, and the game never reached the people's record. Most eliminations were
-- lost the same way, and the turn limit's Score victory too whenever the
-- engine raised it between seats (its requirement, Victories.xml:553
-- `VICTORY_SCORE_REQUIRES_MAX_TURN_REACHED`, is met at the end of a turn).
--
-- This context is not gated per seat and is the only one of its kind, so it
-- writes each ending once to the table's own log (the run's tag, the
-- harness's `events.jsonl`), whoever is local, as the shipped end screen
-- reads the same events (EndGame/EndGameMenu.lua):
--   * `victory`: :1039 `function OnTeamVictory(team, victory, eventID)`, the
--     type by :1052-1053 `GameInfo.Victories[victory]` ... `.VictoryType`,
--     and the winning team's players by :908-909 `local team =
--     Teams[winningTeamID]; for i, v in ipairs(team) do` (`members`), so the
--     harness need not guess a team from a seat;
--   * `defeat`: :1009 `function OnPlayerDefeat( player, defeat, eventID)`,
--     the type by :1025-1026 `GameInfo.Defeats[defeat]` ... `.DefeatType`.
--     `DEFEAT_TIME` is the turn limit with the Score victory off
--     (Victories.xml:31, `Global="true"`): nobody won. In hotseat the screen
--     shows any human seat's defeat (:1013 "Hotseat Only - Another human
--     player was defeated"), and so this writes every watched seat's.
-- `by` is who took the seat's last city to fall, where the game said so:
-- `Events.CityTransfered(playerID, city)` (Expansion2
-- UI/Loaders/TutorialLoader_Expansion1.lua:282, the new owner) or
-- `Events.CityOccupationChanged` (LaunchBar.lua:814's capture hook), with the
-- seat's city count fallen since the last reading (`GetCities():GetCount()`,
-- RazeCity.lua:87's own wiped-out test). Unknown, it is null.
-- ★ An empire can be gone with no `PlayerDefeat` at all (run
-- civvis-20260730T170738Z: the DEFEAT screen and no event, see "AN EMPIRE
-- WITH NO CITIES" in CivvisControlAgent.lua), so a watched seat seen alive
-- and then not alive on two readings in a row is written too (`how`:
-- `not_alive`). Once per seat, once per victory: the harness keeps the first
-- ending, through "one more turn" and after it.
-- Hotseat only (`cfg.Hotseat`, with the seat watch): a single-player game's
-- agent writes its own ending as it always has, and nothing here runs there.
CivvisEnding = { won = false, defeated = {}, alive = {}, gone = {}, cities = {}, lostTo = {} };
function CivvisEnding.seats()
	local out, seen = {}, {};
	for _, list in ipairs({ cfg.HotseatHumanSeats or {}, cfg.HotseatSeats or {}, cfg.HotseatStubSeats or {} }) do
		for _, seat in ipairs(list) do
			local id = tonumber(seat);
			if id ~= nil and not seen[id] then
				seen[id] = true;
				out[#out + 1] = id;
			end
		end
	end
	return out;
end
function CivvisEnding.write(kind, fields)
	local f = CivvisSeatWatch.field;
	local pid, turn = nil, nil;
	pcall(function() pid = Game.GetLocalPlayer(); end);
	pcall(function() turn = Game.GetCurrentGameTurn(); end);
	local parts = { string.format('"t":%s,"turn":%s', f(CivvisSeatWatch.now()), f(tonumber(turn))) };
	for _, pair in ipairs(fields) do
		parts[#parts + 1] = string.format('"%s":%s', pair[1],
			type(pair[2]) == "table" and pair[2].raw or f(pair[2]));
	end
	parts[#parts + 1] = string.format('"local_player":%s', f(tonumber(pid)));
	CivvisVSyncAB.log(kind, table.concat(parts, ","));
	-- The game writes its latest record only when the next one is logged.
	CivvisVSyncAB.log("ending_flush", string.format('"after":"%s"', kind));
end
function CivvisEnding.onVictory(team, victory)
	local e = CivvisEnding;
	if e.won or tonumber(team) == nil then return; end
	e.won = true;
	local members = {};
	pcall(function()
		for _, id in ipairs(Teams[team]) do
			if tonumber(id) ~= nil then members[#members + 1] = string.format("%d", tonumber(id)); end
		end
	end);
	local name = nil;
	pcall(function() name = GameInfo.Victories[victory].VictoryType; end);
	e.write("victory", { { "team", tonumber(team) }, { "victory", tonumber(victory) },
		{ "victory_type", type(name) == "string" and name or nil },
		{ "members", { raw = "[" .. table.concat(members, ",") .. "]" } }, { "source", "table" } });
end
function CivvisEnding.defeat(player, how, defeat)
	local e = CivvisEnding;
	if player == nil or e.defeated[player] then return; end
	e.defeated[player] = true;
	local name = nil;
	pcall(function() name = GameInfo.Defeats[defeat].DefeatType; end);
	e.write("defeat", { { "player", player }, { "defeat", tonumber(defeat) },
		{ "defeat_type", type(name) == "string" and name or nil }, { "by", e.lostTo[player] },
		{ "how", how }, { "source", "table" } });
end
function CivvisEnding.onDefeat(player, defeat)
	CivvisEnding.defeat(tonumber(player), "event", defeat);
end
-- Each watched seat's city count; one that fell since the last reading lost
-- its city to `taker` (the new owner a city event names).
function CivvisEnding.count(taker)
	local e = CivvisEnding;
	for _, seat in ipairs(e.seats()) do
		local n = nil;
		pcall(function() n = tonumber(Players[seat]:GetCities():GetCount()); end);
		if n ~= nil then
			local was = e.cities[seat];
			if taker ~= nil and taker ~= seat and was ~= nil and n < was then e.lostTo[seat] = taker; end
			e.cities[seat] = n;
		end
	end
end
function CivvisEnding.onCity(owner)
	CivvisEnding.count(tonumber(owner));
end
-- Once a second, from the HUD's clock: the city counts' baseline, and a seat
-- that is gone without a `PlayerDefeat`.
function CivvisEnding.pulse()
	local e = CivvisEnding;
	e.count(nil);
	for _, seat in ipairs(e.seats()) do
		local alive = nil;
		pcall(function() alive = Players[seat]:IsAlive() == true; end);
		if alive == true then
			e.alive[seat], e.gone[seat] = true, nil;
		elseif alive == false and e.alive[seat] then
			e.gone[seat] = (e.gone[seat] or 0) + 1;
			if e.gone[seat] >= 2 then e.defeat(seat, "not_alive", nil); end
		end
	end
end
function CivvisEnding.arm()
	local e = CivvisEnding;
	pcall(function() Events.TeamVictory.Add(function(team, victory) pcall(e.onVictory, team, victory); end); end);
	pcall(function() Events.PlayerDefeat.Add(function(player, defeat) pcall(e.onDefeat, player, defeat); end); end);
	pcall(function() Events.CityTransfered.Add(function(owner) pcall(e.onCity, owner); end); end);
	pcall(function() Events.CityOccupationChanged.Add(function(owner) pcall(e.onCity, owner); end); end);
end

local seatWatch = cfg.Play ~= false and cfg.CivvisDecides and cfg.Hotseat == true;
if seatWatch then CivvisSeatWatch.arm(); CivvisEnding.arm(); end

if cfg.Play ~= false and cfg.CivvisDecides then
	local elapsed = 0;
	local abTurns = math.floor(tonumber(cfg.VSyncABTurns) or 0);
	-- The agent's landed-orders peek on this clock, which keeps running while
	-- the game core publishes nothing (`CivvisQueue.onPeekPulse`). The agent
	-- bounds the query itself; this only offers it a chance each interval.
	-- `HotseatFastTurns` (`tools/civ6_hotseat.py --fast-turns`) offers it every
	-- 20 ms, the ladder's live `poll-20ms` arm (`OrdersPeekSeconds` 0.02), unless
	-- `OrdersPeekSeconds` says otherwise; the agent's own bound follows the same
	-- rule (`CivvisQueue.peekSeconds`).
	local peekElapsed = 0;
	local peekEvery = math.max(0.02, tonumber(cfg.OrdersPeekSeconds)
		or (cfg.HotseatFastTurns == true and 0.02) or 0.05);
	local function realPersonTurn()
		if cfg.Hotseat ~= true then return false; end
		local pid = -1;
		pcall(function() pid = Game.GetLocalPlayer(); end);
		local human = false;
		for _, seat in ipairs(cfg.HotseatHumanSeats or {}) do
			if tonumber(seat) == pid then human = true; break; end
		end
		if not human then return false; end
		for _, seat in ipairs(cfg.HotseatStubSeats or {}) do
			if tonumber(seat) == pid then return false; end
		end
		return true;
	end
	ContextPtr:SetUpdate(function(dt)
		-- First: a person's frame is put back to 1 before anything counts it.
		pcall(CivvisFastGuard.frame);
		local uiBefore = CivvisFrameClock.last;
		local delta = CivvisFrameClock.frame(math.max(0, tonumber(dt) or 0));
		pcall(CivvisUiGap.frame, dt, uiBefore);
		if abTurns > 0 then CivvisVSyncAB.frame(delta); end
		peekElapsed = peekElapsed + delta;
		if peekElapsed >= peekEvery then
			-- `HotseatFastTurns`: the remainder is kept (at most one interval), so
			-- a 60 Hz HUD offers the peek on five frames in six, every 20 ms on
			-- average, where starting each interval at 0 made it every second
			-- frame (33 ms) and every board waited ~8 ms more for its answer.
			peekElapsed = cfg.HotseatFastTurns == true
				and math.min(peekElapsed - peekEvery, peekEvery) or 0;
			-- Skip the 50 Hz broadcast while a real human player is taking their turn:
			-- no CIVVIS seat is active to act on it.
			if not realPersonTurn() then
				pcall(function() LuaEvents.CivvisControlPeek(); end);
			end
		end
		elapsed = elapsed + delta;
		if elapsed < 1 then return; end
		-- A long frame gets one pulse, never a burst of catch-up calls.
		elapsed = 0;
		pcall(function() CivvisMapView.Pulse(); end);
		pcall(function() LuaEvents.CivvisControlPulse("TopPanel"); end);
		if seatWatch then
			pcall(CivvisSeatWatch.beat, "frame");
			pcall(CivvisEnding.pulse);
		end
		if cfg.RequireHarness == true then pcall(CivvisLobby.pulse); end
		if abTurns > 0 then pcall(CivvisVSyncAB.pulse, abTurns); end
	end);
end
