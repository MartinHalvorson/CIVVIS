-- ToolTipHelper runs before either manager has defined its handlers.
local panel = ContextPtr and ContextPtr:GetID();
-- Simple UI Adjustments (PlotInfo_Citizens) and CQUI (CityBannerManager_CQUI)
-- draw a city-yield preview on hover. After the cursor leaves they clear the
-- tiles without calling ToggleLayerOff, leaving City_Yields enabled so each
-- End Turn would hide and restore an empty layer.
if panel == "PlotInfo_Citizens" or panel == "CityBannerManager" then
	if CivvisMapListening or not Game.GetLocalObserver or not UI.GetHeadSelectedCity then return; end
	CivvisMapListening = true;
	local installed = false;
	LuaEvents.CivvisSoloPlaying.Add(function()
		local mark, lens = ExposedMembers.CivvisSoloMark, UILens;
		local hasHooks = (panel == "PlotInfo_Citizens"
				and type(ShowCitizens) == "function" and type(HideCitizens) == "function")
			or (panel == "CityBannerManager"
				and type(CQUI_OnBannerMouseEnter) == "function" and type(CQUI_OnBannerMouseExit) == "function");
		if installed or not mark or not hasHooks
				or not lens or not lens.SetLayerHexesArea or not lens.ToggleLayerOn or not lens.ClearLayerHexes
				or not lens.ToggleLayerOff then return; end
		local layer = lens.CreateLensLayerHash("City_Yields");
		local function ordinary(player)
			local mode = UI.GetInterfaceMode();
			return player ~= nil and mark == ExposedMembers.CivvisSoloMark and not ExposedMembers.CivvisSoloHandoff
				and ExposedMembers.CivvisSoloViewer == nil and player == Game.GetLocalPlayer()
				and player == Game.GetLocalObserver() and not UI.GetHeadSelectedCity()
				and (mode == InterfaceModeTypes.SELECTION or mode == InterfaceModeTypes.MAKE_TRADE_ROUTE);
		end

		-- PlotInfo_Citizens.lua:100-101 and CityBannerManager_CQUI.lua:1599-1602
		-- paint then enable the layer. Their enter/exit listeners can be registered
		-- after load. Observe only the actual lens calls of this one context, and
		-- preserve preview ownership across consecutive hovers without an exit.
		local preview, shown;
		local api = {};
		function api.SetLayerHexesArea(key, player, ...)
			if key == layer then
				local mine = shown == player;
				preview, shown = nil, nil;
				if ordinary(player) and (mine or not lens.IsLayerOn(layer)) then preview = player; end
			end
			return lens.SetLayerHexesArea(key, player, ...);
		end
		function api.ToggleLayerOn(key, ...)
			if key == layer then shown = preview; end
			return lens.ToggleLayerOn(key, ...);
		end
		local function cleared(player, ...)
			if ordinary(player) and lens.IsLayerOn(layer) then lens.ToggleLayerOff(layer); end
			return ...;
		end
		function api.ClearLayerHexes(key, ...)
			if key ~= layer then return lens.ClearLayerHexes(key, ...); end
			-- HideCitizens:173 clears only if it had an active preview.
			local player = shown;
			preview, shown = nil, nil;
			return cleared(player, lens.ClearLayerHexes(key, ...));
		end
		UILens = setmetatable(api, {__index=lens});
		installed = true;
	end);
	return;
end
if (panel ~= "MapLabelManager" and panel ~= "UnitFlagManager") or CivvisMapListening then return; end
CivvisMapListening = true;
local function temporary(mark)
	local open = ExposedMembers.CivvisSoloHandoff;
	if open and open.paired and open.person ~= nil and open.person ~= open.seat and ExposedMembers.CivvisSoloMark == mark
			and ExposedMembers.CivvisSoloViewer == open.person and Game.GetLocalPlayer() == open.seat
			and Game.GetLocalObserver() == open.seat then return open; end
end

-- Gathering Storm's MapLabelManager.lua:521,643 adds labels on every
-- revealed plot. A rival with a satellite can send the whole map here,
-- including territory names which the manager remembers after the switch.
local function labels(mark)
	local event = Events.PlotVisibilityChanged;
	if type(OnPlotVisibilityChanged) ~= "function" or not event or not event.Remove then return; end
	local update = OnPlotVisibilityChanged;
	local function changed(...)
		if temporary(mark) then return; end
		return update(...);
	end
	event.Remove(update);
	event.Add(changed);
end

-- UnitFlagManager.lua:1953 hides every flag at both player changes.
-- SetFogState (560,697) then starts a new fade even for a flag which
-- was already fully visible. Let the game decide fog, dimming, force
-- hides and stacking. Only finish a second entrance in this publication.
local function showing(flag)
	local controls = flag.m_Instance;
	if flag.m_IsCurrentlyVisible and not flag.m_IsForceHide and not (flag.m_IsDimmed and not flag.m_OverrideDimmed)
			and controls and not controls.Anchor:IsHidden() then return controls.FlagRoot; end
end
local function bright(flag)
	local root = showing(flag);
	if root and root.SetToEnd and root:GetAlpha() >= .99 then return root; end
end
local function flags(mark)
	if type(UnitFlag) ~= "table" or type(UnitFlag.SetFogState) ~= "function"
			or not Events.GameCoreEventPublishComplete or not RevealedState
			or RevealedState.VISIBLE == nil or RevealedState.HIDDEN == nil then return; end
	local fog = UnitFlag.SetFogState;
	local held, roots;
	Events.GameCoreEventPublishComplete.Add(function() held, roots = nil, nil; end);
	local function finish(flag, root)
		if held and held.paired and mark == ExposedMembers.CivvisSoloMark
				and (held.returned == mark or ExposedMembers.CivvisSoloHandoff == held)
				and Game.GetLocalPlayer() == held.person and Game.GetLocalObserver() == held.person
				and showing(flag) == root then
			root:SetToEnd();
		end
	end
	UnitFlag.SetFogState = function(flag, state, ...)
		local open = temporary(mark);
		if open then
			if held ~= open then held, roots = open, {}; end
			-- A rival-only flag would fade back out across the person's
			-- next draws. Keep it hidden until the person's own visibility
			-- events arrive, even if this is the flag's first appearance.
			if state == RevealedState.VISIBLE then state = RevealedState.HIDDEN; end
			if flag.m_eVisibility == RevealedState.VISIBLE then
				local ok, root = pcall(bright, flag);
				if ok and root then roots[flag] = root; end
			end
		elseif roots and roots[flag] and state == RevealedState.VISIBLE then
			local root = roots[flag];
			roots[flag] = nil;
			local result = fog(flag, state, ...);
			pcall(finish, flag, root);
			return result;
		end
		return fog(flag, state, ...);
	end
end
local installed = false;
LuaEvents.CivvisSoloPlaying.Add(function()
	local mark = ExposedMembers.CivvisSoloMark;
	if installed or not mark or not Game.GetLocalObserver then return; end
	if panel == "UnitFlagManager" then flags(mark); else labels(mark); end
	installed = true;
end);
