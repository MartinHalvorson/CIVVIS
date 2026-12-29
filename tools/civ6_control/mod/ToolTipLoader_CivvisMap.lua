-- ToolTipHelper loads before the map manager has defined its handlers.
-- Gathering Storm's MapLabelManager.lua:521,643 adds labels on every
-- revealed plot. A rival with a satellite can send the whole map here,
-- including territory names which the manager remembers after the switch.
if not ContextPtr or ContextPtr:GetID() ~= "MapLabelManager" or CivvisMapListening then return; end
CivvisMapListening = true;
local installed = false;
LuaEvents.CivvisSoloPlaying.Add(function()
	if installed or type(OnPlotVisibilityChanged) ~= "function" then return; end
	local event, mark = Events.PlotVisibilityChanged, ExposedMembers.CivvisSoloMark;
	if not mark or not event or not event.Remove or not Game.GetLocalObserver then return; end
	local update = OnPlotVisibilityChanged;
	local function changed(...)
		local open = ExposedMembers.CivvisSoloHandoff;
		if open and open.paired and open.person ~= open.seat and ExposedMembers.CivvisSoloMark == mark
				and ExposedMembers.CivvisSoloViewer == open.person and Game.GetLocalPlayer() == open.seat
				and Game.GetLocalObserver() == open.seat then return; end
		return update(...);
	end
	event.Remove(update);
	event.Add(changed);
	installed = true;
end);
