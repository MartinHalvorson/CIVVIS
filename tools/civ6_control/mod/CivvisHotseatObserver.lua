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
local held = nil;
local kept = { count = 0, last = "" };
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
	return true;
end
local function hold(pid)
	held = pid;
	if pid == nil then return true; end
	keep("hold");
	return get() == pid;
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
			source[name].Add(function() pcall(keep, name); end);
		end);
		if added then heard = heard + 1; end
	end
end
pcall(function() listen(GameEvents, MOMENTS.GameEvents); end);
pcall(function() listen(Events, MOMENTS.Events); end);
ExposedMembers.CivvisObserver = {
	set = set, get = get, hold = hold, keep = keep,
	kept = function() return kept.count, kept.last, heard; end,
};
print("CivvisHotseatObserver: ready");
