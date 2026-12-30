-- ★★ THE PERSON'S SCREEN WHILE CIVVIS PLAYS (a hotseat game a person plays).
--
-- In a hotseat game the screen belongs to whichever seat is playing, so the
-- person used to watch every CIVVIS seat's map, units and popups, and then
-- pressed Start Turn on Civ VI's hand-over screen to get their own back. This
-- context makes it feel like single player instead:
--
--  * From the person's end of turn until their next turn begins, one opaque
--    full-screen popup covers everything (`HotseatCover`). It is raised on
--    `Events.LocalPlayerTurnEnd`, long before the next seat's hand-over is
--    pressed, and on every CIVVIS seat's `LocalPlayerTurnBegin` again (a
--    no-op while it is up), so no frame of a CIVVIS seat's map is drawn
--    uncovered. It consumes every click (the Box) and every key (the input
--    handler, the way PlayerChange.lua:25-34 consumes all input), except
--    Esc, which opens the game menu exactly as the hand-over screen's own Esc
--    does (PlayerChange.lua:30 -> :79 `LuaEvents.PlayerChange_OpenInGameOptionsMenu`,
--    which InGameTopOptionsMenu.lua:724 answers). Save, load and quit stay
--    one key away; the menu sits above the cover.
--  * The person's own hand-over is pressed for them (`HotseatAutoStart`, in
--    CivvisControlAutoClose.lua) and the cover lifts on that press, which the
--    shipped screen announces itself: `LuaEvents.PlayerChange_Close(pid)`
--    (PlayerChange.lua:59, the same signal HotSeatBackground.lua:37 hides
--    on). Before it lifts, the view is put back: the camera where the person
--    ended their last turn, no unit or city of another seat left selected,
--    the plain selection mode.
--
-- WHERE IT SITS: exactly where the shipped hotseat backdrop does. A popup's
-- place in the queue is its priority (Loaders/PopupPriorityLoader_Base.lua:11-15:
-- HotSeatBackground Utmost+1, PausePanel +2, PlayerChange +3, EndGameMenu +4,
-- the game menu +5), and a lower popup stays drawn only with
-- `AlwaysVisibleInQueue`. The backdrop asks for that to stay under the
-- hand-over (HotSeatBackground.lua:27); the cover asks for it too and takes
-- the PausePanel slot, which a hotseat game never fills (Panels/PausePanel.lua:77,
-- :86). So it is over the backdrop and over every screen a CIVVIS seat can
-- raise (High or lower, or no popup at all, like the leader screens), and
-- under the hand-over, the end of the game and the game menu. The hand-over
-- is therefore queued, shown, pressed and dequeued exactly as it ships, never
-- under another popup: over the cover CivvisControlAutoClose.lua hides only
-- its dialog and its "please wait" line (what PlayerChange.lua:61/:194 and
-- :172 hide themselves), so what shows over the cover is its menu button.
-- ⚠ The first cut sat ABOVE the hand-over (the EndGameMenu slot) and kept the
-- hand-over drawn under it with an injected `AlwaysVisibleInQueue`; Civ VI
-- exited silently within a second of a Start Turn press in both live games
-- tried that way (cover-live-1/-2, 2026-11-27), and not in a control without
-- either. Neither is done any more.
--
-- WHAT KEEPS PLAYING UNDER IT. A screen queued under a higher popup is held
-- hidden, and a hidden context does not tick: an announcement holding the
-- game's event lock would never be closed and the CIVVIS seat's turn would
-- stop. So in a cover game every screen CivvisControlAutoClose.lua serves
-- (but the hand-over and the end screens) queues itself `AlwaysVisibleInQueue`
-- on a CIVVIS seat's turn (`CivvisCoverQueue` there): drawn, ticking and
-- closed exactly as before, under the cover. As a backstop this context's own
-- clock asks the hand-over to press (`LuaEvents.CivvisHotseatStartTurn`, which
-- reaches a hidden context) when a seat's pause still stands 1.5 s in.
--
-- A STALL IS NEVER HIDDEN FOR GOOD. The HUD's seat watch
-- (CivvisControlHeartbeat.lua) keeps running under the cover and ends a quiet
-- CIVVIS turn by itself. If a CIVVIS seat's controller stays quiet for
-- `HotseatCoverQuietSeconds` (90) anyway, or one CIVVIS seat's turn runs for
-- `HotseatCoverLongSeconds` (240) however busy its controller looks, or no
-- seat's turn is active for `HotseatCoverBetweenSeconds` (180), or the
-- person's turn waits paused for `HotseatCoverPersonSeconds` (10), the cover
-- stands aside for the rest of that turn (`hotseat_cover`, a `yield_*` reason)
-- and the harness's screen rescue sees the game again. (The long clock: a
-- controller past its forfeit ladder still stamps its pass every second on
-- the HUD pulse, so `quiet` never grows on a wedged turn that beats,
-- e.g. selfplay-duel-20261127T0654Z-p1 turn 36, nine wakes in 20 s of a
-- 30-tick stall; the seat watch forces such a turn at 180 s, #6007, and 240 s
-- leaves it that and two retries.) A quit request (Cmd-Q, or the harness closing
-- the game) lifts it too, so the shipped confirmation is on screen.
--
-- IT IS QUIET (`HotseatCoverSound`). The cover hides pixels; a CIVVIS seat's
-- units, fights, chimes and voice lines were still heard through it. So while
-- it is up over a turn that is not the person's, the sound buses that carry
-- them are turned to 0 and put back the moment the person's turn begins: the
-- shipped way to silence a bus for a while, EndGameMenu.lua:434-435
--   m_savedMusicVol = Options.GetAudioOption("Sound", "Music Volume");
--   Options.SetAudioOption("Sound", "Music Volume", 0, 0);
-- and :452 `Options.SetAudioOption("Sound", "Music Volume", m_savedMusicVol, 0)`.
-- The last argument 0 is "this session only": Options.lua:225-229 passes 1 only
-- under "Confirm clicked: set audio system's .ini to slider values", so a game
-- that dies muted starts the next time at the person's own volumes. `music`
-- (the default) silences SFX, Ambience and Speech and lets the soundtrack play
-- on, as it does through an AI's turn in single player; `silent` turns the
-- Master bus down instead; anything else leaves the sound alone. With the game
-- menu open over the cover the volumes are the person's again (its Options
-- screen reads and can save them: Options.lua:1508, :225), and every way the
-- cover comes down, and this context shutting down, puts them back.
--
-- HOW LONG (`HotseatCoverTimer`). A bar and one line under the seat's name:
-- which CIVVIS seat of how many is playing, and about how long is left. The
-- cover sees every seat's turn begin and end (the turn events, with the local
-- player), so it keeps each seat's own recent turns, the moments between them
-- and the stretch from the last seat to the person's turn (the turn's
-- rollover and their hand-over), and counts down what is left: the rest of
-- the seat playing now, every seat still to come, and that last stretch. Each
-- is a robust average of its last few, so one slow turn does not linger
-- (`typical`). It is worked out again every frame, so a seat that finishes
-- early takes its time off at once, and a seat that runs over holds the count
-- where it is until the next seat starts. The bar is the share of the wait
-- gone by that reckoning: it only moves forward, and it reaches the end as the
-- person's turn comes back. A wait with nothing known yet (the first seat of
-- the first one, or a game loaded part-way through one) shows a sweep instead
-- of a guess; after one seat's turn the count starts.
-- (Live 2026-11-27, hotseat-20261128T031456Z, five CIVVIS seats: the
-- whole-wait estimate this replaces read long on 11 of 15 waits, 3 s long on
-- the one after a single slow turn, and said "Any moment now" for 6.4 s with
-- more than 1.5 s still to go; hotseat_cover_wait_test.lua replays them.)
--
-- THEIR OWN MAP INSTEAD (`HotseatSeeThrough`, `tools/civ6_hotseat.py
-- --see-through`; off unless asked). The cover stays up exactly as above and
-- is drawn see-through: the person keeps looking at their own map, with their
-- own fog, and can move and zoom it, while the CIVVIS seats play unseen. The
-- section "see-through" below has the whole account and what was seen live.
--
-- Nothing here runs outside a hotseat game a person plays: install.py adds
-- this context only for one, and every entry point checks the settings too.

include("PopupPriorityLoader_", true);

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
local PREFIX = "CIVVISJSON ";
local RUN = tostring(cfg.RunTag or "unset");

CivvisHotseatCover = {
	up = false,        -- queued as the cover right now
	over = false,      -- a team has won (until "one more turn")
	defeated = nil,    -- the seat whose defeat the end screen shows (Events.PlayerDefeat)
	kept = false,      -- the cover stays under that end screen (keptUnder)
	endShown = false,  -- the end screen said it is up (EndGameMenu_Shown), until it closes
	yielded = nil,     -- the seat:turn the cover stood aside for
	key = nil,         -- the seat:turn the clocks below are counting
	quiet = 0, lastBeat = nil, between = 0, personWait = 0, pausedFor = 0,
	turnFor = 0,       -- how long the CIVVIS seat's turn now active has run
	textAt = 0,
	views = {},        -- person seat -> { x, y, zoom } at the end of their turn
	muted = nil,       -- sound bus -> the person's volume, while we hold it at 0
	theirTurn = nil,   -- a person's turn is on, by the turn events (nil before the first)
	wait = nil,        -- the wait the cover is up for (startWait)
	-- What the countdown is made of, each list oldest first, the last `KEEP` kept:
	seatTimes = {},    -- CIVVIS seat -> its own turns, begin to end (s)
	gapTimes = {},     -- CIVVIS seat -> from what came before to its turn's begin (s)
	tailTimes = {},    -- person seat -> the last CIVVIS seat's end to their turn (s)
	lineups = {},      -- person seat -> the CIVVIS seats, in order, of their last whole wait
	waitOn = nil, waitText = nil,
	statsRev = 0,      -- bumped on timing updates to invalidate per-frame wait cache
	_ctrlCache = {},   -- cached LookUpControl handles for per-frame checks
};
-- How many of each are kept and averaged.
CivvisHotseatCover.KEEP = 5;
-- The track's width in CivvisHotseatCover.xml.
CivvisHotseatCover.BAR = 320;
-- `HotseatCoverSound` -> the buses turned down (Options.lua:225-229 names them).
CivvisHotseatCover.BUSES = {
	music = { "SFX Volume", "Ambience Volume", "Speech Volume" },
	silent = { "Master Volume" },
};

function CivvisHotseatCover.listed(list, pid)
	if type(list) ~= "table" or pid == nil then return false; end
	for _, seat in ipairs(list) do
		if tonumber(seat) == pid then return true; end
	end
	return false;
end
function CivvisHotseatCover.person(pid)
	return CivvisHotseatCover.listed(cfg.HotseatHumanSeats, pid);
end
function CivvisHotseatCover.civvis(pid)
	return CivvisHotseatCover.listed(cfg.HotseatSeats, pid) and not CivvisHotseatCover.person(pid);
end
-- The cover itself: a hotseat game, asked for, with a person in it.
function CivvisHotseatCover.enabled()
	return cfg.Hotseat == true and cfg.HotseatCover == true
		and type(cfg.HotseatHumanSeats) == "table" and #cfg.HotseatHumanSeats > 0;
end
-- The person's view kept across the turns they do not play: with the cover,
-- or with their hand-over pressed for them (`--no-cover` alone).
function CivvisHotseatCover.viewKept()
	return cfg.Hotseat == true and (cfg.HotseatCover == true or cfg.HotseatAutoStart == true)
		and type(cfg.HotseatHumanSeats) == "table" and #cfg.HotseatHumanSeats > 0;
end
-- Whether the person's hand-over is pressed for them. A seat with a hotseat
-- password keeps its screen, as the shipped Enter key does (PlayerChange.lua:42-43).
function CivvisHotseatCover.autoStart(pid)
	if cfg.Hotseat ~= true or cfg.HotseatAutoStart ~= true or not CivvisHotseatCover.person(pid) then
		return false;
	end
	local password = "";
	pcall(function() password = PlayerConfigurations[pid]:GetHotseatPassword() or ""; end);
	return password == "";
end
function CivvisHotseatCover.seconds(name, default)
	local value = tonumber(cfg[name]);
	if value == nil or value ~= value or value < 0 then return default; end
	return value;
end

function CivvisHotseatCover.localPlayer()
	local pid = -1;
	pcall(function() pid = Game.GetLocalPlayer(); end);
	return tonumber(pid) or -1;
end
function CivvisHotseatCover.turn()
	local turn = -1;
	pcall(function() turn = Game.GetCurrentGameTurn(); end);
	return tonumber(turn) or -1;
end
function CivvisHotseatCover.active(pid)
	local active = false;
	pcall(function() active = Players[pid]:IsTurnActive() == true; end);
	return active;
end
function CivvisHotseatCover.paused(pid)
	local paused = false;
	pcall(function() paused = PlayerConfigurations[pid]:GetWantsPause() == true; end);
	return paused;
end
function CivvisHotseatCover.keyFor(pid)
	return tostring(pid) .. ":" .. tostring(CivvisHotseatCover.turn());
end

function CivvisHotseatCover.field(value)
	if type(value) == "boolean" then return tostring(value); end
	if type(value) == "number" and value == value then return string.format("%.14g", value); end
	if type(value) == "string" then return '"' .. value:gsub('[%z\1-\31"\\]', "_") .. '"'; end
	return "null";
