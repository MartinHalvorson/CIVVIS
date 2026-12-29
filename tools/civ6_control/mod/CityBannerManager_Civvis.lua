-- CityBannerManager.lua:2625-2658 (Expansion2:3459) destroys and
-- recreates every city and district banner on each local player change.
-- During a paired End Turn keep the person's banners and ignore only
-- the temporary player's fog updates. Apply the person's updates as usual.
local changed = OnLocalPlayerChanged;
if type(changed) ~= "function" or type(OnCityVisibilityChanged) ~= "function"
		or type(OnDistrictVisibilityChanged) ~= "function" or type(OnImprovementVisibilityChanged) ~= "function" then return; end
local held = nil;
function OnLocalPlayerChanged(...)
	local open = ExposedMembers and (ExposedMembers.CivvisSoloHandoff or ExposedMembers.CivvisSoloOpen);
	local previous = held;
	held = nil;
	if open and open.paired then
		local id = Game.GetLocalPlayer();
		if id == open.seat and ExposedMembers.CivvisSoloViewer == open.person then
			held = open;
			return;
		end
		if id == open.person and previous == open then return; end
	end
	return changed(...);
end
local function visible(callback)
	return function(...)
		if held and held.paired and held == (ExposedMembers.CivvisSoloHandoff or ExposedMembers.CivvisSoloOpen)
				and Game.GetLocalPlayer() == held.seat then return; end
		return callback(...);
	end
end
OnCityVisibilityChanged = visible(OnCityVisibilityChanged);
OnDistrictVisibilityChanged = visible(OnDistrictVisibilityChanged);
OnImprovementVisibilityChanged = visible(OnImprovementVisibilityChanged);
