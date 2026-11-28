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
ExposedMembers.CivvisObserver = { set = set, get = get };
print("CivvisHotseatObserver: ready");
