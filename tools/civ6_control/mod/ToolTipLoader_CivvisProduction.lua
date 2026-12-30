-- CityPanel.lua:650 and UnitPanel.lua:2395 start the slide and fade
-- from zero even when the player is still inspecting the same thing.
-- Finish only that entrance after the stock listener refreshes its data.
local panel = ContextPtr and ContextPtr:GetID();
if (panel == "CityPanel" or panel == "UnitPanel") and not CivvisSelectionListening then
	CivvisSelectionListening = true;
	local unit, installed = panel == "UnitPanel", false;
	local function finish(open, owner, id)
		if not open.paired or not open.returned or open.returned ~= ExposedMembers.CivvisSoloMark
				or owner ~= open.person or Game.GetLocalPlayer() ~= owner or ContextPtr:IsHidden() then return; end
		local current;
		if unit then
			current = UI.GetHeadSelectedUnit();
		else
			if id ~= open.inspected then return; end
			current = UI.GetHeadSelectedCity();
			local production = ContextPtr:LookUpControl("/InGame/ProductionPanel");
			if production and not production:IsHidden() then return; end
		end
		if not current or current:GetID() ~= id or current:GetOwner() ~= owner then return; end
		local alpha, slide = Controls[panel .. "Alpha"], Controls[panel .. "Slide"];
		if alpha and slide and alpha.SetToEnd and slide.SetToEnd then
			alpha:SetToEnd();
			slide:SetToEnd();
		end
	end
	LuaEvents.CivvisSoloPlaying.Add(function()
		local event = Events.CitySelectionChanged;
		if unit then event = Events.UnitSelectionChanged; end
		if installed or not event then return; end
		event.Add(function(owner, id, _, _, _, selected)
			local open = ExposedMembers.CivvisSoloReselect;
			if not selected or not open then return; end
			if unit then
				-- An older selection and even a second copy of this
				-- one can be queued before the first draw. The next
				-- update retires the marker before a later click.
				if id ~= open.inspectedUnit then return; end
			else
				ExposedMembers.CivvisSoloReselect = nil;
			end
			pcall(finish, open, owner, id);
		end);
		installed = true;
	end);
end

-- ActionPanel.lua:778 names the rival whose turn it is, met or not, and
-- CivvisSoloMark.lua puts the words right on its next update. Civ VI
-- Access reads the button out as soon as the panel has refreshed
-- (ActionPanel_CAI.lua:481), so put them right before that.
if panel == "ActionPanel" and not CivvisWaitListening then
	CivvisWaitListening = true;
	local shipped;
	LuaEvents.CivvisSoloPlaying.Add(function()
		if shipped or type(SetEndTurnWaiting) ~= "function" then return; end
		shipped = SetEndTurnWaiting;
		SetEndTurnWaiting = function(...)
			shipped(...);
			local quiet = ExposedMembers.CivvisSoloWaiting;
			if quiet then pcall(quiet); end
		end
	end);
end

-- ProductionPanel.lua:1568,1829 refreshes on each player change. With
-- no city selected, even a hidden panel plays Production_Panel_Closed
-- and starts a dismissal animation (Close, line 573). ToolTipHelper.lua
-- can include this file several times before the panel registers.
if panel ~= "ProductionPanel" or CivvisProductionListening then return; end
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
