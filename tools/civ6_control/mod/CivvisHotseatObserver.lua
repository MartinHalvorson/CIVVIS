-- ★★ WHOSE FOG THE SCREEN DRAWS (gameplay script; hotseat with a person, and
-- only with the see-through wait: `HotseatSeeThrough`, install.py).
--
-- In a hotseat game the map is drawn with the fog of the seat that is playing.
-- The engine keeps that as a separate thing from the local player, the "local
-- observer", and the one call that sets it alone, `PlayerManager.SetLocalObserverTo`,
-- is the gameplay side's (Debug/Map.ltp:54 "Set Observer To Selected": `if
-- g_PlacementSettings.Player ~= -1 then PlayerManager.SetLocalObserverTo(g_PlacementSettings.Player); end`).
-- A UI context has no such call (seen live 2026-11-28, the probe's record in
-- see-through-20261128T2226Z/evidence/still2/records.jsonl: `ui_SetLocalObserverTo`
-- nil, and this side's PlayerManager has `SetLocalObserverTo` and
-- `SetLocalPlayerAndObserver`). So it is offered from here through
-- `ExposedMembers`, the table both sides share, to the one caller there is:
-- the hotseat cover while it is see-through (CivvisHotseatCover.lua).
--
-- `get` is the observer as this side reads it. The UI's own
-- `Game.GetLocalObserver()` kept answering the local player while the drawn
-- fog was the other seat's (same run, steps 003-004).
--
-- ★ HELD (`hold`). The engine makes the next seat the observer at every seat
-- change, and the cover used to put the person back from its own side: at the
-- turn events it hears and four times a second. Whatever the engine drew
-- between its change and the cover's answer was the CIVVIS seat's map on the
-- person's screen (the owner, playing, 2026-12-05: "during not my turn i can
-- sometimes see the actions of the other civs through the map"). So while the
-- cover is see-through it names the seat here (`hold(pid)`, `hold(nil)` as it
-- comes down) and this side puts that seat back itself, at every moment of a
-- turn it is told of (`MOMENTS`), without waiting for the UI to ask. `kept`
-- says how often it had to, and at which moment last, for the cover's record.
--
-- ★ AND WHICH UNITS (`refresh`). Whose fog is drawn is the observer's; which
-- units are drawn is not only that. The game shows a unit the moment the seat
-- that is PLAYING comes to see it, whoever the observer is: the unit a CIVVIS
-- seat's city finishes as its turn ends, a barbarian that rides up to that
-- seat's land and attacks while the round turns over (the last seat is still
-- the local player then). And nothing takes it off the screen again until the
-- observer changes. With the fog held on the person that was a seat change
-- later, or their own next turn or the one after: the unit stood, walked and
-- fought on their unexplored map. Seen live 2026-12-05 with the camera of the
-- wait parked on the last CIVVIS seat's capital (all fog to the person):
-- st-bench-20261206h, each of the three units that seat built in 20 turns
-- drawn on the parchment from the end of its turn to the person's next turn
-- (waits 10, 14, 17; 29 to 44 frames each); st-bench-20261206i, barbarian
-- riders and their fights there in most waits from turn 8, still standing in
-- the person's own turn. So a unit that comes into view, or onto the map, on
-- a plot the held seat does not see marks the picture stale, and at this
-- side's next publish the observer is made the seat that is playing and the
-- held seat again, in one step: the game then tells the screen afresh what
-- the held seat sees, and the unit is gone. On this side and in one step, so
-- the two changes reach the screen together: asked from the UI side between
-- two frames, the other seat's map was drawn for a frame (st-bench-20261206f,
-- turns 4 and 13).
--
-- ★ ITS OWN ECHO IS NOT NEWS (`told`). Making the playing seat the observer
-- for that step makes the game tell the screen afresh of every unit that seat
-- sees, and those come back here as units shown where the held seat sees
-- nothing. Taken as news, each refresh asked for the next: seen live
-- 2026-12-05, st-bench-20261206j, in every wait with the refresh on 8,150 to
-- 9,875 refreshes in 92 to 98 s (one a publish), marks growing with the game
-- (9,016 to 52,950); the round did not turn over until the cover stood aside
-- (`yield_between`, against 2-12 s waits without it), and every change of
-- observer moved the camera, which the cover put back the next frame: the
-- parked view jumped on the operator's screen for as long ("upper left
-- screen flicker"). So a unit marks the picture stale only where it was not already
-- marked: `told` keeps the plot each unit stood on when it last did, by owner
-- and id. A unit that moves on, or that walks back out of the held seat's
-- sight, is news again; a change of observer that puts the held seat back
-- (`keep`, `hold`) tells the screen afresh and forgets them all. By plot, not
-- by time: the game tells the screen of it inside the call or a publish later,
-- and either way it is the same units on the same plots. Seen live with it
-- (st-bench-20261206k, 24 turns, the refresh on in odd turns): 4 to 12
-- refreshes a wait, none capped, no stall; something over the fog in 1.0% of
-- the frames (one unit, for 0.17 s) against 8.6% with it off (units for up to
-- 0.72 s, and on into the person's turn). ⚠ Its cost: a single frame with one
-- of the parchment's own drawings out of place just after a seat change, at
-- 14 of 36 seat changes against 7 of 36 with it off (docs/CIV6_COMPUTER_CONTROL.md).
-- And it is the wait's: nothing is marked while the held seat itself plays.
local held = nil;
local kept = { count = 0, last = "" };
-- A publish may already contain the corrective hide for a visibility
-- report. Keep outstanding units separate so one hide cannot clear another
-- unit's refresh. A new model (UnitAddedToMap) always needs its refresh.
local pending, outstanding = {}, 0;
local retelling = false;
local playing = nil;     -- the last seat that played and is not the held one
local refreshed = { count = 0, marks = 0, echoes = 0, capped = 0 };
local told = {};         -- "owner:unit" -> the plot it stood on when it last marked
local function set(pid)
	local done, why = pcall(function() PlayerManager.SetLocalObserverTo(pid); end);
	return done, done and "" or tostring(why);
end
local function get()
	local observer, player = nil, nil;
	pcall(function() observer = Game.GetLocalObserver(); end);
	pcall(function() player = Game.GetLocalPlayer(); end);
	return observer, player;
end
-- The held seat is the observer again, if it is not. True when it was put back.
local function keep(moment)
	if held == nil then return false; end
	local observer = get();
	if observer == held then return false; end
	if not set(held) then return false; end
	kept.count = kept.count + 1;
	kept.last = tostring(moment);
	-- (The change itself tells the screen afresh.)
	pending, outstanding = {}, 0;
	told = {};
	return true;
end
local function hold(pid)
	held = pid;
	pending, outstanding = {}, 0;
	told = {};
	if pid == nil then return true; end
	if playing == pid then playing = nil; end
	keep("hold");
	return get() == pid;
end
-- A unit of another seat's came into view (`state` VISIBLE) or onto the map
-- (`state` nil). A submarine may still be concealed on a visible plot.
local HIDDEN, REVEALED, VISIBLE = 0, 1, 2;
pcall(function()
	HIDDEN = RevealedState.HIDDEN or HIDDEN;
	REVEALED = RevealedState.REVEALED or REVEALED;
	VISIBLE = RevealedState.VISIBLE or VISIBLE;
end);
local function shown(owner, unitID, state)
	if held == nil or owner == held then return false; end
	local key = tostring(owner) .. ":" .. tostring(unitID);
	if state ~= nil and state ~= VISIBLE then
		if (state == HIDDEN or state == REVEALED) and pending[key] == "visibility" then
			pending[key], told[key] = nil, nil;
			outstanding = outstanding - 1;
		end
		return false;
	end
	-- The held seat's own turn: what the game shows now it shows to them, and
	-- nothing holds their camera then (a change of observer moves it; while
	-- the cover is up the cover puts it back).
	local _, player = get();
	if player == held then return false; end
	local seen, at = true, nil;
	pcall(function()
		local unit = UnitManager.GetUnit(owner, unitID);
		if unit == nil then return; end
		at = tostring(unit:GetX()) .. "," .. tostring(unit:GetY());
		local vis = PlayersVisibility[held];
		seen = vis:IsVisible(unit:GetX(), unit:GetY()) == true;
		if seen and type(vis.IsUnitVisible) == "function" then
			seen = vis:IsUnitVisible(unit) == true;
		end
	end);
	if seen then told[key] = nil; return false; end
	if state == nil and pending[key] then pending[key] = "added"; end
	-- The temporary observer can report its entire army synchronously,
	-- including units we have yet to hear about. The return to the held
	-- seat below already covers them. Keep real additions and changed
	-- positions, and the usual plot check for delayed reports.
	if at ~= nil and (told[key] == at or (retelling and state == VISIBLE and told[key] == nil)) then
		told[key] = at;
		refreshed.echoes = refreshed.echoes + 1;
		return false;
	end
	told[key] = at;
	if not pending[key] then
		pending[key] = state == nil and "added" or "visibility";
		outstanding = outstanding + 1;
	end
	refreshed.marks = refreshed.marks + 1;
	return true;
end
-- The observer another seat's and the held seat's again, when the picture is
-- stale and the fog is the held seat's (a seat change the engine has just
-- made is `keep`'s, and is a fresh telling by itself).
-- ...and never more than `REFRESH_CAP` times while one seat is the local
-- player (its turn and what follows it): whatever a game does that `told`
-- does not know of, a refresh that asks for the next ends there, and the
-- units it leaves drawn go at the next seat change (`refreshed.capped`).
local REFRESH_CAP = 24;
local spent = { seat = nil, count = 0 };
local function refresh()
	local observer, player = get();
	if type(player) == "number" and player >= 0 and player ~= held then playing = player; end
	if spent.seat ~= player then spent.seat, spent.count = player, 0; end
	if held == nil or outstanding == 0 or retelling then return false; end
	local bounce = playing;
	if bounce == nil and player ~= held then
		-- Rollover before a rival seat was recorded in `playing`: find any other
		-- live seat (or barbarian 63) to bounce the observer off so fogged units hide.
		pcall(function()
			if type(Players) == "table" then
				for pid, p in pairs(Players) do
					if type(pid) == "number" and pid >= 0 and pid ~= held
							and p ~= nil and (type(p.IsAlive) ~= "function" or p:IsAlive()) then
						bounce = pid;
						break;
					end
				end
			end
		end);
	end
	if observer ~= held or bounce == nil then
		-- (A picture left stale as the held seat's own turn begins has this
		-- one publish, before their hand-over is pressed: not a later one.)
		if player == held then pending, outstanding = {}, 0; end
		return false;
	end
	pending, outstanding = {}, 0;
	if spent.count >= REFRESH_CAP then
		refreshed.capped = refreshed.capped + 1;
		return false;
	end
	spent.count = spent.count + 1;
	retelling = true;
	local changed = set(bounce);
	retelling = false;
	if not changed then return false; end
	set(held);
	refreshed.count = refreshed.count + 1;
	return true;
end
-- Every moment of a turn this side can hear, by either table a gameplay script
-- is given. A name this build does not raise is skipped (the pcall), and a
-- moment with nothing held costs one comparison.
local MOMENTS = {
	GameEvents = { "PlayerTurnStarted", "PlayerTurnStartComplete", "PlayerTurnDeactivated",
		"OnGameTurnStarted" },
	Events = { "LocalPlayerChanged", "LocalPlayerTurnBegin", "LocalPlayerTurnEnd",
		"PlayerTurnActivated", "PlayerTurnDeactivated", "RemotePlayerTurnBegin",
		"RemotePlayerTurnEnd", "TurnBegin", "TurnEnd", "GameCoreEventPublishComplete" },
};
local heard = 0;
local function listen(source, names)
	if type(source) ~= "table" and type(source) ~= "userdata" then return; end
	for _, name in ipairs(names) do
		local added = pcall(function()
			source[name].Add(function()
				pcall(keep, name);
				if name == "GameCoreEventPublishComplete" then pcall(refresh); end
			end);
		end);
		if added then heard = heard + 1; end
	end
end
pcall(function() listen(GameEvents, MOMENTS.GameEvents); end);
pcall(function() listen(Events, MOMENTS.Events); end);
pcall(function() Events.UnitVisibilityChanged.Add(function(owner, unitID, state)
	pcall(shown, owner, unitID, state);
end); end);
pcall(function() Events.UnitAddedToMap.Add(function(owner, unitID) pcall(shown, owner, unitID, nil); end); end);
ExposedMembers.CivvisObserver = {
	set = set, get = get, hold = hold, keep = keep,
	-- (...and how often the units were told afresh, of how many units marked.)
	-- (...and how many shown units were a refresh's own echo: `told`.)
	-- (...and how often a refresh was not made, the seat's count spent.)
	kept = function()
		return kept.count, kept.last, heard, refreshed.count, refreshed.marks, refreshed.echoes, refreshed.capped;
	end,
};
print("CivvisHotseatObserver: ready");
