-- ProductionPanel.lua:1568,1829 refreshes on each player change. With
-- no city selected, even a hidden panel plays Production_Panel_Closed
-- and starts a dismissal animation (Close, line 573). ToolTipHelper.lua
-- can include this file several times before the panel registers.
if not ContextPtr or ContextPtr:GetID() ~= "ProductionPanel" or CivvisProductionListening then return; end
CivvisProductionListening = true;
local installed = false;
LuaEvents.CivvisSoloPlaying.Add(function()
	if installed or type(OnLocalPlayerChanged) ~= "function" then return; end
	local refresh = OnLocalPlayerChanged;
	local held;
	local function changed(id, ...)
		local open = ExposedMembers.CivvisSoloHandoff or ExposedMembers.CivvisSoloOpen;
		local previous = held;
		held = nil;
		if ContextPtr:IsHidden() and UI.GetHeadSelectedCity() == nil then
			-- Gameplay can open the next seat before the UI sees the
			-- return. Only match that return within the same game.
			if previous and previous.paired and id == previous.person and (previous == open
					or (previous.returned and previous.returned == ExposedMembers.CivvisSoloMark)) then return; end
			if open and open.paired and id == open.seat and ExposedMembers.CivvisSoloViewer == open.person then
				held = open;
				return;
			end
		end
		return refresh(id, ...);
	end
	Events.LocalPlayerChanged.Remove(refresh);
	Events.LocalPlayerChanged.Add(changed);
	installed = true;
end);