end
-- `Automation.Log` is the one channel out (docs/CIV6_COMPUTER_CONTROL.md).
-- The game writes its newest record only when the next one is logged, so a
-- flush line follows every report: a cover that stood aside for a stalled
-- seat must say so while the game is still stalled.
function CivvisHotseatCover.report(kind, fields)
	-- The person-facing install writes nothing without a live harness.
	if not CivvisHarness.live() then return; end
	local parts = { string.format('"kind":"%s","ctx":"cover","run":"%s"', kind, RUN) };
	for _, pair in ipairs(fields or {}) do
		parts[#parts + 1] = string.format('"%s":%s', pair[1], CivvisHotseatCover.field(pair[2]));
	end
	local line = PREFIX .. "{" .. table.concat(parts, ",") .. "}";
	if line:find("%", 1, true) then line = line:gsub("%%", "\\u0025"); end
	pcall(function() Automation.Log(line); end);
	pcall(function()
		Automation.Log(PREFIX .. string.format('{"kind":"cover_flush","ctx":"cover","run":"%s"}', RUN));
	end);
end

-- Over the hotseat backdrop, under the hand-over (see WHERE IT SITS above).
function CivvisHotseatCover.priority()
	local priority = nil;
	pcall(function()
		priority = PopupPriority.PausePanel
			or (PopupPriority.HotSeatBackground and PopupPriority.HotSeatBackground + 1)
			or PopupPriority.Utmost;
	end);
	return priority;
end
-- HotSeatBackground.lua:10-17's own test for the end of the game. The end
-- screen is above the cover anyway; the cover still goes, so the map is there
-- behind it for "one more turn" (but see `keptUnder`).
function CivvisHotseatCover.lookup(path)
	local cache = CivvisHotseatCover._ctrlCache;
	local found = cache[path];
	if found ~= nil then return found ~= false and found or nil; end
	local ctrl = nil;
	pcall(function() ctrl = ContextPtr:LookUpControl(path); end);
	-- Only cache non-nil handles: a control not yet built may appear later.
	if ctrl ~= nil then cache[path] = ctrl; end
	return ctrl;
end
function CivvisHotseatCover.endGameUp()
	local up = false;
	pcall(function()
		local menu = CivvisHotseatCover.lookup("/InGame/EndGameMenu");
		up = menu ~= nil and UIManager:IsInPopupQueue(menu) == true;
	end);
	return up;
end

function CivvisHotseatCover.seatName(pid)
	local name = nil;
	pcall(function() name = cfg.HotseatNames[tostring(pid)]; end);
	if type(name) ~= "string" or name == "" then
		pcall(function() name = PlayerConfigurations[pid]:GetPlayerName(); end);
	end
	if type(name) ~= "string" or name == "" then name = "CIVVIS"; end
	return name;
end
-- One calm line, and whose turn it is. Nothing about that empire.
function CivvisHotseatCover.detail(pid)
	local turn = CivvisHotseatCover.turn();
	if CivvisHotseatCover.civvis(pid) then
		return string.format("%s, turn %d", CivvisHotseatCover.seatName(pid), turn);
	end
	if turn >= 0 then return string.format("Turn %d", turn); end
	return "";
end
function CivvisHotseatCover.show(pid)
	local text = CivvisHotseatCover.detail(pid);
	pcall(function() Controls.Detail:SetText(text); end);
	pcall(function() Controls.Lines:CalculateSize(); end);
	return text;
end
function CivvisHotseatCover.reset(key)
	local c = CivvisHotseatCover;
	c.key, c.quiet, c.lastBeat, c.between, c.personWait, c.pausedFor = key, 0, nil, 0, 0, 0;
	c.turnFor = 0;
end

-- Up. `force` (a turn has just ended) also clears a stand-aside: whatever
-- stalled has moved on.
-- `RequireHarness` (`tools/civ6_hotseat.py --manual-lobby`, CivvisHarness): the
-- cover stands only while the harness is live, and only over the person's own
-- hand-over or a seat CIVVIS plays. Without the key this is always true.
function CivvisHotseatCover.harnessed(pid)
	if cfg.RequireHarness ~= true then return true; end
	return CivvisHarness.live()
		and (CivvisHotseatCover.person(pid) or CivvisHarness.mine(pid));
end
function CivvisHotseatCover.raise(reason, force)
	local c = CivvisHotseatCover;
	if not c.enabled() or c.over or c.endGameUp() then return false; end
	if not c.harnessed(c.localPlayer()) then return false; end
	local pid = c.localPlayer();
	local key = c.keyFor(pid);
	if force then
		c.yielded = nil;
	elseif c.yielded == key then
		return false;
	end
	if c.up then
		c.show(pid);
		-- Still up as the person's own turn begins (their hand-over is about to
		-- be pressed): its sounds are theirs from this moment.
		c.sound(reason);
		return true;
	end
	local queued = pcall(function()
		UIManager:QueuePopup(ContextPtr, c.priority(), { AlwaysVisibleInQueue = true });
	end);
	c.up = queued;
	c.publishUp();
	c.reset(key);
	c.show(pid);
	if queued then
		-- Joined part-way until `onTurnEnd` says a person's turn just ended.
		c.startWait(nil);
		c.showWait();
	end
	-- `at`: the UI clock, so a wait can be laid against the seats' own records.
	c.report("hotseat_cover", { { "up", queued }, { "reason", reason }, { "player", pid },
		{ "turn", c.turn() }, { "at", c.clock() } });
	c.sound(reason);
	return queued;
