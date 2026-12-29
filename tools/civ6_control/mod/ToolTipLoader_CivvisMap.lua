-- ToolTipHelper runs before either manager has defined its handlers.
local panel = ContextPtr and ContextPtr:GetID();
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
