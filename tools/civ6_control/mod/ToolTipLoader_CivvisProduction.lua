-- CityPanel.lua:650 starts the slide and fade from zero even when
-- returning straight to the same city. Finish just that entrance
-- after the stock listener has refreshed the city's data.
if ContextPtr and ContextPtr:GetID() == "CityPanel" and not CivvisCityListening then
	CivvisCityListening = true;
	local installed = false;
	local function finish(open, owner, id)
		if not open.paired or not open.returned or open.returned ~= ExposedMembers.CivvisSoloMark
				or owner ~= open.person or id ~= open.inspected or Game.GetLocalPlayer() ~= owner
				or ContextPtr:IsHidden() then return; end
		local city = UI.GetHeadSelectedCity();
		if not city or city:GetID() ~= id or city:GetOwner() ~= owner then return; end
		local production = ContextPtr:LookUpControl("/InGame/ProductionPanel");
		if production and not production:IsHidden() then return; end
		local alpha, slide = Controls.CityPanelAlpha, Controls.CityPanelSlide;
		if alpha and slide and alpha.SetToEnd and slide.SetToEnd then
			alpha:SetToEnd();
			slide:SetToEnd();
		end
	end
	LuaEvents.CivvisSoloPlaying.Add(function()
		if installed or not Events.CitySelectionChanged then return; end
		Events.CitySelectionChanged.Add(function(owner, id, _, _, _, selected)
			local open = ExposedMembers.CivvisSoloReselect;
			if selected and open then
				ExposedMembers.CivvisSoloReselect = nil;
				pcall(finish, open, owner, id);
			end
		end);
		installed = true;
	end);
end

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