end
-- Down. `yield` marks the seat's turn so nothing but its end raises it again.
-- ★ Whatever is under the cover is seen at scale 1 (`--fast-animations`, see
-- `resetScale`): every lift asks for it first. A person's own turn waits for
-- it to read 1, up to `SCALE_HOLD` real seconds (the tick keeps asking, a
-- frame at a time); a stand-aside, the end of the game or a quit lifts at once.
function CivvisHotseatCover.lift(reason, yield)
	local c = CivvisHotseatCover;
	local pid = c.localPlayer();
	if yield then c.yielded = c.keyFor(pid); end
	if not c.up then return false; end
	if not c.resetScale("lift_" .. tostring(reason)) and not yield
			and (reason == "person_start" or reason == "person_turn" or reason == "person_returned") then
		if c.scaleHeld == nil then
			c.scaleHeld = 0;
			c.report("hotseat_cover_scale", { { "held", true }, { "reason", reason }, { "player", pid },
				{ "turn", c.turn() }, { "scale", c.sharedRaw() }, { "at", c.clock() } });
		end
		if c.scaleHeld < c.SCALE_HOLD then return false; end
		c.report("hotseat_cover_scale", { { "held", false }, { "confirmed", false }, { "reason", reason },
			{ "player", pid }, { "turn", c.turn() }, { "scale", c.sharedRaw() },
			{ "waited", c.scaleHeld }, { "at", c.clock() } });
	end
	c.scaleHeld = nil;
	-- (See-through: everything it hid is back before the cover is.)
	c.glassDown(reason);
	pcall(function() UIManager:DequeuePopup(ContextPtr); end);
	c.up = false;
	c.publishUp();
	-- Their turn is back: the wait ran its course unless the cover stood aside.
	local w = c.endWait(not yield and (reason == "person_start" or reason == "person_turn"));
	c.report("hotseat_cover", { { "up", false }, { "reason", reason }, { "player", pid },
		{ "turn", c.turn() }, { "at", c.clock() }, { "quiet", c.quiet }, { "between", c.between },
		{ "seat_turn", c.turnFor },
		{ "waited", w and w.elapsed }, { "estimate", w and w.estimate },
		{ "timed", w and w.timed }, { "seats", w and #w.seen },
		-- Each seat's turn ("seat:seconds") and the time left the bar gave as
		-- each one began: enough to replay the estimate from the record.
		{ "took", w and table.concat(w.took, ",") }, { "said", w and table.concat(w.said, ",") },
		{ "slow", w and table.concat(w.slow or {}, ",") } });
	c.unmute(reason);
	return true;
end

-- Where the person left the camera: the look-at point as a plot
-- (Automation/Automation_ObserverCamera.lua:381-382) and the zoom (WorldInput.lua:346).
function CivvisHotseatCover.saveView(pid)
	local view = nil;
	pcall(function()
		local wx, wy = UI.GetMapLookAtWorldTarget();
		local x, y = UI.GetPlotCoordFromWorld(wx, wy);
		if type(x) == "number" and type(y) == "number" then view = { x = x, y = y }; end
	end);
	if view == nil then return nil; end
	pcall(function() view.zoom = tonumber(UI.GetMapZoom()); end);
	CivvisHotseatCover.views[pid] = view;
	return view;
end
-- The person's view as they left it, before the cover lifts on it. A CIVVIS
-- seat's unit or city still selected is deselected (ActionPanel.lua:646-647),
-- the interface back in plain selection; the person's own selection is theirs.
-- No saved view (their first turn, or a loaded game): their capital, if any.
function CivvisHotseatCover.restoreView(pid)
	local done = { unit = false, city = false, mode = false, camera = "none" };
	pcall(function()
		local unit = UI.GetHeadSelectedUnit();
		if unit ~= nil and unit:GetOwner() ~= pid then
			UI.DeselectAllUnits();
			done.unit = true;
		end
	end);
	pcall(function()
		local city = UI.GetHeadSelectedCity();
		if city ~= nil and city:GetOwner() ~= pid then
			UI.DeselectAllCities();
			done.city = true;
		end
	end);
	pcall(function()
		if UI.GetInterfaceMode() ~= InterfaceModeTypes.SELECTION then
			UI.SetInterfaceMode(InterfaceModeTypes.SELECTION);
			done.mode = true;
		end
	end);
	local view = CivvisHotseatCover.views[pid];
	if view ~= nil then
		-- (A see-through wait leaves the exact point their hands moved it to.)
		if view.wx ~= nil and pcall(function() UI.LookAtPosition(view.wx, view.wy); end) then
			done.camera = "held";
		elseif pcall(function() UI.LookAtPlot(view.x, view.y); end) then
			done.camera = "saved";
		end
		if view.zoom ~= nil then pcall(function() UI.SetMapZoom(view.zoom, 0.0, 0.0); end); end
	else
		pcall(function()
			local capital = Players[pid]:GetCities():GetCapitalCity();
			if capital ~= nil then
				UI.LookAtPlot(capital:GetX(), capital:GetY());
				done.camera = "capital";
			end
		end);
	end
	CivvisHotseatCover.report("hotseat_view", { { "player", pid }, { "turn", CivvisHotseatCover.turn() },
		{ "camera", done.camera }, { "x", view and view.x }, { "y", view and view.y },
		{ "zoom", view and view.zoom }, { "deselected_unit", done.unit },
		{ "deselected_city", done.city }, { "mode_reset", done.mode } });
	return done;
end

-- ------------------------------------------------------------------- sound

-- The game menu over the cover: InGame.xml:137 `<LuaContext ID="TopOptionsMenu"`,
-- which queues itself (Menus/InGameTopOptionsMenu.lua:553) and stays queued
-- under its own Options screen (:199 queues that one on top).
function CivvisHotseatCover.menuUp()
	local up = false;
	pcall(function()
		local menu = CivvisHotseatCover.lookup("/InGame/TopOptionsMenu");
		up = menu ~= nil and UIManager:IsInPopupQueue(menu) == true;
	end);
	return up;
end
-- Down to 0, each bus's own volume kept. A bus already at 0 is the person's
-- choice and is left out, so it is never "restored" to anything.
function CivvisHotseatCover.mute()
	local c = CivvisHotseatCover;
	local buses = c.BUSES[cfg.HotseatCoverSound];
	if buses == nil or c.muted ~= nil then return false; end
	local saved, count = {}, 0;
	for _, bus in ipairs(buses) do
		local volume = nil;
		pcall(function() volume = tonumber(Options.GetAudioOption("Sound", bus)); end);
		if volume ~= nil and volume > 0
				and pcall(function() Options.SetAudioOption("Sound", bus, 0, 0); end) then
			saved[bus], count = volume, count + 1;
		end
	end
	if count == 0 then return false; end
	c.muted = saved;
	-- What the game says the first bus is at now: 0 if the call took.
	local now = nil;
	pcall(function() now = tonumber(Options.GetAudioOption("Sound", buses[1])); end);
	c.report("hotseat_cover_sound", { { "muted", true }, { "mode", cfg.HotseatCoverSound },
		{ "buses", count }, { "was", saved[buses[1]] }, { "now", now } });
	return true;
end
-- Back to the person's volumes. A bus that would not take its volume stays on
-- the list and is tried again on the next call.
function CivvisHotseatCover.unmute(reason)
	local c = CivvisHotseatCover;
	local saved = c.muted;
	if saved == nil then return false; end
	local left, count = nil, 0;
	for bus, volume in pairs(saved) do
		if pcall(function() Options.SetAudioOption("Sound", bus, volume, 0); end) then
			count = count + 1;
		else
			left = left or {};
			left[bus] = volume;
		end
	end
	c.muted = left;
	c.report("hotseat_cover_sound", { { "muted", false }, { "reason", reason },
		{ "buses", count }, { "left", left ~= nil } });
	return left == nil;
end
-- Whether a person's turn is on. The local player stays the person's seat from
-- the end of their turn until the next seat's begins, so the seat alone does
-- not say: the turn events do, and `IsTurnActive` before the first of them (a
-- game just loaded).
function CivvisHotseatCover.theirs()
	local c = CivvisHotseatCover;
	local pid = c.localPlayer();
	if not c.person(pid) then return false; end
	if c.theirTurn ~= nil then return c.theirTurn; end
	return c.active(pid);
end
-- Quiet exactly while the cover is up over a turn that is not the person's and
-- the game menu is closed.
function CivvisHotseatCover.sound(reason)
	local c = CivvisHotseatCover;
	if c.up and not c.theirs() and not c.menuUp() then
		return c.mute();
	end
	return c.unmute(reason);
end

-- ------------------------------------------------------------------- scale

-- ★★ REAL SECONDS AT ANY TIMESCALE, AND 1 BEFORE THE PERSON SEES ANYTHING.
-- Hotseat `--fast-animations` (`HotseatFastAnimations`, the agent's
-- `CivvisClock.fastWant`) runs CIVVIS seats' covered turns at the console's
-- `timescale N`, which speeds this context's frame deltas and the UI clock up
-- with everything else. So every clock here counts real seconds: the wait's
-- (`advance`: `waited`, the bar, the time left) and the stand-aside clocks
-- (`HotseatCoverQuietSeconds`, `...LongSeconds`, `...BetweenSeconds`,
-- `...PersonSeconds`) and the hand-over nudge, each step divided by the scale
-- the table shares (`ExposedMembers.CivvisTimeScale`; 1 when it is missing or
-- nonsense, so without the key nothing changes). `at` stays the raw UI clock,
-- the one the seats' `ui` stamps read.
-- And the cover puts the scale back to 1 (`resetScale`: every agent context
-- is asked, `LuaEvents.CivvisFastAnimations("reset")`, the first one commands
-- `timescale 1`; then this context's own console, where it has one) whenever
-- what is under it is about to be seen or is the person's: on every lift, as
-- a person's turn begins, the moment the game menu is opened, and on any frame
-- the menu or an end screen is over it.
CivvisHotseatCover.SCALE_HOLD = 1.0;
function CivvisHotseatCover.fastWant()
	return cfg.Hotseat == true and cfg.HotseatCover == true
		and (tonumber(cfg.HotseatFastAnimations) or 0) > 1;
end
function CivvisHotseatCover.sharedRaw()
	local s = nil;
	pcall(function() s = ExposedMembers.CivvisTimeScale; end);
	return s;
end
function CivvisHotseatCover.scale()
	local s = tonumber(CivvisHotseatCover.sharedRaw());
	if s == nil or s ~= s or s < 1 or s > 8 then return 1; end
	return s;
end
function CivvisHotseatCover.atOne()
	local s = CivvisHotseatCover.sharedRaw();
	return s == nil or tonumber(s) == 1;
end
-- Whether the cover is up, for the CIVVIS seat whose turn begins under it:
-- the only scale a seat raises is under the cover (the agent's
-- `CivvisClock.fastBlocked`). Written as it is queued and taken down (a cover
-- that stood aside is down), and false as this context shuts down; only with
-- the key.
function CivvisHotseatCover.publishUp()
	pcall(function() ExposedMembers.CivvisCoverShown = CivvisHotseatCover.up == true; end);
	if not CivvisHotseatCover.fastWant() then return; end
	pcall(function() ExposedMembers.CivvisCoverUp = CivvisHotseatCover.up == true; end);
end
-- Back to 1; true when the table reads 1. Without the key, nothing is asked.
function CivvisHotseatCover.resetScale(why)
	local c = CivvisHotseatCover;
	if not c.fastWant() or c.atOne() then return true; end
	pcall(function() LuaEvents.CivvisFastAnimations("reset", why); end);
	if c.atOne() then return true; end
	if pcall(function() AutoProfiler.RunCommand("timescale 1"); end) then
		pcall(function() ExposedMembers.CivvisTimeScale = 1; end);
		pcall(function() LuaEvents.CivvisFastAnimations("follow", why); end);
	end
	return c.atOne();
end

-- -------------------------------------------------------------------- wait

-- The UI clock (PlotToolTip.lua:879 reads it the same way): sub-second, and
-- it keeps time across a frame the engine caps the `dt` of.
function CivvisHotseatCover.clock()
	local now = nil;
	pcall(function() now = tonumber(UI.GetElapsedTime()); end);
	return now;
end
-- One more of something timed, the last `KEEP` kept.
function CivvisHotseatCover.note(book, key, seconds)
	if key == nil or type(seconds) ~= "number" or seconds ~= seconds or seconds < 0 then return; end
	local list = book[key] or {};
	list[#list + 1] = seconds;
	while #list > CivvisHotseatCover.KEEP do table.remove(list, 1); end
	book[key] = list;
	CivvisHotseatCover.statsRev = CivvisHotseatCover.statsRev + 1;
end
-- About how long one of these takes, from the last `KEEP` of them (`all`:
-- every one, alike): a mean, the newer weighted more, with nothing counted at
-- more than twice their median. A mean, not the median, because a wait is a
-- sum and turns run long more often than short (the sum of the seats' medians
-- read short on 12 of 15 waits of the live game, by 0.9 s at the median); the
-- cap so that one slow turn moves the next estimates by a little, not by its
-- whole length. nil with none on record.
function CivvisHotseatCover.typical(list, all)
	if type(list) ~= "table" or #list == 0 then return nil; end
	local first = all and 1 or math.max(#list - CivvisHotseatCover.KEEP + 1, 1);
	local recent, sorted = {}, {};
	for i = first, #list do
		recent[#recent + 1] = list[i];
		sorted[#sorted + 1] = list[i];
	end
	table.sort(sorted);
	local n = #sorted;
	local median = sorted[math.floor((n + 1) / 2)];
	if n % 2 == 0 then median = (sorted[n / 2] + sorted[n / 2 + 1]) / 2; end
	local sum, weight = 0, 0;
	for i, seconds in ipairs(recent) do
		local w = all and 1 or i;
		sum, weight = sum + math.min(seconds, 2 * median) * w, weight + w;
	end
	return sum / weight;
end
-- Every seat's last few together: a seat with nothing on record yet is taken
-- to play like the others (the first round, after its first seat).
function CivvisHotseatCover.pooled(book)
	local all = {};
	for _, list in pairs(book) do
		for _, seconds in ipairs(list) do all[#all + 1] = seconds; end
	end
	return CivvisHotseatCover.typical(all, true);
end
function CivvisHotseatCover.seatTime(seat)
	local c = CivvisHotseatCover;
	return c.typical(c.seatTimes[seat]) or c.pooled(c.seatTimes);
end
function CivvisHotseatCover.gapTime(seat)
	local c = CivvisHotseatCover;
	return c.typical(c.gapTimes[seat]) or c.pooled(c.gapTimes) or 0;
end
-- The CIVVIS seats that play between `person`'s turn and the next person's:
-- the ones seen last time, or before any, the seats in turn order (a hotseat
-- game plays its seats one by one by player number) after `person`, up to the
-- next person's seat.
function CivvisHotseatCover.lineup(person)
	local c = CivvisHotseatCover;
	if type(c.lineups[person]) == "table" and #c.lineups[person] > 0 then return c.lineups[person]; end
	local seats = {};
	for _, list in ipairs({ cfg.HotseatSeats or {}, cfg.HotseatHumanSeats or {} }) do
		for _, seat in ipairs(list) do
			seat = tonumber(seat);
			if seat ~= nil then seats[#seats + 1] = seat; end
		end
	end
	table.sort(seats);
	local start = #seats + 1;
	for i, seat in ipairs(seats) do
		if seat > person then start = i; break; end
	end
	local out = {};
	for step = 0, #seats - 1 do
		local seat = seats[(start - 1 + step) % #seats + 1];
		if c.person(seat) then break; end
		local skip = false;
		pcall(function()
			local p = Players ~= nil and Players[seat] or nil;
			if p ~= nil then
				if type(p.IsAlive) == "function" and p:IsAlive() == false then skip = true; end
				if type(p.IsHuman) == "function" and p:IsHuman() == false then skip = true; end
			end
		end);
		if not skip and out[#out] ~= seat then out[#out + 1] = seat; end
	end
	return out;
end
-- The seats of the lineup that have not begun yet in this wait.
function CivvisHotseatCover.toCome(w)
	local out = {};
	for _, seat in ipairs(CivvisHotseatCover.lineup(w.seat)) do
		local seen = seat == w.playing;
		for _, done in ipairs(w.seen) do
			if done == seat then seen = true; end
		end
		if not seen then out[#out + 1] = seat; end
	end
	return out;
end
-- About how long is left of the wait `w`, and whether only the last stretch
-- is (no seat playing or still to come). nil: nothing known to count with
-- (a wait joined part-way, or no seat's turn seen yet).
-- What is left of the seat playing now is never less than nothing: a seat
-- that runs over holds the count at what comes after it.
-- Cache the per-stretch timing breakdown on `w._plan` so 120 Hz `showWait`
-- frames do zero `table.sort` calls and zero table allocations between seat
-- transitions (only recomputed when seat/stats change or called standalone).
function CivvisHotseatCover.waitPlan(w)
	local c = CivvisHotseatCover;
	if w == nil or w.seat == nil then
		return { knowable = false, comingN = 0 };
	end
	local rev = c.statsRev;
	local seenN = #w.seen;
	local p = w._plan;
	if p ~= nil and p.rev == rev and p.playing == w.playing and p.seenN == seenN then
		return p;
	end
	local playTime = nil;
	if w.playing ~= nil then
		playTime = c.seatTime(w.playing);
		if playTime == nil then
			p = { rev = rev, playing = w.playing, seenN = seenN, knowable = false, comingN = #c.toCome(w) };
			w._plan = p;
			return p;
		end
	end
	local coming = c.toCome(w);
	local firstGap, afterPlay = 0, 0;
	for i, seat in ipairs(coming) do
		local seconds = c.seatTime(seat);
		if seconds == nil then
			p = { rev = rev, playing = w.playing, seenN = seenN, knowable = false, comingN = #coming };
			w._plan = p;
			return p;
		end
		local gap = c.gapTime(seat);
		if i == 1 and w.playing == nil then
			firstGap = gap;
			afterPlay = afterPlay + seconds;
		else
			afterPlay = afterPlay + gap + seconds;
		end
	end
	local tail = c.typical(c.tailTimes[w.seat]) or 0;
	p = { rev = rev, playing = w.playing, seenN = seenN, knowable = true,
		playTime = playTime, firstGap = firstGap, afterPlay = afterPlay,
		tail = tail, comingN = #coming };
	w._plan = p;
	return p;
end
function CivvisHotseatCover.remaining(w, useCache)
	local c = CivvisHotseatCover;
	if w == nil or w.seat == nil then return nil, false; end
	local since = w.elapsed - (w.mark or 0);
	if useCache then
		local p = c.waitPlan(w);
		if not p.knowable then return nil, false; end
		if w.playing == nil and p.comingN == 0 then
			return math.max(p.tail - since, 0), true;
		end
		local left = 0;
		if p.playTime ~= nil then
			left = math.max(p.playTime - since, 0);
		elseif p.comingN > 0 then
			left = math.max(p.firstGap - since, 0);
		end
		return left + p.afterPlay + p.tail, false;
	end
	local left = 0;
	if w.playing ~= nil then
		local seconds = c.seatTime(w.playing);
		if seconds == nil then return nil, false; end
		left = math.max(seconds - since, 0);
	end
	local coming = c.toCome(w);
	for i, seat in ipairs(coming) do
		local seconds = c.seatTime(seat);
		if seconds == nil then return nil, false; end
		local gap = c.gapTime(seat);
		if i == 1 and w.playing == nil then gap = math.max(gap - since, 0); end
		left = left + gap + seconds;
	end
	local tail = c.typical(c.tailTimes[w.seat]) or 0;
	if w.playing == nil and #coming == 0 then
		return math.max(tail - since, 0), true;
	end
	return left + tail, false;
end
-- ★ A SEAT THAT RUNS FAR OVER SAYS SO. A seat that runs over holds the count
-- at what comes after it, which is right for a second or two and a lie for a
-- minute: confirm-deals-1210Z seat 1 turn 14 played 64.4 s (its order queue
-- held to the floor) under "1 of 5, about 4 s" (the lift record: `said` 4.2 as
-- that seat began, `took` 1:64.14) and a bar creeping to the end.
-- So a seat playing `HotseatCoverSlowSeconds` (10) and at least twice its
-- usual turn (any time at all with none on record) is "taking longer than
-- usual" until it ends; the bar keeps its rule (only forward, never full) and
-- the count comes back with the next seat. Tonight's 2,963 CIVVIS seat-turns
-- in 65 hot seat games: median 0.6 s, p99 2.8 s, every one but that one under
-- 10 s (the longest 9.2 s, a 30-tick queue hold since released earlier).
function CivvisHotseatCover.slow(w, useCache)
	local c = CivvisHotseatCover;
	if w == nil or w.playing == nil or w.mark == nil then return false; end
	local since = w.elapsed - w.mark;
	if since < c.seconds("HotseatCoverSlowSeconds", 10) then return false; end
	local usual = useCache and c.waitPlan(w).playTime or c.seatTime(w.playing);
	return usual == nil or since >= 2 * usual;
end
function CivvisHotseatCover.timeLeft(left, last)
	if type(left) ~= "number" then return ""; end
	-- "Any moment now" only once no seat is playing or still to come.
	if left <= 0.5 and last then return "Any moment now"; end
	local seconds = math.max(math.ceil(left), 1);
	if seconds < 60 then return string.format("About %d s", seconds); end
	return string.format("About %d min %02d s", math.floor(seconds / 60), seconds % 60);
end
-- The line under the bar: "3 of 5, about 6 s" while a seat plays or is to come.
function CivvisHotseatCover.waitLine(w, left, last, useCache)
	local c = CivvisHotseatCover;
	if c.slow(w, useCache) then
		if w.seat == nil or #w.seen == 0 then return "Taking longer than usual"; end
		local comingN = useCache and c.waitPlan(w).comingN or #c.toCome(w);
		return string.format("%d of %d, taking longer than usual", #w.seen, #w.seen + comingN);
	end
	local text = c.timeLeft(left, last);
	if w.seat == nil or last or #w.seen == 0 then return text; end
	local comingN = useCache and c.waitPlan(w).comingN or #c.toCome(w);
	local count = string.format("%d of %d", #w.seen, #w.seen + comingN);
	if text == "" then return count; end
	return count .. ", " .. text:gsub("^About", "about");
end
-- A wait begins. `seat` is the person whose turn just ended (timed from its
-- start); nil for one joined part-way (a load, or after the cover stood
-- aside), which counts nothing down: a sweep.
function CivvisHotseatCover.startWait(seat)
	local c = CivvisHotseatCover;
	c.wait = { seat = seat, elapsed = 0, at = c.clock(), timed = seat ~= nil,
		-- `mark`: when the stretch now running began (nil: not seen);
		-- `playing`: the CIVVIS seat whose turn it is; `seen`: every seat begun;
		-- `clean`: the game menu was not opened over the stretch now running.
		mark = seat ~= nil and 0 or nil, playing = nil, seen = {}, clean = true,
		shown = 0, shownAt = 0, said = {}, took = {},
		-- `slow`: each seat whose turn was shown as taking longer than usual.
		slow = {} };
	c.wait.estimate = c.remaining(c.wait);
	return c.wait;
end
-- The wait's clock, by the UI clock where it answers and the frame's own `dt`
-- where it does not; real seconds either way (`dt` comes from `tick` already
-- divided, the UI clock's step is divided here: see `scale`).
function CivvisHotseatCover.advance(dt)
	local c = CivvisHotseatCover;
	local w = c.wait;
	if w == nil then return nil; end
	local now = c.clock();
	local step = math.min(math.max(tonumber(dt) or 0, 0), 60);
	if now ~= nil and w.at ~= nil and now >= w.at and now - w.at < 600 then
		step = (now - w.at) / c.scale();
	end
	w.at = now;
	w.elapsed = w.elapsed + step;
	return w.elapsed;
end
-- A CIVVIS seat's turn begins under the cover (`Events.LocalPlayerTurnBegin`).
function CivvisHotseatCover.seatBegins(pid)
	local c = CivvisHotseatCover;
	local w = c.wait;
	if w == nil or pid == w.playing then return; end
	c.advance(0);
	if w.mark ~= nil and w.playing == nil and w.clean then
		c.note(c.gapTimes, pid, w.elapsed - w.mark);
	end
	w.playing, w.mark, w.clean = pid, w.elapsed, true;
	w.seen[#w.seen + 1] = pid;
	local left = c.remaining(w);
	w.said[#w.said + 1] = left and string.format("%.1f", left) or "-";
end
-- ...and ends (`Events.LocalPlayerTurnEnd`).
function CivvisHotseatCover.seatEnds(pid)
	local c = CivvisHotseatCover;
	local w = c.wait;
	if w == nil or pid ~= w.playing then return; end
	c.advance(0);
	local took = w.elapsed - w.mark;
	if w.clean then c.note(c.seatTimes, pid, took); end
	w.took[#w.took + 1] = string.format("%d:%.2f", pid, took);
	w.playing, w.mark, w.clean = nil, w.elapsed, true;
end
-- The wait is over. One that ran its course (their turn's end to the start of
-- their next) teaches the stretch after the last seat, and which seats play.
function CivvisHotseatCover.endWait(ranItsCourse)
	local c = CivvisHotseatCover;
	local w = c.wait;
	if w == nil then return nil; end
	c.advance(0);
	c.wait = nil;
	if ranItsCourse and w.seat ~= nil and w.playing == nil and #w.seen > 0 then
		if w.clean then c.note(c.tailTimes, w.seat, w.elapsed - w.mark); end
		c.lineups[w.seat] = w.seen;
		c.statsRev = c.statsRev + 1;
	end
	return w;
end
-- The bar and its line, every frame the cover is up.
function CivvisHotseatCover.showWait()
	local c = CivvisHotseatCover;
	local w = c.wait;
	local on = cfg.HotseatCoverTimer == true and w ~= nil;
	if on ~= c.waitOn then
		c.waitOn = on;
		pcall(function() Controls.Wait:SetHide(not on); end);
		pcall(function() Controls.Lines:CalculateSize(); end);
	end
	if not on then return nil; end
	local left, last = c.remaining(w, true);
	local share = nil;
	local width, offset = c.BAR / 5, 0;
	if left ~= nil then
		-- The share of the wait gone by, never full while it lasts. It only
		-- moves forward, and a step forward (a seat done early) is drawn over
		-- about a quarter of a second rather than in one frame.
		local whole = w.elapsed + left;
		local target = whole > 0 and math.min(w.elapsed / whole, 0.99) or 0.99;
		local step = math.max(w.elapsed - w.shownAt, 0);
		if target > w.shown then
			w.shown = w.shown + (target - w.shown) * math.min(step / 0.25, 1);
		end
		share = w.shown;
		width = math.max(share * c.BAR, 1);
	else
		-- Nothing to count with: a fifth of the track, there and back every 2.4 s.
		local phase = (w.elapsed % 2.4) / 1.2;
		if phase > 1 then phase = 2 - phase; end
		offset = phase * (c.BAR - width);
	end
	w.shownAt = w.elapsed;
	pcall(function()
		Controls.WaitFill:SetSizeX(math.floor(width + 0.5));
		Controls.WaitFill:SetOffsetX(math.floor(offset + 0.5));
	end);
	if w.playing ~= nil and w.slowFor ~= w.playing and c.slow(w, true) then
		w.slowFor = w.playing;
		w.slow[#w.slow + 1] = tostring(w.playing);
	end
	local text = c.waitLine(w, left, last, true);
	if text ~= c.waitText then
		c.waitText = text;
		pcall(function() Controls.WaitText:SetText(text); end);
	end
	return share;
end

-- ------------------------------------------------------------ left behind

-- ★ WHAT A CIVVIS TURN LEAVES FOR THE PERSON'S TURN. Two shipped panels keep
-- what they were given for the local player across a hotseat seat change, so
-- the person's turn began with a CIVVIS seat's things on screen:
--  * the status lines, Panels/StatusMessagePanel.lua. A gossip line goes at
--    the seat's end of turn (:317 `function OnLocalTurnEnd( a,b,c )` -> :320
--    `RemoveAllGossip();`), but the plain lines (combat and the like, :229
--    `function AddDefault( message, displayTime )`) stay their full time (:10
--    `local DEFAULT_TIME_TO_DISPLAY :number = 7;`, :254
--    `uiInstance.Anim:SetEndPauseTime( displayTime );`) and a gossip line
--    raised in the rollover after the last CIVVIS seat has no end of turn
--    after it. The last seconds of the last CIVVIS seats, read as "your ...".
--  * an emergency, DLC/Expansion2/UI/Additions/WorldCrisisPopup.lua: raised
--    on `Events.EmergencyAvailable` (:399) for whoever is local (:45
--    `local localPlayerID :number = Game.GetLocalPlayer();`) and queued
--    (:221 `UIManager:QueuePopup(ContextPtr, PopupPriority.Low, { DelayShow = true });`).
--    It is not a screen CivvisControlAutoClose.lua serves, so under the cover
--    it waits in the queue, and it opened on the person's turn with the CIVVIS
--    seat's view of the emergency; its OK then accepts it for whoever is
--    local (:287 `function Close()` -> :292
--    `UI.RequestPlayerOperation(Game.GetLocalPlayer(), PlayerOperations.ACCEPT_EMERGENCY, kParameters);`):
--    the person.
-- So as the person's turn begins, under the cover, the status lines on screen
-- are hidden (each comes back as its instance is reused, InstanceManager.lua:40)
-- and an emergency screen queued since their turn ended is taken off the
-- queue. Their own emergencies still reach them: their notification opens
-- the same screen for them (:404 `LuaEvents.NotificationPanel_EmergencyClicked`).
CivvisHotseatCover.HELD = { "WorldCrisisPopup" };
CivvisHotseatCover.LINES = { "/InGame/StatusMessagePanel/DefaultStack",
	"/InGame/StatusMessagePanel/GossipStack" };
-- Screen -> queued already when the person's turn ended (theirs, kept).
CivvisHotseatCover.held = {};
function CivvisHotseatCover.queued(name)
	local up, context = false, nil;
	pcall(function()
		context = ContextPtr:LookUpControl("/InGame/" .. name);
		up = context ~= nil and UIManager:IsInPopupQueue(context) == true;
	end);
	return up, context;
end
-- The person's turn ends: what of theirs is queued is theirs.
function CivvisHotseatCover.noteHeld()
	local c = CivvisHotseatCover;
	for _, name in ipairs(c.HELD) do c.held[name] = c.queued(name); end
end
-- The person's turn begins with the cover up over it.
function CivvisHotseatCover.leftBehind(pid)
	local c = CivvisHotseatCover;
	local dropped, lines = {}, 0;
	for _, name in ipairs(c.HELD) do
		local up, context = c.queued(name);
		if up and not c.held[name]
				and pcall(function() UIManager:DequeuePopup(context); end) then
			dropped[#dropped + 1] = name;
		end
	end
	for _, path in ipairs(c.LINES) do
		pcall(function()
			local stack = ContextPtr:LookUpControl(path);
			for _, line in ipairs(stack:GetChildren()) do
				if not line:IsHidden() then
					line:SetHide(true);
					lines = lines + 1;
				end
			end
		end);
	end
	if #dropped > 0 or lines > 0 then
		c.report("hotseat_left_behind", { { "player", pid }, { "turn", c.turn() },
			{ "dropped", table.concat(dropped, ",") }, { "lines", lines } });
	end
	return dropped, lines;
end

-- ------------------------------------------------------------ deal notes

-- ★ WHAT A CIVVIS SEAT DID WITH THE PERSON'S DEAL. A seat answers a deal the
-- person proposed on its own turn, under this cover, and nothing in the
-- shipped game says so to the person (a pending deal shows only to whoever
-- opens that leader's screen, DiplomacyDealView.lua:1145/:1172). The seat's
-- agent writes each answer it sent to a person into `ExposedMembers.
-- CivvisDealNotes` (CivvisControlAgent.lua `CivvisTrade.seatNote`), and the
-- newest one for this cover's person is put on it, one line, until their
-- next turn ends. Nothing else: no record of the deal's items is shown.
CivvisHotseatCover.NOTE_WORDS = {
	ACCEPT = "accepted your deal", REJECT = "turned down your deal",
	COUNTER = "answered your deal with one of its own", PROPOSE = "proposed a deal to you",
	WITHDRAW = "withdrew its deal" };
CivvisHotseatCover.noteSeen = 0;
CivvisHotseatCover.noteSeenBySeat = {};
CivvisHotseatCover.noteTarget = nil;
function CivvisHotseatCover.dealNote()
	local c = CivvisHotseatCover;
	local notes = nil;
	pcall(function() notes = ExposedMembers.CivvisDealNotes; end);
	if type(notes) ~= "table" then return nil; end
	-- In multi-human hotseat, scope deal notes strictly to the active viewing human
	-- so one human never sees or consumes another human's private deal response.
	local viewer = (c.glass and c.glass.seat) or (c.wait and c.wait.seat);
	if viewer == nil then
		local humans = cfg.HotseatHumanSeats or {};
		if #humans == 1 then viewer = tonumber(humans[1]); end
	end
	if viewer == nil then return nil; end
	local seen = c.noteSeenBySeat[viewer] or 0;
	if #(cfg.HotseatHumanSeats or {}) <= 1 and c.noteSeen > seen then seen = c.noteSeen; end
	local newest = nil;
	for _, note in ipairs(notes) do
		local n = type(note) == "table" and tonumber(note.n) or nil;
		if n ~= nil and n > seen and tonumber(note.to) == viewer and c.person(viewer) and c.NOTE_WORDS[note.verb] then
			newest = note;
		end
	end
	if newest == nil then return nil; end
	local latest = tonumber(newest.n);
	c.noteSeenBySeat[viewer] = latest;
	if latest > c.noteSeen then c.noteSeen = latest; end
	c.noteTarget = viewer;
	local text = string.format("%s %s.", c.seatName(tonumber(newest.seat)), c.NOTE_WORDS[newest.verb]);
	c.noteText = text;
	pcall(function() Controls.Note:SetText(text); end);
	pcall(function() Controls.Note:SetHide(false); end);
	pcall(function() Controls.Lines:CalculateSize(); end);
	c.report("hotseat_cover_deal_note", { { "seat", tonumber(newest.seat) }, { "to", tonumber(newest.to) },
		{ "verb", newest.verb }, { "deal_turn", tonumber(newest.turn) }, { "turn", c.turn() } });
	return text;
end
-- The person's turn ends: the note they had a turn to read goes.
function CivvisHotseatCover.clearNote()
	local c = CivvisHotseatCover;
	c.noteTarget = nil;
	if c.noteText == nil then return; end
	c.noteText = nil;
	pcall(function() Controls.Note:SetText(""); end);
	pcall(function() Controls.Note:SetHide(true); end);
end

-- --------------------------------------------------------------- see-through

-- ★★ THE PERSON KEEPS THEIR OWN MAP WHILE CIVVIS PLAYS (`HotseatSeeThrough`).
-- Asked for by the owner while playing (2026-11-27): "continue looking at my
-- civ and move the map around and just have the ai take its turn in the fog".
-- From the end of the person's turn to the start of their next the cover is
-- up as ever (same place in the queue, same clocks, same stand-asides, same
-- sound rule), but what it draws is one bar over the game's top bar; the rest
-- of the screen is the game's own map, made the person's:
--
--  * WHOSE FOG. In hotseat the map is drawn for the seat that is playing. The
--    engine keeps that as the "local observer", apart from the local player,
--    and the one call that sets it alone is the gameplay side's
--    (`PlayerManager.SetLocalObserverTo`, Debug/Map.ltp:54 "Set Observer To
--    Selected"); CivvisHotseatObserver.lua offers it through `ExposedMembers`.
--    Seen live 2026-11-28 (see-through-20261128T2226Z/evidence/still2 003-004):
--    the drawn fog, the minimap and the unit flags follow it at once, and the
--    UI-side `AutoplayManager.SetObserveAsPlayer` (Automation_StandardTests.lua:332)
--    does nothing outside autoplay. The engine puts the observer back to the
--    next seat at every seat change (evidence/turns/records.jsonl: `gobs` is
--    the next seat's by the time `LocalPlayerTurnEnd` is raised) and it then
--    holds for that seat's whole turn. So for the whole wait the gameplay
--    side is given the person's seat to keep (`hold`): it puts them back
--    itself at every moment of a turn it hears, before the UI is told of the
--    seat change at all. This side sets it again too, at each
--    `Events.LocalPlayerChanged`, turn begin and turn end, at every other
--    moment of a turn it hears, and on any frame the gameplay side reads
--    another seat (`glassCheck`; the record counts each). The UI's own
--    `Game.GetLocalObserver()` answers the local player throughout and is
--    not read here.
--  * THEIR CAMERA. The game moves the camera three ways during a CIVVIS
--    seat's turn, and each was seen live 2026-11-28 in 60 fps screen video
--    (see-through-20261128T2226Z/evidence):
--    (1) to every unit the turn selects. ActionPanel.lua selects the next
--    ready unit by itself (:643-648 `if ShouldUnitAutoSelect() then ...
--    UI.SelectClosestReadyUnit();`, and :661 "the app side UI manager will
--    cycle to the next unit"), and the camera follows the selection: with the
--    look-at point merely put back (`UI.LookAtPosition`) the screen sat on the
--    CIVVIS seats' units, a selection beam on bare parchment, for the whole
--    of every wait (on-6p-attempt1). So nothing is auto-selected while the
--    cover is see-through: the game's own switch for it is turned off for
--    that time (:657 `if (not UserConfiguration.IsAutoUnitCycle()) then
--    return false; end`) the way the Options screen sets it (Options.lua:245
--    `UserConfiguration.SetValue("AutoUnitCycle", Options.GetUserOption(
--    "Gameplay", "AutoUnitCycle"));`, which is also how it is put back: to
--    the person's saved choice, before their turn begins, and while the game
--    menu is open). CIVVIS's controller orders units by id and never reads
--    the selection.
--    (2) to the seat's own place at every seat change, at once, and (3)
--    wherever setting the observer puts it. `UI.FocusMap` every frame
--    (MinimapPanel.lua:863) did not hold against those: the camera only
--    eases back, and at five seat changes in a second it was away 45% of the
--    frames of a wait (trial-camera: 94-111 of ~210 frames in nine waits,
--    whatever `UI.SetLookAtTimeScale` was). Putting it on a PLOT at once did
--    (`snapTo` below): 4-5 frames of ~200 in three waits, single frames at a
--    seat change. So while nobody's hands are on it the camera is held on
--    the plot under the person's view, set again every frame and at every
--    turn event; the price is that the view settles on that plot's centre
--    once, as their turn ends (at most half a tile).
--  * THEIR HANDS. Nothing under the cover may be clicked (it is a CIVVIS
--    seat's game), so the cover moves the map itself: the wheel as
--    WorldInput.lua does (:1454-1465 `UI.SetMapZoom( newZoom, 0.0, 0.0 )`), a
--    left drag with its call (:520-526, :578 `UI.DragMap`), and the arrow keys
--    and the pointer on a screen edge (where the game's own edge panning is
--    on, EdgeScroll.lua:26) by moving its own focus at about a screen's width
--    a second (`UI.PanMap`, :309, did nothing from here in the first live
--    game: a held arrow key counted and the map stood still). While their
--    hands move it the focus follows them (`UI.FocusMap`); when they let go
--    it stays exactly there until the next turn event, which settles it on
--    the plot under it. Its input handler
--    takes the struct form for that (the wheel is only there,
--    WorldInput.lua:4245) and still consumes everything; Esc opens the game
--    menu as before. A Box that consumed the mouse would keep the clicks from
--    the handler (seen live: the probe's popup with one got no mouse message
--    at all), so over the map the cover has no control.
--  * WHAT IS NOT THE PERSON'S IS NOT DRAWN. The HUD groups (the shipped
--    InGame.lua:161 bulk-hide names them) would show the CIVVIS seat's
--    research, units, notifications and buttons, and the banners and flags
--    are built for the local player: they are kept hidden while the cover is
--    see-through, checked every frame (a screen CIVVIS raises can show them
--    again), and shown again as it comes down. So is every other layer the
--    map draws for the seat that is playing (resource icons, district icons,
--    plot buttons, tourism banners, map pins: `GLASS_HIDE`), and the groups a
--    closing screen shows again are also moved below the window
--    (`GLASS_OFFSTAGE`). The top bar stays (CIVVIS's
--    clock ticks in its context) under the cover's own bar. The shipped
--    hotseat backdrop's image is hidden too (it is opaque and comes up under
--    every hand-over). A screen a CIVVIS seat queues is drawn far below the
--    window (CivvisControlAutoClose.lua, `CivvisCoverQueue.stage`), and while
--    one of the screens that is no popup is up (the leader screens) the cover
--    is simply opaque again.
--  * WHAT IS THE PERSON'S IS (since 2026-12-08, `GLASS_VIEW`). Their own city
--    banners, unit flags, resource icons and map pins stay, drawn for their
--    seat by the shipped contexts behind CivvisHotseatView.lua, and so does
--    their minimap (the HUD's other panels hidden one by one). A layer whose
--    context does not say so stays hidden as above.
-- Without the key none of this runs and the cover is exactly as it was.
CivvisHotseatCover.glass = nil;  -- while see-through: the person's view and hands (glassUp)
-- Kept hidden while see-through. Containers and contexts by the paths the
-- shipped scripts use (InGame.xml: HUD, Screens, TopLevelHUD are InGame's own
-- groups; DiplomacyRibbon and PartialScreenHooks sit beside the top bar;
-- BannerAndFlags holds CityBannerManager and UnitFlagManager), and the
-- backdrop's one image (HotSeatBackground.xml:5), not its context: the script
-- queues the context again when it reads hidden (HotSeatBackground.lua:26).
CivvisHotseatCover.GLASS_HIDE = { "/InGame/HUD", "/InGame/TopLevelHUD", "/InGame/Screens",
	"/InGame/DiplomacyRibbon", "/InGame/PartialScreenHooks", "/InGame/BannerAndFlags",
	"/InGame/SelectedUnit", "/InGame/WorldViewPlotMessages",
	-- ★ EVERY OTHER LAYER THE MAP DRAWS FOR THE SEAT THAT IS PLAYING (the rest
	-- of InGame.xml:17-32 `WorldViewControls`). These read whose map it is on
	-- the UI side (WorldViewIconsManager.lua:369-370 `local eObserverID =
	-- Game.GetLocalObserver(); local pLocalPlayerVis = PlayerVisibilityManager.GetPlayerVisibility(eObserverID);`,
	-- rebuilt at every seat change, :859 `Events.LocalPlayerChanged.Add(OnLocalPlayerChanged)`),
	-- and on the UI side the observer is the local player whatever the drawn
	-- fog is (CivvisHotseatObserver.lua). So through a CIVVIS seat's turn the
	-- resource and improvement icons stood on every plot THAT seat has
	-- revealed: icons over the person's fog and over map they have never
	-- seen, moving on as its scouts did. The same for the district icons, the
	-- plot buttons, the tourism banners and the map pins, each built for
	-- `Game.GetLocalPlayer()`. Named one by one, not as their group: a
	-- screen's `BulkHide(false)` shows the groups again (InGame.lua:161-170)
	-- and leaves these alone.
	"/InGame/WorldViewIconsManager", "/InGame/DistrictPlotIconManager", "/InGame/PlotInfo",
	"/InGame/TourismBannerManager", "/InGame/MapPinManager", "/InGame/SelectedMapPinContainer",
	"/InGame/SelectedUnitContainer",
	-- Remaining PartialScreens children & NewTurnPanel (InGame.xml:47-58, :125) that
	-- can otherwise stay visible if triggered during a CIVVIS turn.
	"/InGame/NewTurnPanel", "/InGame/CityStates", "/InGame/EspionageOverview",
	"/InGame/WorldRankings", "/InGame/TradeOverview", "/InGame/ReportsList",
	"/InGame/ProductionManager", "/InGame/ProductionPanel",
	"/InGame/HotSeatBackground/HotseatBackground" };
-- ★ AND THE GROUPS ARE DRAWN WHERE NOBODY SEES THEM. A CIVVIS seat's screen
-- that closes shows the groups again (InGame.lua:161 `local kGroups:table =
-- {"WorldViewControls", "HUD", "PartialScreens", "Screens", "TopLevelHUD" };`,
-- :168-169 `elseif m_bulkHideTracker == 0 and isHide==false then
-- pContext:SetHide(false);`): a wonder, a natural wonder, a leader screen.
-- The cover hides them again on its next frame, and whatever was drawn in
-- between was that seat's minimap, research and notifications. So while the
-- cover is see-through these three are also moved far below the window (the
-- way CivvisControlAutoClose.lua stages a CIVVIS seat's popup): shown or not,
-- nothing of them is on the screen. `PartialScreens` is not one of them: the
-- top bar must stay where it ticks (the seat watch's clock), under the bar.
CivvisHotseatCover.GLASS_OFFSTAGE = { "/InGame/HUD", "/InGame/TopLevelHUD", "/InGame/Screens" };
CivvisHotseatCover.GLASS_FAR = 30000;
-- ★ EXCEPT THE PERSON'S OWN LAYERS (`publishView`, CivvisHotseatView.lua):
-- each of these stays on screen while the person's fog is held, when every
-- context it holds says it draws the held seat's map (`armed`). Flags can
-- also stay if the unarmed city layer is hidden separately (onlyUnitFlags).
CivvisHotseatCover.GLASS_VIEW = {
	["/InGame/BannerAndFlags"] = { "CityBannerManager", "UnitFlagManager" },
	["/InGame/WorldViewIconsManager"] = { "WorldViewIconsManager" },
	["/InGame/MapPinManager"] = { "MapPinManager" },
};
-- ★ AND THEIR MINIMAP. The minimap's picture is the engine's, drawn with the
-- observer's fog (the held seat's: see-through-20261128T2226Z still2), but it
-- sits in the HUD group with the panels that are the CIVVIS seat's (its
-- research, units, notifications). So while the fog is held the HUD's panels
-- are hidden and moved below the window ONE BY ONE, the minimap's panel left
-- where it is, and the group itself is not: a screen's bulk show (InGame.lua:161)
-- shows the group, not a panel hidden in it. Where the panels cannot be listed
-- (no `GetChildren`, no minimap among them) the group is hidden as before.
CivvisHotseatCover.GLASS_HUD = "/InGame/HUD";
CivvisHotseatCover.GLASS_MINIMAP = "MinimapPanel";
-- The held seat is the person this wait is for.
function CivvisHotseatCover.viewHeld()
	local c = CivvisHotseatCover;
	local g = c.glass;
	return g ~= nil and c.holding ~= nil and c.holding == g.seat and c.viewSeat == g.seat;
end
-- Every context of a `GLASS_VIEW` path draws the held seat's layers.
function CivvisHotseatCover.viewArmed(path)
	local names = CivvisHotseatCover.GLASS_VIEW[path];
	if names == nil then return false; end
	local armed = nil;
	pcall(function() armed = ExposedMembers.CivvisView.armed; end);
	if type(armed) ~= "table" then return false; end
	for _, name in ipairs(names) do
		if armed[name] ~= true then return false; end
	end
	return true;
end
-- A resumed game can have only UnitFlagManager armed. InGame.xml:21–24
-- puts the flags and banners in one container. Leave that container up
-- only if the sibling banners can be positively identified and hidden.
-- On unknown layouts or a refused hide the whole group stays covered.
function CivvisHotseatCover.onlyUnitFlags(g, path, hide)
	local ok, isolated = pcall(function()
		if ExposedMembers.CivvisView.armed.UnitFlagManager ~= true then return false; end
		if g.banner == nil then
			g.banner = false;
			local group = ContextPtr:LookUpControl(path);
			local children = group:GetChildren();
			if #children ~= 2 then return false; end
			local flags, banner = false, nil;
			for _, child in ipairs(children) do
				local id = child:GetID();
				if id == "UnitFlagManager" then flags = true;
				elseif id == "CityBannerManager" then banner = child; end
			end
			if flags and banner ~= nil then g.banner = banner; end
		end
		if not g.banner then return false; end
		hide(path .. "/CityBannerManager", g.banner);
		return g.banner:IsHidden() == true;
	end);
	return ok and isolated;
end
-- The HUD's panels but the minimap's, once a wait (false: not listable).
function CivvisHotseatCover.glassPanels(g)
	if g.panels ~= nil then return g.panels; end
	g.panels = false;
	pcall(function()
		local hud = ContextPtr:LookUpControl(CivvisHotseatCover.GLASS_HUD);
		local list, minimap = {}, false;
		for _, child in ipairs(hud:GetChildren()) do
			local id = nil;
			pcall(function() id = child:GetID(); end);
			if id == CivvisHotseatCover.GLASS_MINIMAP then minimap = true;
			else list[#list + 1] = { id = tostring(id), control = child }; end
		end
		if minimap and #list > 0 then g.panels = list; end
	end);
	return g.panels;
end
-- Screens that are no popup (nothing queues them, so nothing can draw them
-- elsewhere): opaque while one is up.
-- (The leader's own scene comes and goes with those two, LeaderScene.lua:121,
-- :139. And two of InGame.xml:105-110 `FakePopups` show themselves the same
-- way, with no queue: an artifact to choose, ChooseArtifact.lua:72
-- `ContextPtr:SetHide(false);`, and a caught spy's escape, EspionageEscape.lua:108.
-- A CIVVIS seat's used to be on the person's screen for as long as it was up.)
CivvisHotseatCover.GLASS_OPAQUE = { "/InGame/DiplomacyActionView", "/InGame/DiplomacyDealView",
	"/InGame/LeaderScene", "/InGame/ChooseArtifact", "/InGame/EspionageEscape",
	"/InGame/InGamePopup", "/InGame/UnitCaptured", "/InGame/DeclareWarPopup" };
-- WorldInput.lua:1455: one wheel click is 1% of the zoom range, times 6.
CivvisHotseatCover.GLASS_WHEEL = -((1.0 / 12000.0) * 6.0);
-- The pointer this close to an edge of the window pans (EdgeScroll.xml:5-8
-- gives its strips 2 px).
CivvisHotseatCover.GLASS_EDGE = 0.003;
-- A held arrow key or an edge moves the focus one screen's width in this many
-- seconds.
CivvisHotseatCover.GLASS_SCREEN_SECONDS = 1.2;

function CivvisHotseatCover.seeThrough()
	return CivvisHotseatCover.enabled() and cfg.HotseatSeeThrough == true;
end
-- Whose fog is drawn, by the gameplay side (CivvisHotseatObserver.lua).
function CivvisHotseatCover.observe(pid)
	local ok = false;
	pcall(function() ok = ExposedMembers.CivvisObserver.set(pid) == true; end);
	return ok;
end
function CivvisHotseatCover.observed()
	local seen = nil;
	pcall(function() seen = ExposedMembers.CivvisObserver.get(); end);
	return seen;
end
-- The seat the gameplay side keeps as the observer by itself, at every moment
-- of a turn it hears (CivvisHotseatObserver.lua `hold`); nil lets go.
function CivvisHotseatCover.observeHold(pid)
	local ok = false;
	pcall(function() ok = ExposedMembers.CivvisObserver.hold(pid) == true; end);
	return ok;
end
function CivvisHotseatCover.observeWaiting(on)
	pcall(function() ExposedMembers.CivvisObserver.waiting(on == true); end);
end
function CivvisHotseatCover.observeSweep(force)
	local swept = false;
	pcall(function() swept = ExposedMembers.CivvisObserver.sweep(force == true) == true; end);
	return swept;
end
-- How often it had to put the seat back, and at which moment last.
function CivvisHotseatCover.observeKept()
	local count, last, heard, refreshed, marks, echoes, capped = nil, nil, nil, nil, nil, nil, nil;
	pcall(function()
		count, last, heard, refreshed, marks, echoes, capped = ExposedMembers.CivvisObserver.kept();
	end);
	return tonumber(count) or 0, last, tonumber(refreshed) or 0, tonumber(marks) or 0,
		tonumber(echoes) or 0, tonumber(capped) or 0;
end
-- ★ WHOSE FOG THE GAMEPLAY SIDE KEEPS, AND FROM WHEN. The engine makes the
-- next seat the observer the moment a turn ends on ITS side, and the UI hears
-- of that end later (`gobs` is the next seat's by the time `LocalPlayerTurnEnd`
-- is raised): a hold that began as the cover came up began after the first
-- seat change of every wait. So the person is held from the start of their own
-- turn (it changes nothing then: the fog is theirs), through their end of
-- turn and every CIVVIS seat's, for as long as the wait is see-through.
-- Nobody is held while the cover is not see-through over another seat's
-- turn: it stood aside for a stall, the game was loaded part-way through a
-- wait, the harness is gone, the game is over. Then the fog is the playing
-- seat's own again at once, as the game ships. `HotseatSeeThroughHold = false`
-- holds nobody, ever: this side alone keeps the fog, as it did.
CivvisHotseatCover.holding = nil;  -- the seat named to the gameplay side
function CivvisHotseatCover.holdWanted()
	local c = CivvisHotseatCover;
	if not c.seeThrough() or cfg.HotseatSeeThroughHold == false or c.over then return nil; end
	if c.glass ~= nil then return c.glass.seat; end
	local pid = c.localPlayer();
	if c.person(pid) and c.harnessed(pid) then return pid; end
	return nil;
end
function CivvisHotseatCover.holdSync()
	local c = CivvisHotseatCover;
	local want = c.holdWanted();
	if want == c.holding then return want; end
	if want ~= nil and not c.observeHold(want) then want = nil; end
	if want == nil then
		c.observeHold(nil);
		-- Let go over another seat's turn: its own fog again.
		local pid, seen = c.localPlayer(), c.observed();
		if c.holding ~= nil and seen ~= nil and seen ~= pid then c.observe(pid); end
	end
	c.holding = want;
	c.publishView(want);
	return want;
end
-- ★ THE MAP'S OWN LAYERS ARE THE HELD SEAT'S TOO (CivvisHotseatView.lua). The
-- banners, flags, resource icons and map pins are built for the local player,
-- so through a CIVVIS seat's turn they were that seat's and were hidden
-- (`GLASS_HIDE`): the owner saw bare land through every wait, and asked
-- (2026-12-07) "ensure we can see our own map during hotseat playtesting".
-- Where the see-through wait is installed those four contexts run behind a
-- script that makes the local player THEIRS the seat whose fog is held: named
-- here, the moment the hold is (`publishView`), and nil as it is let go. The
-- contexts that report themselves armed are left on screen while it is held
-- (`GLASS_VIEW`); any other is hidden as before.
CivvisHotseatCover.viewSeat = nil;
function CivvisHotseatCover.publishView(seat)
	local c = CivvisHotseatCover;
	if seat == c.viewSeat then return false; end
	c.viewSeat = seat;
	pcall(function()
		ExposedMembers.CivvisView = ExposedMembers.CivvisView or {};
		ExposedMembers.CivvisView.seat = seat;
	end);
	pcall(function() LuaEvents.CivvisViewSeat(seat); end);
	return true;
end
function CivvisHotseatCover.lookAt()
	local wx, wy = nil, nil;
	pcall(function() wx, wy = UI.GetMapLookAtWorldTarget(); end);
	if type(wx) ~= "number" or type(wy) ~= "number" then return nil, nil; end
	return wx, wy;
end
function CivvisHotseatCover.pointer()
	local x, y = nil, nil;
	pcall(function() x, y = UIManager:GetNormalizedMousePos(); end);
	if type(x) ~= "number" or type(y) ~= "number" then return nil, nil; end
	return x, y;
end
-- The focus moved to a point, the way a drag on the minimap moves it
-- (MinimapPanel.lua:863): the camera eases there, so it follows their own pan
-- smoothly and holds a point it is already on.
function CivvisHotseatCover.focus(wx, wy)
	return pcall(function() UI.FocusMap(wx, wy); end);
end
-- The camera put on a plot AT ONCE (the form NaturalWonderPopup.lua:178 uses
-- when its camera animation has stopped: `UI.LookAtPlot(m_kCurrentPopup.plotx,
-- m_kCurrentPopup.ploty, 0.0, 0.0, true);`, the third argument the zoom as in
-- CameraManager.lua:48). The one call that beat the game's own camera moves
-- (the trial in the account above).
function CivvisHotseatCover.snapTo(px, py, zoom)
	return pcall(function() UI.LookAtPlot(px, py, zoom, 0.0, true); end);
end
-- The game's own auto-selection of the next ready unit: off (true when it was
-- on and is off now), and back to the person's saved choice (Options.lua:245).
function CivvisHotseatCover.cycleOff()
	local was = false;
	pcall(function() was = UserConfiguration.IsAutoUnitCycle() == true; end);
	if not was then return false; end
	return pcall(function() UserConfiguration.SetValue("AutoUnitCycle", 0); end);
end
function CivvisHotseatCover.cycleBack()
	return pcall(function()
		UserConfiguration.SetValue("AutoUnitCycle", Options.GetUserOption("Gameplay", "AutoUnitCycle"));
	end);
end
-- How far the focus goes in a second while they hold an arrow key or an edge:
-- the width of what is on screen (world units), over `GLASS_SCREEN_SECONDS`.
function CivvisHotseatCover.panSpeed()
	local width = nil;
	pcall(function()
		local left = UI.GetWorldFromNormalizedScreenPos_NoWrap(0.0, 0.5);
		local right = UI.GetWorldFromNormalizedScreenPos_NoWrap(1.0, 0.5);
		width = math.abs(right - left);
	end);
	if type(width) ~= "number" or width ~= width or width < 64 or width > 20000 then width = 1600; end
	return width / CivvisHotseatCover.GLASS_SCREEN_SECONDS;
end
-- Whether the pointer on a screen edge pans, by the game's own option
-- (EdgeScroll.lua:26 `UserConfiguration.IsEdgePanEnabled()`).
function CivvisHotseatCover.edgePan()
	local on = false;
	pcall(function() on = UserConfiguration.IsEdgePanEnabled() == true; end);
	return on;
end
-- The arrow keys (the shipped CameraPan actions' defaults), as { dx, dy }.
function CivvisHotseatCover.panKey(key)
	local step = nil;
	pcall(function()
		if key == Keys.VK_LEFT then step = { -1, 0 };
		elseif key == Keys.VK_RIGHT then step = { 1, 0 };
		elseif key == Keys.VK_UP then step = { 0, 1 };
		elseif key == Keys.VK_DOWN then step = { 0, -1 }; end
	end);
	return step;
end
-- The shade and the backdrop: drawn (and the mouse the shade's) or not.
function CivvisHotseatCover.glassShade(opaque)
	pcall(function() Controls.Shade:SetHide(not opaque); end);
	pcall(function() Controls.Backdrop:SetHide(not opaque); end);
end
-- See-through from here: `seat` is the person whose turn just ended.
function CivvisHotseatCover.glassUp(seat)
	local c = CivvisHotseatCover;
	if not c.seeThrough() or not c.up or c.glass ~= nil then return false; end
	local wx, wy = c.lookAt();
	local g = { seat = seat, wx = wx, wy = wy, keys = {}, drag = nil, edge = { 0, 0 },
		-- `exact`: the focus is the point (wx, wy), theirs; else the plot (px, py).
		exact = true, px = nil, py = nil, zoom = nil, snaps = 0, events = 0,
		opaque = false, controls = {}, hidden = {}, staged = {}, text = nil,
		set = 0, cycle = c.cycleOff(),
		-- The fog found another seat's between the turn events: by the frame's
		-- own look, and at a moment the UI heard (`glassCheck`).
		slips = { frame = 0, heard = 0 },
		-- What their hands did, for the record the cover leaves as it comes down.
		wheel = 0, drags = 0, pans = 0, clicks = 0, from = { wx = wx, wy = wy } };
	pcall(function() g.from.zoom = tonumber(UI.GetMapZoom()); end);
	g.zoom = g.from.zoom;
	c.glass = g;
	c.glassShade(false);
	pcall(function() Controls.Lines:SetHide(true); end);
	pcall(function() Controls.Hint:SetHide(true); end);
	pcall(function() Controls.Glass:SetHide(false); end);
	-- For the screens a CIVVIS seat queues from here on, and the hand-over
	-- (CivvisControlAutoClose.lua reads it as each is queued or gets input).
	pcall(function() ExposedMembers.CivvisCoverGlass = true; end);
	-- The gameplay side keeps the fog theirs by itself, at every moment of a
	-- turn it hears (CivvisHotseatObserver.lua `hold`): sync the hold BEFORE
	-- `glassEnforce` so `viewHeld()` is already true and armed layers stay up.
	g.requeued = c.requeued;
	local keptBefore, _, refreshed, marks, echoes, capped = c.observeKept();
	g.kept, g.refreshed, g.marks, g.echoes, g.capped = keptBefore, refreshed, marks, echoes, capped;
	g.hold = c.holdSync() == seat;
	c.observeWaiting(true);
	c.glassEnforce();
	c.glassText();
	-- The engine has made the next seat the observer by now (seen live: the
	-- gameplay side reads the next seat as `LocalPlayerTurnEnd` is raised).
	-- And the camera settles on the plot under their view.
	c.glassSeat();
	c.report("hotseat_see_through", { { "on", true }, { "player", seat }, { "turn", c.turn() },
		{ "wx", wx }, { "wy", wy }, { "zoom", g.from.zoom }, { "hold", g.hold == true },
		{ "at", c.clock() } });
	return true;
end
-- ...and back, on every way the cover comes down. A person's turn begins with
-- the map where their own hands left it (`view`, for `restoreView`); anyone
-- else's with the fog its own again.
function CivvisHotseatCover.glassDown(reason)
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return nil; end
	c.glass = nil;
	c.glassCycle(g, true);
	c.observeWaiting(false);
	pcall(function() ExposedMembers.CivvisCoverGlass = false; end);
	-- Every screen drawn out of sight comes back where it belongs, and armed
	-- map layers reconcile any flag/banner mismatch before control returns.
	pcall(function() LuaEvents.CivvisCoverGlass(false); end);
	local shown = 0;
	for key, control in pairs(g.hidden) do
		-- Only restore panels that were visible when the person's turn ended,
		-- not panels (e.g. CityPanel/UnitPanel) that popped up on a CIVVIS turn.
		if (g.restoreOnDown == nil or g.restoreOnDown[key])
				and pcall(function() control:SetHide(false); end) then
			shown = shown + 1;
		end
	end
	-- ...and the groups drawn below the window are on it again at their saved offsets.
	local unstaged = 0;
	for key, control in pairs(g.staged) do
		local ox, oy = 0, 0;
		if g.stagedOffsets ~= nil and g.stagedOffsets[key] ~= nil then
			ox, oy = g.stagedOffsets[key][1], g.stagedOffsets[key][2];
		end
		if control ~= false and pcall(function() control:SetOffsetVal(ox, oy); end) then
			unstaged = unstaged + 1;
		end
	end
	-- The gameplay side's own count, before the hold is looked at again
	-- (kept on into the person's turn, let go over anyone else's: `holdSync`).
	local kept, keptAt, refreshed, marks, echoes, capped = c.observeKept();
	c.holdSync();
	pcall(function() Controls.Glass:SetHide(true); end);
	pcall(function() Controls.Lines:SetHide(false); end);
	pcall(function() Controls.Hint:SetHide(false); end);
	c.glassShade(true);
	local pid = c.localPlayer();
	if not c.person(pid) then c.observe(pid); end
	c.report("hotseat_see_through", { { "on", false }, { "reason", reason }, { "player", pid },
		{ "turn", c.turn() }, { "wx", g.wx }, { "wy", g.wy }, { "px", g.px }, { "py", g.py },
		{ "zoom", g.zoom }, { "moved", g.moved == true }, { "zoomed", g.zoom ~= g.from.zoom },
		{ "cycle_off", g.cycle == true },
		{ "wheel", g.wheel }, { "drags", g.drags }, { "pans", g.pans }, { "clicks", g.clicks },
		{ "snaps", g.snaps }, { "turn_events", g.events }, { "observer_set", g.set },
		-- Whose fog: put back by the gameplay side itself (and at which moment
		-- last), and found another seat's from this side between the turn
		-- events, at a moment it heard or on a frame. A slip on a frame is a
		-- frame the person may have seen.
		{ "observer_hold", g.hold == true }, { "observer_kept", kept - (g.kept or 0) },
		{ "observer_kept_at", keptAt }, { "observer_heard", g.slips.heard },
		-- Which units: another seat's units the game began to draw where the
		-- person sees nothing, and how often it was told afresh for them.
		-- (`units_echoed`: units shown again by a refresh itself, not news;
		-- `units_capped`: refreshes not made, a seat's count spent.)
		{ "units_marked", marks - (g.marks or 0) }, { "units_refreshed", refreshed - (g.refreshed or 0) },
		{ "units_echoed", echoes - (g.echoes or 0) }, { "units_capped", capped - (g.capped or 0) },
		{ "observer_frames", g.slips.frame }, { "camera_frames", g.astray or 0 },
		-- A leader screen had turned the popup queue off (the cover with it).
		{ "queue_on", c.requeued - (g.requeued or 0) },
		-- The person's own layers left on screen (`GLASS_VIEW`; "HUD": the
		-- minimap, its panels hidden one by one), and how often each was built
		-- again or an event lowered (CivvisHotseatView.lua).
		{ "view_drawn", c.glassDrawn(g) }, { "view_counts", c.viewCounts() },
		{ "shown", shown }, { "unstaged", unstaged }, { "at", c.clock() } });
	return g;
end
-- The person's view as the see-through wait leaves it, in `saveView`'s shape
-- with the exact point beside the plot.
function CivvisHotseatCover.glassView()
	local g = CivvisHotseatCover.glass;
	if g == nil then return nil; end
	if not g.exact and g.px ~= nil then return { x = g.px, y = g.py, zoom = g.zoom }; end
	if g.wx == nil then return nil; end
	local view = { wx = g.wx, wy = g.wy, zoom = g.zoom };
	pcall(function() view.x, view.y = UI.GetPlotCoordFromWorld(g.wx, g.wy); end);
	return view;
end
-- The camera on the plot under their view, at once, and held there from here
-- (until their hands move it).
function CivvisHotseatCover.glassSettle()
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return false; end
	if g.exact or g.px == nil then
		if g.wx == nil then return false; end
		local px, py = nil, nil;
		pcall(function() px, py = UI.GetPlotCoordFromWorld(g.wx, g.wy); end);
		if type(px) ~= "number" or type(py) ~= "number" then return false; end
		g.px, g.py, g.exact = px, py, false;
		-- The point is that plot's centre from here (their next pan starts on it).
		pcall(function()
			local wx, wy = UI.GridToWorld(px, py);
			if type(wx) == "number" and type(wy) == "number" then g.wx, g.wy = wx, wy; end
		end);
	end
	g.snaps = g.snaps + 1;
	return c.snapTo(g.px, g.py, g.zoom);
end
-- Everything on the list hidden, every frame: what was showing is remembered
-- and shown again by `glassDown`.
function CivvisHotseatCover.glassEnforce()
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return 0; end
	local count = 0;
	-- The person's own layers and minimap stay while their fog is held
	-- (`GLASS_VIEW`, `GLASS_HUD`); a group hidden once in a wait stays hidden
	-- until it ends.
	local held = c.viewHeld();
	local panels = held and g.hidden[c.GLASS_HUD] == nil and c.glassPanels(g) or false;
	g.drawn = g.drawn or {};
	local firstPass = g.restoreOnDown == nil;
	if firstPass then g.restoreOnDown = {}; end
	local function hide(key, control)
		if control ~= nil and not control:IsHidden() then
			control:SetHide(true);
			g.hidden[key] = control;
			if firstPass then g.restoreOnDown[key] = true; end
			count = count + 1;
		end
	end
	for _, path in ipairs(c.GLASS_HIDE) do
		if held and g.hidden[path] == nil and c.viewArmed(path) then
			g.drawn[path] = true;
		elseif held and path == "/InGame/BannerAndFlags" and g.hidden[path] == nil
				and c.onlyUnitFlags(g, path, hide) then
			g.drawn[path] = "UnitFlagManager";
		elseif path == c.GLASS_HUD and panels then
			g.drawn[path] = true;
			for _, panel in ipairs(panels) do
				pcall(hide, c.GLASS_HUD .. "/" .. panel.id, panel.control);
			end
		else
			g.drawn[path] = nil;
			pcall(function()
				local control = g.controls[path];
				if control == nil then
					control = ContextPtr:LookUpControl(path);
					g.controls[path] = control;
				end
				hide(path, control);
			end);
		end
	end
	-- The groups a screen's own bulk show can bring back: below the window,
	-- once (`false`: a control that would not move is not asked again).
	g.stagedOffsets = g.stagedOffsets or {};
	local function stage(key, find)
		if g.staged[key] ~= nil then return; end
		g.staged[key] = false;
		pcall(function()
			local control = find();
			if control ~= nil then
				local ox, oy = 0, 0;
				pcall(function()
					if type(control.GetOffsetX) == "function" and type(control.GetOffsetY) == "function" then
						ox = tonumber(control:GetOffsetX()) or 0;
						oy = tonumber(control:GetOffsetY()) or 0;
					end
				end);
				g.stagedOffsets[key] = { ox, oy };
				control:SetOffsetVal(ox, c.GLASS_FAR);
				g.staged[key] = control;
			end
		end);
	end
	for _, path in ipairs(c.GLASS_OFFSTAGE) do
		if path == c.GLASS_HUD and panels and g.staged[path] == nil then
			-- (Each panel instead: the minimap's stays where it is.)
			for _, panel in ipairs(panels) do
				stage(c.GLASS_HUD .. "/" .. panel.id, function() return panel.control; end);
			end
		else
			stage(path, function() return g.controls[path] or ContextPtr:LookUpControl(path); end);
		end
	end
	return count;
end
-- Which of the person's own layers were left on screen in a wait, by name.
function CivvisHotseatCover.glassDrawn(g)
	local names = {};
	for _, path in ipairs(CivvisHotseatCover.GLASS_HIDE) do
		if g ~= nil and g.drawn ~= nil and g.drawn[path] then
			names[#names + 1] = g.drawn[path] == true and (path:match("([^/]+)$") or path) or g.drawn[path];
		end
	end
	return table.concat(names, "+");
end
-- Per view context: built again, seat changes let pass, events lowered, dropped.
function CivvisHotseatCover.viewCounts()
	local parts = {};
	pcall(function()
		local names = {};
		for name in pairs(ExposedMembers.CivvisView.counts) do names[#names + 1] = name; end
		table.sort(names);
		for _, name in ipairs(names) do
			local built, passed, lowered, dropped, steady = ExposedMembers.CivvisView.counts[name]();
			parts[#parts + 1] = name .. ":" .. tostring(built) .. "/" .. tostring(passed) .. "/"
				.. tostring(lowered) .. "/" .. tostring(dropped)
				.. (name == "UnitFlagManager" and steady ~= nil and ("/" .. tostring(steady)) or "");
		end
	end);
	return table.concat(parts, " ");
end
-- A screen that cannot be drawn elsewhere is up.
function CivvisHotseatCover.glassBlocked()
	local blocked = false;
	for _, path in ipairs(CivvisHotseatCover.GLASS_OPAQUE) do
		pcall(function()
			local screen = CivvisHotseatCover.lookup(path);
			if screen ~= nil and not screen:IsHidden() then blocked = true; end
		end);
	end
	return blocked;
end
-- The one line on the bar: what the opaque cover says in its middle.
function CivvisHotseatCover.glassText()
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return nil; end
	local text = "CIVVIS is taking its turn";
	local detail = c.detail(c.localPlayer());
	if detail ~= "" then text = text .. ": " .. detail; end
	if cfg.HotseatCoverTimer == true and type(c.waitText) == "string" and c.waitText ~= "" then
		text = text .. ". " .. c.waitText;
	end
	if c.noteText ~= nil then text = text .. ". " .. c.noteText; else text = text .. "."; end
	text = text .. " Esc opens the game menu";
	if text ~= g.text then
		g.text = text;
		pcall(function() Controls.GlassText:SetText(text); end);
	end
	return text;
end
-- The game's auto-selection, off while the wait is see-through and the game
-- menu is closed (`back`: on again, for good or while the menu is open, whose
-- Options screen reads and can save it).
function CivvisHotseatCover.glassCycle(g, back)
	if g == nil or g.cycle ~= true then return; end
	if back and not g.cycleBack then
		g.cycleBack = CivvisHotseatCover.cycleBack();
	elseif not back and g.cycleBack then
		g.cycleBack = false;
		CivvisHotseatCover.cycleOff();
	end
end
-- Which way they hold the map now: the arrow keys held, added up
-- (WorldInput.lua:299-309 adds its keys up the same way), and the edge the
-- pointer is on.
function CivvisHotseatCover.glassHeld()
	local g = CivvisHotseatCover.glass;
	if g == nil then return 0, 0; end
	local x, y = g.edge[1], g.edge[2];
	for _, step in pairs(g.keys) do x, y = x + step[1], y + step[2]; end
	return math.max(-1, math.min(1, x)), math.max(-1, math.min(1, y));
end
-- Their hands are off: nothing held, nothing dragged (a screen over the cover,
-- the game menu or a leader screen, takes the release of a key or a button).
function CivvisHotseatCover.glassRelease()
	local g = CivvisHotseatCover.glass;
	if g == nil then return; end
	g.keys, g.drag, g.edge = {}, nil, { 0, 0 };
end
-- A turn ended, the seat changed, or its turn began: the fog is the person's
-- again, and the camera, which the game moves at these moments, is on their
-- plot again at once. The gameplay side is asked at these moments, at every
-- other moment of a turn the UI hears, and on every frame (`glassCheck`).
-- Before the person's own turn the game's auto-selection is theirs again, so
-- their first unit is selected for them as ever.
function CivvisHotseatCover.glassSeat(routine)
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return false; end
	-- (`away`: a CIVVIS seat has been the local player since their turn ended,
	-- so the local player being theirs again means their turn is next.)
	if c.localPlayer() ~= g.seat then
		g.away = true;
	elseif g.away then
		c.glassCycle(g, true);
	end
	local set = false;
	if c.observed() ~= g.seat then
		set = true;
		if c.observe(g.seat) then g.set = g.set + 1; end
	end
	if routine == true and not set then return false; end
	if routine ~= true then g.events = g.events + 1; end
	if g.drag ~= nil then
		-- Their drag is the game's own call: made again from where it began.
		local d = g.drag;
		local x, y = c.pointer();
		pcall(function() UI.FocusMap(d.fx, d.fy); end);
		pcall(function() UI.DragMap(x, y, d.wx, d.wy, d.fx, d.fy); end);
	else
		c.glassSettle();
	end
	return set;
end
-- ★ BETWEEN THE TURN EVENTS THE FOG IS LOOKED AT ON EVERY FRAME, and at every
-- moment of a turn the UI hears (`arm`). It used to be four times a second: a
-- seat's observer the engine set between two turn events stood for up to a
-- quarter of a second, that seat's whole map on the person's screen. One
-- function of another script, called across, and one comparison. (`where`:
-- "frame" from the cover's own frame, "heard" from an event.) Nothing to
-- look at without the gameplay script.
function CivvisHotseatCover.glassCheck(where)
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return false; end
	local seen = c.observed();
	if seen == nil or seen == g.seat then return false; end
	g.slips[where] = (g.slips[where] or 0) + 1;
	return c.glassSeat(true);
end
-- ★ A LEADER SCREEN TURNS THE POPUP QUEUE OFF, AND THE COVER IS A POPUP. The
-- leader's scene does it as it opens (LeaderScene.lua:131-133 `if (m_isTutorial
-- == false and not liteMode) then UIManager:DisablePopupQueue( true );`) and
-- puts it back as it closes (:141), and with the queue off no queued popup is
-- drawn: the cover is gone, bar and all, for as long as the scene is up. So a
-- CIVVIS seat that met another seat stood on the person's screen with the
-- leader it met and its intel report, exactly where the cover was to be
-- opaque (`GLASS_OPAQUE`). Seen live 2026-12-05, st-bench-20261206h turn 18:
-- two meetings in one wait, 12 frames and 8 frames, the leader drawn between
-- a first and a last frame of the opaque cover; and st-bench-20261206i, seven
-- leader screens opened each way: the leader in every frame with nothing
-- done, the opaque cover in every frame with the queue put back on (showing
-- this context again, `ContextPtr:SetHide(false)`, does nothing while the
-- queue is off). The queue's switch is a plain one, not a count
-- (`UIManager:IsPopupQueueDisabled()` after on, on, off reads off), so the
-- scene's own "on again" as it closes changes nothing. While the cover is up the queue is put back on
-- at once: from the scene's own signal (DiplomacyActionView.lua:2905
-- `LuaEvents.DiploScene_SceneOpened(ms_SelectedPlayerID, m_LiteMode);`; this
-- context loads after the scene's, so it answers after the scene's own call,
-- before a frame is drawn), and looked at again on every frame and at every
-- turn moment the cover hears. Nothing is lost by it: the queue is off to
-- keep popups from a diplomacy screen, a CIVVIS seat's popups are drawn below
-- the window while the cover is up (CivvisControlAutoClose.lua), and the
-- cover is never up over a screen of the person's own.
CivvisHotseatCover.requeued = 0;
function CivvisHotseatCover.queueOn(where)
	local c = CivvisHotseatCover;
	if not c.up then return false; end
	local off = false;
	pcall(function() off = UIManager:IsPopupQueueDisabled() == true; end);
	if not off then return false; end
	pcall(function() UIManager:DisablePopupQueue(false); end);
	c.requeued = c.requeued + 1;
	return true;
end
-- The camera moved, or the hand-over's frame ran: on their plot again, unless
-- their hands are on it. (`holding`: the hold itself moves the camera.)
function CivvisHotseatCover.glassHold()
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil or g.holding or g.exact or g.px == nil or g.drag ~= nil then return false; end
	local hx, hy = c.glassHeld();
	if hx ~= 0 or hy ~= 0 then return false; end
	g.holding = true;
	c.snapTo(g.px, g.py, g.zoom);
	g.holding = false;
	return true;
end
-- Every frame the cover is see-through.
function CivvisHotseatCover.glassTick(dt)
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil then return; end
	c.glassEnforce();
	c.glassCheck("frame");
	-- For the record: a frame that began with the camera more than a plot off
	-- the plot it is held on (the game moved it since the last frame's hold).
	-- By plots, not world units: on a map that wraps, the world point of a
	-- plot beside the seam reads a whole map away (seen live 2026-12-05, a
	-- camera held on x 4: every frame counted).
	if not g.exact and g.px ~= nil and g.drag == nil then
		local ax, ay = c.lookAt();
		local qx, qy, wide = nil, nil, nil;
		if ax ~= nil then
			pcall(function() qx, qy = UI.GetPlotCoordFromWorld(ax, ay); end);
			pcall(function() wide = Map.GetGridSize(); end);
		end
		if type(qx) == "number" and type(qy) == "number" then
			local dx = math.abs(qx - g.px);
			if type(wide) == "number" and wide > 0 then dx = math.min(dx % wide, wide - dx % wide); end
			if dx > 1 or math.abs(qy - g.py) > 1 then g.astray = (g.astray or 0) + 1; end
		end
	end
	local blocked = c.glassBlocked();
	if blocked ~= g.opaque then
		g.opaque = blocked;
		c.glassShade(blocked);
		if blocked then c.glassRelease(); end
	end
	local menu = c.menuUp();
	if menu ~= g.menu then
		g.menu = menu;
		if menu then c.glassRelease(); end
		-- Over the game menu the option is the person's own (its Options screen).
		c.glassCycle(g, menu or (g.away == true and c.localPlayer() == g.seat));
	end
	c.glassText();
	-- A drag is the game's own call, made as the pointer moves: its point is
	-- theirs. (A button merely held down moves nothing and is no drag yet.)
	if g.drag ~= nil and g.drag.moved then
		local wx, wy = c.lookAt();
		if wx ~= nil then g.wx, g.wy, g.exact = wx, wy, true; end
		return;
	end
	-- The pointer on a screen edge, where the game's own edge panning is on.
	local px, py = c.pointer();
	g.edge = { 0, 0 };
	if px ~= nil and not g.opaque and not menu and c.edgePan() then
		if px <= c.GLASS_EDGE then g.edge[1] = -1; elseif px >= 1 - c.GLASS_EDGE then g.edge[1] = 1; end
		if py <= c.GLASS_EDGE then g.edge[2] = 1; elseif py >= 1 - c.GLASS_EDGE then g.edge[2] = -1; end
	end
	local hx, hy = c.glassHeld();
	if hx ~= 0 or hy ~= 0 then
		-- Their pan: on from the point it is held at, at a screen's width a second.
		local ax, ay = c.lookAt();
		if g.wx == nil then g.wx, g.wy = ax, ay; end
		if g.wx == nil then return; end
		local speed = c.panSpeed();
		local step = speed * dt;
		-- The game does not let the camera past the edge of the map it shows:
		-- when the camera is left well BEHIND the focus asked for, the way they
		-- are going (what it reads trails a frame, which is not that; a camera
		-- the game moved somewhere else is not that either), the focus is where
		-- the camera is.
		if g.exact and ax ~= nil then
			local slack = 2 * step + 96;
			if hx ~= 0 and (g.wx - ax) * hx > slack and math.abs(ay - g.wy) <= slack then g.wx = ax; end
			if hy ~= 0 and (g.wy - ay) * hy > slack and math.abs(ax - g.wx) <= slack then g.wy = ay; end
		end
		g.exact = true;
		g.wx, g.wy = g.wx + hx * step, g.wy + hy * step;
		g.moved = true;
		c.focus(g.wx, g.wy);
		return;
	end
	-- Nobody's hands on it: held. On their plot at once, or (after their own
	-- pan or drag, until the next turn event) on the very point they left it.
	if g.exact then
		if g.wx ~= nil then c.focus(g.wx, g.wy); end
	elseif g.px ~= nil then
		c.snapTo(g.px, g.py, g.zoom);
	end
end
-- Their input while the cover is see-through (the struct form, as
-- WorldInput.lua:3596 `OnInputHandler( pInputStruct:table )`). The cover has
-- consumed it already.
function CivvisHotseatCover.glassInput(msg, key, input)
	local c = CivvisHotseatCover;
	local g = c.glass;
	if g == nil or g.opaque or type(MouseEvents) ~= "table" then return; end
	if msg == MouseEvents.MouseWheel then
		local wheel = 0;
		pcall(function() wheel = tonumber(input:GetWheel()) or 0; end);
		-- The zoom they want, kept: the held camera is put on it every frame.
		local zoom = (g.zoom or 0.5) + wheel * c.GLASS_WHEEL;
		g.zoom = math.max(0, math.min(1, zoom));
		pcall(function() UI.SetMapZoom(g.zoom, 0.0, 0.0); end);
		g.wheel = g.wheel + 1;
	elseif msg == MouseEvents.LButtonDown then
		local x, y = c.pointer();
		g.clicks = g.clicks + 1;
		pcall(function()
			-- (The focus the cover holds, not what the game reads a frame late.)
			local fx, fy = g.wx, g.wy;
			if fx == nil then fx, fy = UI.GetMapLookAtWorldTarget(); end
			local wx, wy = UI.GetWorldFromNormalizedScreenPos_NoWrap(x, y);
			g.drag = { fx = fx, fy = fy, wx = wx, wy = wy, moved = false };
		end);
	elseif msg == MouseEvents.MouseMove then
		local d = g.drag;
		if d ~= nil then
			local x, y = c.pointer();
			pcall(function() UI.DragMap(x, y, d.wx, d.wy, d.fx, d.fy); end);
			if not d.moved then
				d.moved = true;
				g.drags, g.moved = g.drags + 1, true;
			end
			-- Theirs at once: the frame's own reading follows.
			local wx, wy = c.lookAt();
			if wx ~= nil then g.wx, g.wy, g.exact = wx, wy, true; end
		end
	elseif msg == MouseEvents.LButtonUp then
		g.drag = nil;
	elseif msg == KeyEvents.KeyDown or msg == KeyEvents.KeyUp then
		local step = c.panKey(key);
		if step ~= nil then
			if msg == KeyEvents.KeyDown and g.keys[key] == nil then g.pans = g.pans + 1; end
			g.keys[key] = msg == KeyEvents.KeyDown and step or nil;
		end
	end
end
-- The struct handler's entry: Esc as ever (`onInput`), then their hands.
function CivvisHotseatCover.onGlassInput(input)
	local c = CivvisHotseatCover;
	local msg, key = nil, nil;
	pcall(function() msg = input:GetMessageType(); end);
	if msg == KeyEvents.KeyUp or msg == KeyEvents.KeyDown then
		pcall(function() key = input:GetKey(); end);
	end
	c.onInput(msg, key);
	pcall(c.glassInput, msg, key, input);
	return true;
end

-- ------------------------------------------------------------------ events

-- ★★★ A TURN HANDED BACK (CivvisControlAutoClose.lua `CivvisHotseatScreen.onBuild`
-- has the whole account): the engine gives a seat its turn back after its end
-- when a unit's walk ends short with movement left, and the same seat's
-- turn begins again with no other seat's begin between. The hand-over is not
-- built again for it and the game is not paused (`HotseatReturnedTurn`, a
-- diagnostic for crash check games only, else "safe"), so for a person's
-- seat the cover simply lifts and their turn goes on: no second hand-over,
-- no backstop press (`nudge`), the camera left where it is (the cover was up
-- for a moment and they did not move it), the sound theirs. A CIVVIS seat's
-- turn stays covered, as any CIVVIS turn.
CivvisHotseatCover.ended = nil;     -- seat:turn of the last turn end, until another begin
CivvisHotseatCover.returned = nil;  -- seat:turn handed back
function CivvisHotseatCover.safeReturn()
	local mode = cfg.HotseatReturnedTurn;
	return mode ~= "legacy" and mode ~= "press";
end
function CivvisHotseatCover.handedBack(pid)
	local c = CivvisHotseatCover;
	local key = c.keyFor(pid);
	local back = c.ended == key;
	c.ended = nil;
	if back then c.returned = key; end
	return back;
end
function CivvisHotseatCover.onTurnEnd()
	local pid = CivvisHotseatCover.localPlayer();
	CivvisHotseatCover.ended = CivvisHotseatCover.keyFor(pid);
	CivvisHotseatCover.theirTurn = false;
	CivvisHotseatCover.lingered = 0;
	if CivvisHotseatCover.person(pid) and CivvisHotseatCover.viewKept() then
		CivvisHotseatCover.saveView(pid);
	end
	if CivvisHotseatCover.person(pid) and CivvisHotseatCover.enabled() then
		CivvisHotseatCover.noteHeld();
		CivvisHotseatCover.clearNote();
	end
	if CivvisHotseatCover.civvis(pid) then CivvisHotseatCover.seatEnds(pid); end
	if CivvisHotseatCover.raise("turn_end", true) and CivvisHotseatCover.person(pid) then
		-- The wait for their next turn starts here, whole.
		CivvisHotseatCover.startWait(pid);
		CivvisHotseatCover.showWait();
		-- ...and with `HotseatSeeThrough`, on their own map.
		CivvisHotseatCover.glassUp(pid);
	end
	-- (See-through: by now the engine has made the next seat the observer.)
	CivvisHotseatCover.holdSync();
	CivvisHotseatCover.glassSeat();
end
function CivvisHotseatCover.onTurnBegin()
	local pid = CivvisHotseatCover.localPlayer();
	CivvisHotseatCover.theirTurn = CivvisHotseatCover.person(pid);
	-- Multi-human hotseat: tear down a previous person's see-through glass
	-- before syncing the fog hold so another human never inherits their map.
	if CivvisHotseatCover.person(pid) and CivvisHotseatCover.glass ~= nil
			and CivvisHotseatCover.glass.seat ~= pid then
		CivvisHotseatCover.glassDown("other_person");
	end
	-- (See-through: the fog is the person's for this seat's turn too, and
	-- held for them from the start of their own. If any fogged opponent unit
	-- remained pending, capped, or slipped during the wait, sweep once while
	-- the cover is still up and holding the camera.)
	CivvisHotseatCover.holdSync();
	if CivvisHotseatCover.person(pid) and CivvisHotseatCover.glass ~= nil then
		local slips = CivvisHotseatCover.glass.slips;
		CivvisHotseatCover.observeSweep(slips ~= nil and (slips.frame or 0) > 0);
	end
	CivvisHotseatCover.glassSeat();
	local back = CivvisHotseatCover.handedBack(pid);
	-- A person's turn begins at scale 1 (a test stub's too: it stands in for them).
	if CivvisHotseatCover.person(pid) or CivvisHotseatCover.listed(cfg.HotseatStubSeats, pid) then
		CivvisHotseatCover.resetScale("person_turn_begin");
	end
	if back and CivvisHotseatCover.person(pid) and CivvisHotseatCover.safeReturn() then
		CivvisHotseatCover.report("hotseat_cover_returned", { { "player", pid },
			{ "turn", CivvisHotseatCover.turn() }, { "up", CivvisHotseatCover.up } });
		CivvisHotseatCover.lift("person_returned");
		return;
	end
	if CivvisHotseatCover.person(pid) and CivvisHotseatCover.noteTarget ~= nil and CivvisHotseatCover.noteTarget ~= pid then
		CivvisHotseatCover.clearNote();
	end
	if CivvisHotseatCover.person(pid) then
		-- Nothing of a CIVVIS turn's is left on screen for theirs.
		if CivvisHotseatCover.up and CivvisHotseatCover.harnessed(pid) then
			CivvisHotseatCover.leftBehind(pid);
		end
		-- Their hand-over is pressed for them and the cover lifts on the press;
		-- a person who presses their own sees it as soon as their turn begins.
		if CivvisHotseatCover.autoStart(pid) then
			CivvisHotseatCover.raise("person_handover");
		else
			CivvisHotseatCover.lift("person_turn");
		end
		return;
	end
	CivvisHotseatCover.raise("civvis_turn");
	if CivvisHotseatCover.civvis(pid) then CivvisHotseatCover.seatBegins(pid); end
end
-- PlayerChange.lua:59: the hand-over closed, by our press or theirs.
function CivvisHotseatCover.onHandoverClosed(pid)
	pid = tonumber(pid);
	if pid == nil or not CivvisHotseatCover.person(pid) then return; end
	-- A turn handed back: its "please wait" screen closing is no hand-over.
	if CivvisHotseatCover.returned == CivvisHotseatCover.keyFor(pid) and CivvisHotseatCover.safeReturn() then
		CivvisHotseatCover.lift("person_returned");
		return;
	end
	if CivvisHotseatCover.viewKept() and CivvisHotseatCover.harnessed(pid) then
		-- (See-through: the view is where their hands left it during the wait.)
		local g = CivvisHotseatCover.glass;
		CivvisHotseatCover.views[pid] = (g ~= nil and g.seat == pid and CivvisHotseatCover.glassView()) or CivvisHotseatCover.views[pid];
		CivvisHotseatCover.restoreView(pid);
	end
	CivvisHotseatCover.lift("person_start");
end
-- A game starting or loading: covered unless it is the person's own turn and
-- they press their own hand-over (PlayerChange.lua:143-158 decides which).
function CivvisHotseatCover.onLoadScreenClose()
	local pid = CivvisHotseatCover.localPlayer();
	CivvisHotseatCover.holdSync();
	if CivvisHotseatCover.person(pid) and CivvisHotseatCover.active(pid)
			and not CivvisHotseatCover.autoStart(pid) then
		return;
	end
	CivvisHotseatCover.raise("load");
end
function CivvisHotseatCover.onVictory()
	CivvisHotseatCover.over = true;
	CivvisHotseatCover.lift("end_game");
	CivvisHotseatCover.holdSync();
end
-- ★ A SEAT'S DEFEAT ON A CIVVIS TURN IS NOT THE END OF THAT TURN. In hotseat
-- the end screen shows any human seat's defeat to whoever's turn it is
-- (EndGameMenu.lua:1012-1013 `or (GameConfiguration.IsHotseat() and
-- defeatPlayer ~= nil and defeatPlayer:IsHuman())) then -- Hotseat Only -
-- Another human player was defeated`), and its Next Player only closes the
-- screen (:304-318: `UI.RequestAction(ActionTypes.ACTION_ENDTURN)` only when
-- the viewer is that seat and its turn is active, then `Close()`): the turn
-- under it goes on. A cover that lifted for it left the CIVVIS seat's own map,
-- HUD and units on screen, and in the person's hands, from Next Player to that
-- seat's end of turn. So when the screen shows a CIVVIS seat's defeat on a
-- turn that is not a person's, the cover stays queued under it (the screen is
-- above it, PopupPriorityLoader_Base.lua:14 EndGameMenu, and is seen and
-- pressed as it ships) and the turn stays covered after Next Player. A
-- person's defeat, a win, or an end screen whose defeat is not known lift it
-- as before.
function CivvisHotseatCover.onDefeat(player)
	CivvisHotseatCover.defeated = tonumber(player);
end
function CivvisHotseatCover.keptUnder()
	local c = CivvisHotseatCover;
	if c.over or c.defeated == nil or c.person(c.defeated) then return false; end
	return not c.person(c.localPlayer());
end
-- EndGameMenu.lua:547 `LuaEvents.EndGameMenu_Shown()` is raised from inside
-- the defeat's own handler (:1009 OnPlayerDefeat -> View -> OnShow), so this
-- context's `onDefeat` may not have run yet: a win lifts at once (it has its
-- own event, `onVictory`), anything else on the next frame.
function CivvisHotseatCover.onEndScreenShown()
	CivvisHotseatCover.endShown = true;
	if CivvisHotseatCover.over then CivvisHotseatCover.lift("end_game"); end
end
-- :578 `LuaEvents.EndGameMenu_Closed()`, Next Player's `Close()` among others.
function CivvisHotseatCover.onEndScreenClosed()
	local c = CivvisHotseatCover;
	c.defeated, c.kept, c.endShown = nil, false, false;
end
function CivvisHotseatCover.onOneMoreTurn()
	CivvisHotseatCover.over = false;
end
function CivvisHotseatCover.onQuitRequest()
	CivvisHotseatCover.lift("quit_request");
end
function CivvisHotseatCover.openMenu()
	-- The person's volumes before the menu (and its Options screen) is up.
	CivvisHotseatCover.unmute("menu");
	pcall(function() LuaEvents.PlayerChange_OpenInGameOptionsMenu(); end);
	CivvisHotseatCover.report("hotseat_cover_menu", { { "player", CivvisHotseatCover.localPlayer() },
		{ "turn", CivvisHotseatCover.turn() } });
end
-- Every key is the cover's (PlayerChange.lua:33 "Consume all input"); Esc,
-- on its release as there, opens the game menu.
function CivvisHotseatCover.onInput(uiMsg, wParam)
	local escape = false;
	pcall(function() escape = uiMsg == KeyEvents.KeyUp and wParam == Keys.VK_ESCAPE; end);
	if escape then CivvisHotseatCover.openMenu(); end
	return true;
end

-- The hand-over of the seat now playing still holds its pause: ask it to
-- press (CivvisControlAutoClose.lua, `CivvisHotseatScreen.fromCover`). Never
-- for a turn handed back (see `handedBack`): no second press.
function CivvisHotseatCover.nudge(pid, dt)
	local c = CivvisHotseatCover;
	if c.returned == c.keyFor(pid) and c.safeReturn() then return false; end
	c.pausedFor = c.pausedFor + dt;
	if c.pausedFor < 1.5 then return false; end
	c.pausedFor = 0;
	pcall(function() LuaEvents.CivvisHotseatStartTurn(pid, c.turn()); end);
	return true;
end

-- Every frame the cover is up (a popup context ticks while it shows).
function CivvisHotseatCover.tick(dt)
	local c = CivvisHotseatCover;
	-- Real seconds (see `scale`).
	dt = math.min(math.max(tonumber(dt) or 0, 0), 3) / c.scale();
	if not c.up then return; end
	c.queueOn("frame");
	if c.scaleHeld ~= nil then c.scaleHeld = c.scaleHeld + dt; end
	-- See-through: their fog, their camera, nothing of a CIVVIS seat's drawn.
	if c.glass ~= nil then pcall(c.glassTick, dt); end
	-- A harness that stopped or died takes the cover down within its freshness
	-- window, and so does a turn that is neither the person's nor CIVVIS's.
	if not c.harnessed(c.localPlayer()) then
		c.lift("no_harness");
		return;
	end
	local endUp = c.endGameUp();
	-- The game menu or an end screen over the cover is the person's to look at.
	if not c.atOne() and c.fastWant() and (endUp or c.endShown or c.menuUp()) then
		c.resetScale((endUp or c.endShown) and "end_screen" or "menu");
	end
	-- Kept under a screen that has left the queue without saying so: closed.
	if c.kept and not endUp and not c.endShown then c.onEndScreenClosed(); end
	if endUp or c.endShown then
		if not c.keptUnder() then
			c.endShown = false;
			c.lift("end_game");
			return;
		end
		if endUp then
			-- Under the end screen: it holds the game until Next Player and the
			-- person sees it, so no stall is hidden and nothing here counts one.
			-- Its sound is theirs. Not a stretch of CIVVIS's to learn from.
			if not c.kept then
				c.kept = true;
				c.report("hotseat_cover_kept", { { "reason", "defeat" }, { "defeated", c.defeated },
					{ "player", c.localPlayer() }, { "turn", c.turn() } });
			end
			c.advance(dt);
			if c.wait ~= nil then c.wait.timed, c.wait.clean = false, false; end
			c.unmute("end_screen");
			return;
		end
		-- Said to be up, and gone from the queue: closed.
		c.onEndScreenClosed();
	end
	-- While the person has the game menu / Options open over the cover, keep
	-- their volumes restored and pause stall timers so reading Options or Save
	-- never trips `yield_quiet` / `yield_between` and exposes a CIVVIS empire.
	if c.menuUp() then
		c.advance(dt);
		if c.wait ~= nil then c.wait.timed, c.wait.clean = false, false; end
		c.unmute("menu");
		return;
	end
	local pid = c.localPlayer();
	local key = c.keyFor(pid);
	if key ~= c.key then c.reset(key); end
	-- The wait's clock and bar, every frame.
	c.advance(dt);
	c.showWait();
	c.textAt = c.textAt + dt;
	if c.textAt >= 0.5 then
		c.textAt = 0;
		c.show(pid);
		pcall(c.dealNote);
		-- Twice a second: the sound follows the game menu (quiet again once it
		-- closes), and what the menu was opened over is not one to learn from.
		if c.wait ~= nil and c.menuUp() then c.wait.timed, c.wait.clean = false, false; end
		c.sound("tick");
	end
	-- ★ THE PERSON HAS ENDED THEIR TURN: THE COVER HOLDS UNTIL A TURN BEGINS.
	-- For a frame or more after `LocalPlayerTurnEnd` the game can still read
	-- the person's turn as active and unpaused (the end of turn is the game
	-- core's to register, on its own thread). Read as "their turn is running",
	-- that lifted the cover 18-38 ms after they pressed Next Turn, with the HUD
	-- live under the pointer; a second click on the action button then un-ended
	-- the turn (ActionPanel.lua:535-537 `UI.RequestAction(ActionTypes.ACTION_UNREADYTURN)`).
	-- Live 2026-11-27/28, the owner's games hotseat-20261128T045523Z (turn 33)
	-- and hotseat-20261128T062253Z (turn 18): `turn_end` up, `person_turn`
	-- down 0.038 s / 0.018 s later, the person's same turn BEGUN AGAIN 164 ms /
	-- 94 ms after its end, the hand-over pressed a second time by the backstop
	-- (`again:true`, the only ones in 300 presses), and Civ VI gone within ten
	-- seconds both times (a SIGSEGV on record for the first). So once the turn
	-- events say the person's turn has ended, a turn that still reads active is
	-- "between turns": the cover stays, taking every click and key, until a
	-- turn-begin event says whose turn it is. (`theirTurn` is nil until the
	-- first turn event of a loaded game: then the reading alone decides.)
	-- Never a trap: a turn that still reads theirs `HotseatCoverLingerSeconds`
	-- (5) after its end, with no event either way, is theirs after all.
	local lingering = c.theirTurn == false and c.person(pid) and c.active(pid);
	if lingering then
		c.lingered = (c.lingered or 0) + dt;
		lingering = c.lingered < c.seconds("HotseatCoverLingerSeconds", 5);
	else
		c.lingered = 0;
	end
	if not c.active(pid) or lingering then
		-- Between turns: the game is processing, or the next seat's turn is
		-- about to begin.
		c.between = c.between + dt;
		if c.between >= c.seconds("HotseatCoverBetweenSeconds", 180) then
			c.lift("yield_between", true);
		end
		return;
	end
	c.between = 0;
	local paused = c.paused(pid);
	if c.person(pid) then
		-- Their turn is running: whoever pressed Start Turn, it is theirs. (A
		-- lift held for the scale, `--fast-animations`, is asked again every
		-- frame, also over a hand-over they press themselves.)
		if not paused or (c.scaleHeld ~= nil and not c.autoStart(pid)) then
			c.lift("person_turn");
			return;
		end
		c.personWait = c.personWait + dt;
		if c.autoStart(pid) then c.nudge(pid, dt); end
		if c.personWait >= c.seconds("HotseatCoverPersonSeconds", 10) then
			c.lift("person_wait", true);
		end
		return;
	end
	-- A CIVVIS seat: the pass stamp its controller leaves for the HUD's seat
	-- watch (`CivvisSeat.beat`, CivvisControlAgent.lua). Paused counts as quiet.
	local beat = nil;
	pcall(function() beat = ExposedMembers.CivvisSeatBeat[pid]; end);
	if paused or beat == c.lastBeat then
		c.quiet = c.quiet + dt;
	else
		c.quiet = 0;
	end
	c.lastBeat = beat;
	if paused then c.nudge(pid, dt); end
	if c.quiet >= c.seconds("HotseatCoverQuietSeconds", 90) then
		c.lift("yield_quiet", true);
	end
	c.turnFor = c.turnFor + dt;
	if c.turnFor >= c.seconds("HotseatCoverLongSeconds", 240) then
		c.lift("yield_long", true);
	end
end

function CivvisHotseatCover.arm()
	local c = CivvisHotseatCover;
	-- The person-facing install outside a hotseat game: nothing at all, and
	-- this context (the opaque cover) is kept hidden.
	if CivvisHarness.dormant() then
		pcall(function() ContextPtr:SetHide(true); end);
		return false;
	end
	if not (c.enabled() or c.viewKept()) then
		c.report("hotseat_cover_armed", { { "cover", false }, { "view", false } });
		return false;
	end
	local function guarded(handler)
		return function(...) pcall(handler, ...); end;
	end
	-- The shipped hotseat backdrop, dimmed (HotSeatBackground.lua:34); the Box
	-- under it is opaque whether or not the texture loads.
	pcall(function() Controls.Backdrop:SetTexture("LEADER_HOJO_BACKGROUND"); end);
	pcall(function() Events.LocalPlayerTurnEnd.Add(guarded(c.onTurnEnd)); end);
	pcall(function() Events.LocalPlayerTurnBegin.Add(guarded(c.onTurnBegin)); end);
	pcall(function() Events.LoadScreenClose.Add(guarded(c.onLoadScreenClose)); end);
	pcall(function() Events.TeamVictory.Add(guarded(c.onVictory)); end);
	pcall(function() Events.UserRequestClose.Add(guarded(c.onQuitRequest)); end);
	pcall(function() LuaEvents.PlayerChange_Close.Add(guarded(c.onHandoverClosed)); end);
	pcall(function() Events.PlayerDefeat.Add(guarded(c.onDefeat)); end);
	pcall(function() LuaEvents.EndGameMenu_Shown.Add(guarded(c.onEndScreenShown)); end);
	pcall(function() LuaEvents.EndGameMenu_Closed.Add(guarded(c.onEndScreenClosed)); end);
	pcall(function() LuaEvents.EndGameMenu_OneMoreTurn.Add(guarded(c.onOneMoreTurn)); end);
	-- The game menu opened from anywhere (the cover's own Esc and button, the
	-- hand-over's menu button: PlayerChange.lua:78-79 `OnMenu`) restores volumes
	-- immediately (before Options can save 0 to .ini) and puts scale back to 1.
	if c.fastWant() or c.BUSES[cfg.HotseatCoverSound] ~= nil then
		pcall(function()
			LuaEvents.PlayerChange_OpenInGameOptionsMenu.Add(guarded(function()
				c.unmute("menu");
				if c.fastWant() then c.resetScale("menu"); end
			end));
		end);
	end
	pcall(function() Controls.MenuButton:RegisterCallback(Mouse.eLClick, guarded(c.openMenu)); end);
	if c.seeThrough() then
		-- The struct form: the wheel and the pointer are only there. Everything
		-- is still the cover's; over the map it moves the person's camera.
		pcall(function()
			ContextPtr:SetInputHandler(function(input)
				if cfg.RequireHarness == true and not c.up then return false; end
				local ok, consumed = pcall(c.onGlassInput, input);
				return (not ok) or consumed;
			end, true);
		end);
		pcall(function() Events.LocalPlayerChanged.Add(guarded(function(...)
			c.holdSync();
			c.glassSeat(...);
		end)); end);
		-- Every other moment of a turn the UI hears: the fog looked at again
		-- (`glassCheck`), without waiting for the frame.
		for _, name in ipairs({ "PlayerTurnActivated", "PlayerTurnDeactivated", "RemotePlayerTurnBegin",
				"RemotePlayerTurnEnd", "TurnBegin", "TurnEnd", "GameCoreEventPublishComplete" }) do
			pcall(function() Events[name].Add(guarded(function()
				c.queueOn("heard");
				c.glassCheck("heard");
			end)); end);
		end
		-- The hand-over's own frame (CivvisControlAutoClose.lua
		-- `CivvisHotseatScreen.frame`) and every camera update while nobody's
		-- hands are on it: held again, in the same frame where that can be.
		pcall(function() LuaEvents.CivvisCoverGlassHold.Add(guarded(c.glassHold)); end);
		pcall(function() Events.Camera_Updated.Add(guarded(c.glassHold)); end);
		-- CityBannerManager.lua:3628 shows its own context on this event.
		pcall(function() Events.EndWonderReveal.Add(guarded(c.glassEnforce)); end);
	else
		pcall(function()
			ContextPtr:SetInputHandler(function(uiMsg, wParam, lParam)
				-- `RequireHarness`: no key is taken unless the cover is up.
				if cfg.RequireHarness == true and not c.up then return false; end
				local ok, consumed = pcall(c.onInput, uiMsg, wParam);
				return (not ok) or consumed;
			end);
		end);
	end
	-- A leader screen opening over the cover (see-through or not): `queueOn`.
	pcall(function() LuaEvents.DiploScene_SceneOpened.Add(guarded(function() c.queueOn("scene"); end)); end);
	pcall(function() ContextPtr:SetUpdate(guarded(c.tick)); end);
	-- A context that goes away muted puts the volumes back (PausePanel.lua:75
	-- registers its own the same way).
	-- ...and at scale 1.
	pcall(function() ContextPtr:SetShutdown(guarded(function()
		c.unmute("shutdown");
		c.glassDown("shutdown");
		-- Nobody's fog is held by a context that is gone.
		if c.holding ~= nil then
			c.observeHold(nil);
			c.holding = nil;
		end
		c.publishView(nil);
		c.up = false;
		c.publishUp();
		c.resetScale("shutdown");
	end)); end);
	-- Down until it is queued (a loaded game's table may still say otherwise).
	c.publishUp();
	c.report("hotseat_cover_armed", { { "cover", c.enabled() }, { "view", c.viewKept() },
		{ "auto_start", cfg.HotseatAutoStart == true }, { "priority", c.priority() },
		{ "sound", cfg.HotseatCoverSound }, { "timer", cfg.HotseatCoverTimer == true },
		-- (Only with the key: without it the record is what it was.)
		c.seeThrough() and { "see_through", true } or nil });
	return true;
end

CivvisHotseatCover.arm();
