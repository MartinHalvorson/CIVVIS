-- ★★ THE PERSON'S OWN MAP LAYERS THROUGH THE SEE-THROUGH WAIT (hotseat with a
-- person and the see-through wait only: install.py `HOTSEAT_VIEW`).
--
-- The owner, 2026-12-07: "ensure we can see our own map during hotseat
-- playtesting". Until now the wait showed the land, the fog and the units
-- themselves, and hid every layer the game draws over them: the city banners,
-- the unit flags, the resource icons and the map pins (CivvisHotseatCover.lua
-- `GLASS_HIDE`). They had to go, because each is built for the LOCAL PLAYER,
-- and through a CIVVIS seat's turn that is the CIVVIS seat: its cities'
-- banners over the person's fog, the resources its scouts had found, its pins.
--
-- This script stands in front of the shipped one in four contexts
-- (UnitFlagManager, CityBannerManager, WorldViewIconsManager, MapPinManager),
-- loads it unchanged, and makes "the local player" in that context the seat
-- whose fog is held (`ExposedMembers.CivvisView.seat`, set by the cover while
-- the gameplay side holds the person's fog, `holdSync`). So the layers are the
-- person's own, built from their own visibility, through the whole wait. Three
-- seams, each only in this context's own globals (a UI context keeps its own
-- environment: CivvisControlAutoClose.lua, `haveScreen`):
--
--  * `Game`: GetLocalPlayer and GetLocalObserver answer the view seat while one
--    is set; every other field is the game's own. With no view seat (no
--    person, no hold, a stand-aside) they are the game's, as shipped.
--  * `Events.LocalPlayerChanged`: the shipped handlers hide every banner and
--    flag ("we will get updates later", UnitFlagManager.lua:1956,
--    CityBannerManager.lua:3461) at every seat change. While the view is held
--    a seat change changes nothing that these layers draw, so they are not
--    called; they are called (and the layers built again for the new seat)
--    only when the seat they draw changes (`built`).
--  * The visibility events (`JUDGED`): the engine tells the screen what comes
--    into view, and once in a while that is what the PLAYING seat came to see,
--    whoever the observer is (CivvisHotseatObserver.lua, "AND WHICH UNITS").
--    During the wait the view seat's sight bounds every event. A temporary
--    observer's hide can leave a visible flag alone only while the person
--    still sees that particular live unit.
--
-- Clicks: none reach these layers while the cover is up (it consumes every
-- input), and in the person's own turn the view seat is the local player.
-- If the shipped script does not load, nothing is reported armed, and the
-- cover keeps the context hidden through the wait as before.
local NAME = "unknown";
pcall(function() NAME = ContextPtr:GetID() or "unknown"; end);

local realGame = Game;
local realEvents = Events;
-- RevealedState as the shipped scripts read it (PLOT_HIDDEN 0, PLOT_REVEALED 1,
-- PLOT_VISIBLE 2 in CityBannerManager.lua).
local HIDDEN, REVEALED, VISIBLE = 0, 1, 2;
pcall(function()
	HIDDEN = RevealedState.HIDDEN or HIDDEN;
	REVEALED = RevealedState.REVEALED or REVEALED;
	VISIBLE = RevealedState.VISIBLE or VISIBLE;
end);

-- The seat whose map these layers draw while one is held; nil: the game's.
local function viewSeat()
	local seat = nil;
	pcall(function() seat = ExposedMembers.CivvisView.seat; end);
	if type(seat) == "number" and seat >= 0 then return seat; end
	return nil;
end
local function realLocal()
	local pid = nil;
	pcall(function() pid = realGame.GetLocalPlayer(); end);
	return pid;
end
local function coverGlass()
	local on = false;
	pcall(function() on = ExposedMembers.CivvisCoverGlass == true; end);
	return on;
end
-- The view seat while it is not the person's active turn: another seat is
-- playing, OR the see-through cover is already up (between LocalPlayerTurnEnd
-- and LocalPlayerChanged the engine has already switched the observer while
-- realGame.GetLocalPlayer() still answers the person's seat).
local function heldAway()
	local seat = viewSeat();
	if seat == nil then return nil; end
	if seat == realLocal() and not coverGlass() then return nil; end
	return seat;
end
-- The seat the layers are for right now.
local function target()
	return viewSeat() or realLocal();
end

Game = setmetatable({
	GetLocalPlayer = function() return viewSeat() or realGame.GetLocalPlayer(); end,
	GetLocalObserver = function() return viewSeat() or realGame.GetLocalObserver(); end,
}, { __index = function(_, key) return realGame[key]; end });

-- What a seat sees of a plot (RevealedState).
local function stateAt(seat, x, y)
	local state = HIDDEN;
	pcall(function()
		local vis = PlayersVisibility[seat];
		if vis:IsVisible(x, y) then state = VISIBLE;
		elseif vis:IsRevealed(x, y) then state = REVEALED; end
	end);
	return state;
end
-- Whether a seat sees a unit (a stealthy one on a plot in sight is not seen).
local function seesUnit(seat, unit)
	local ok, seen = pcall(function()
		local vis = PlayersVisibility[seat];
		return vis:IsVisible(unit:GetX(), unit:GetY()) == true and vis:IsUnitVisible(unit) == true
			and not unit:IsDead() and not unit:IsDelayedDeath();
	end);
	return ok and seen == true;
end
-- UnitFlagManager.lua:560–580, 697–728, 1117–1127. Hiding and immediately
-- showing starts two fades even within one publish. Keep the position and
-- icon stack updates by passing the flag's existing state to the handler.
-- A hide can never introduce a flag. Combat's separate force-hide stays put.
local function flagShowing(owner, unitID)
	if NAME ~= "UnitFlagManager" or type(GetUnitFlag) ~= "function" then return false; end
	local ok, showing = pcall(function()
		local flag = GetUnitFlag(owner, unitID);
		return flag ~= nil and flag.m_eVisibility == VISIBLE and flag.m_IsCurrentlyVisible == true;
	end);
	return ok and showing == true;
end
local judged = { lowered = 0, dropped = 0, steady = 0 };
-- Clamp an engine visibility state to the view seat's ground truth: never above
-- what the view seat sees (no fog leaks), and never below when a temporary
-- foreign observer reports HIDDEN/REVEALED for the view seat's own visible
-- territory or live units/cities.
local function clampTo(state, own)
	if type(state) ~= "number" then return state; end
	if own < state then
		judged.lowered = judged.lowered + 1;
		return own;
	elseif own > state then
		judged.steady = judged.steady + 1;
		return own;
	end
	return state;
end
-- Each takes the event's arguments and gives them back bounded to the view
-- seat's visibility; `false` drops the event.
local JUDGED = {
	UnitVisibilityChanged = function(seat, owner, unitID, state, ...)
		if owner == seat then
			if state == VISIBLE then return true, owner, unitID, state, ...; end
			local unit = nil;
			pcall(function() unit = UnitManager.GetUnit(owner, unitID); end);
			if unit ~= nil then
				local alive = false;
				pcall(function() alive = not unit:IsDead() and not unit:IsDelayedDeath(); end);
				if alive then
					judged.steady = judged.steady + 1;
					return true, owner, unitID, VISIBLE, ...;
				end
			end
			return true, owner, unitID, state, ...;
		end
		local hold = (state == HIDDEN or state == REVEALED) and flagShowing(owner, unitID);
		if state == HIDDEN and not hold then return true, owner, unitID, state, ...; end
		local unit = nil;
		pcall(function() unit = UnitManager.GetUnit(owner, unitID); end);
		if unit == nil or not seesUnit(seat, unit) then
			if state ~= HIDDEN then judged.lowered = judged.lowered + 1; end
			return true, owner, unitID, HIDDEN, ...;
		end
		if hold then
			judged.steady = judged.steady + 1;
			return true, owner, unitID, VISIBLE, ...;
		end
		return true, owner, unitID, state, ...;
	end,
	CityVisibilityChanged = function(seat, owner, cityID, state, ...)
		local x, y = nil, nil;
		pcall(function()
			local city = CityManager.GetCity(owner, cityID);
			if city ~= nil then x, y = city:GetX(), city:GetY(); end
		end);
		if x == nil then
			if type(state) == "number" and state ~= HIDDEN then
				judged.lowered = judged.lowered + 1;
				return true, owner, cityID, HIDDEN, ...;
			end
			return true, owner, cityID, state, ...;
		end
		local own = (owner == seat) and VISIBLE or stateAt(seat, x, y);
		return true, owner, cityID, clampTo(state, own), ...;
	end,
	DistrictVisibilityChanged = function(seat, owner, districtID, state, ...)
		local x, y = nil, nil;
		pcall(function()
			local district = Players[owner]:GetDistricts():FindID(districtID);
			if district ~= nil then x, y = district:GetX(), district:GetY(); end
		end);
		if x == nil then
			if type(state) == "number" and state ~= HIDDEN then
				judged.lowered = judged.lowered + 1;
				return true, owner, districtID, HIDDEN, ...;
			end
			return true, owner, districtID, state, ...;
		end
		local own = (owner == seat) and VISIBLE or stateAt(seat, x, y);
		return true, owner, districtID, clampTo(state, own), ...;
	end,
	-- (x, y, improvement, state), (x, y, state), (x, y, resource, state).
	ImprovementVisibilityChanged = function(seat, x, y, kind, state, ...)
		return true, x, y, kind, clampTo(state, stateAt(seat, x, y)), ...;
	end,
	PlotVisibilityChanged = function(seat, x, y, state, ...)
		return true, x, y, clampTo(state, stateAt(seat, x, y)), ...;
	end,
	ResourceVisibilityChanged = function(seat, x, y, kind, state, ...)
		return true, x, y, kind, clampTo(state, stateAt(seat, x, y)), ...;
	end,
	-- Another seat selecting its own unit or city, or opening a wonder/cinematic
	-- lens (CityBannerManager.lua:3623, WorldViewIconsManager.lua:630,
	-- UnitFlagManager.lua:1910): nothing of the view seat's.
	UnitSelectionChanged = function(seat, owner, ...)
		if owner ~= seat then judged.dropped = judged.dropped + 1; return false; end
		return true, owner, ...;
	end,
	CitySelectionChanged = function(seat, owner, ...)
		if owner ~= seat then judged.dropped = judged.dropped + 1; return false; end
		return true, owner, ...;
	end,
	BeginWonderReveal = function()
		judged.dropped = judged.dropped + 1;
		return false;
	end,
	EndWonderReveal = function()
		judged.dropped = judged.dropped + 1;
		return false;
	end,
	LensLayerOn = function()
		judged.dropped = judged.dropped + 1;
		return false;
	end,
	LensLayerOff = function()
		judged.dropped = judged.dropped + 1;
		return false;
	end,
	-- Base/Assets/UI/UnitFlagManager.lua:585-588, 697-729, 1714-1746.
	-- OnCombatVisEnd calls SetForceHide(false) -> UpdateVisibility(), which sets
	-- Anchor:SetHide(false) and reverses FlagRoot from alpha 1.0, flashing a
	-- fogged combatant's flag onto the screen. Strip unseen rival units here.
	CombatVisBegin = function(seat, kVisData, ...)
		if type(kVisData) ~= "table" then return true, kVisData, ...; end
		local kept, keptCount, stripped = {}, 0, false;
		for role, member in pairs(kVisData) do
			local show = true;
			if type(member) == "table" and type(member.playerID) == "number" and member.componentID ~= nil then
				local isUnit = ComponentType == nil or ComponentType.UNIT == nil
					or member.componentType == ComponentType.UNIT;
				if isUnit and member.playerID ~= seat then
					local unit = nil;
					pcall(function() unit = UnitManager.GetUnit(member.playerID, member.componentID); end);
					if unit == nil or not seesUnit(seat, unit) then show = false; end
				end
			end
			if show then kept[role] = member; keptCount = keptCount + 1; else stripped = true; end
		end
		if stripped then judged.dropped = judged.dropped + 1; end
		if keptCount == 0 then return false; end
		return true, kept, ...;
	end,
	CombatVisEnd = function(seat, kVisData, ...)
		if type(kVisData) ~= "table" then return true, kVisData, ...; end
		local kept, keptCount, stripped = {}, 0, false;
		for role, member in pairs(kVisData) do
			local show = true;
			if type(member) == "table" and type(member.playerID) == "number" and member.componentID ~= nil then
				local isUnit = ComponentType == nil or ComponentType.UNIT == nil
					or member.componentType == ComponentType.UNIT;
				if isUnit and member.playerID ~= seat then
					local unit = nil;
					pcall(function() unit = UnitManager.GetUnit(member.playerID, member.componentID); end);
					if unit == nil or not seesUnit(seat, unit) then
						show = false;
						-- If this unit was visible at CombatVisBegin and then slipped
						-- into fog before CombatVisEnd, clear m_IsForceHide quietly
						-- without triggering UpdateVisibility()'s reverse-fade flash.
						if NAME == "UnitFlagManager" and type(GetUnitFlag) == "function" then
							pcall(function()
								local flag = GetUnitFlag(member.playerID, member.componentID);
								if flag ~= nil and flag.m_IsForceHide == true then
									flag.m_IsForceHide = false;
								end
							end);
						end
					end
				end
			end
			if show then kept[role] = member; keptCount = keptCount + 1; else stripped = true; end
		end
		if stripped then judged.dropped = judged.dropped + 1; end
		if keptCount == 0 then return false; end
		return true, kept, ...;
	end,
};
local function pass(handler, ok, ...)
	if ok == false then return; end
	return handler(...);
end
local function judgedEvent(name, real, judge)
	local wrapped = {};
	local event = {};
	event.Add = function(handler)
		local wrapper = function(...)
			local seat = heldAway();
			if seat == nil then return handler(...); end
			local args = { pcall(judge, seat, ...) };
			if args[1] ~= true then return handler(...); end  -- a judge that failed: as shipped
			return pass(handler, unpack(args, 2, table.maxn(args)));
		end;
		wrapped[handler] = wrapper;
		return real.Add(wrapper);
	end;
	event.Remove = function(handler)
		local wrapper = wrapped[handler];
		wrapped[handler] = nil;
		return real.Remove(wrapper or handler);
	end;
	return setmetatable(event, { __index = function(_, key) return real[key]; end,
		__call = function(_, ...) return real(...); end });
end

-- The shipped LocalPlayerChanged handlers, called only when the seat the
-- layers draw changes. `built`: the seat they were last built for.
local changed = {};
local built = nil;
local rebuilt = { count = 0, skipped = 0 };
local function rebuildFor(seat, previous)
	for _, handler in ipairs(changed) do pcall(handler, seat, previous); end
	-- What the shipped handlers wait for the engine to tell again, told here
	-- from the view seat's own visibility (`reload`, per context, below).
	if CivvisView.reload ~= nil then pcall(CivvisView.reload, seat); end
	built = seat;
	rebuilt.count = rebuilt.count + 1;
end
local function onLocalPlayerChanged(now, previous)
	local seat = target();
	if built ~= nil and seat == built then
		rebuilt.skipped = rebuilt.skipped + 1;
		return;
	end
	if viewSeat() == nil then
		-- Nobody held: exactly as shipped (the engine tells the new seat's
		-- visibility again by itself).
		for _, handler in ipairs(changed) do pcall(handler, now, previous); end
		built = seat;
		return;
	end
	rebuildFor(seat, built);
end
local function onViewChanged()
	local seat = target();
	if type(seat) ~= "number" or seat < 0 then return; end
	if seat == built then return; end
	rebuildFor(seat, built);
end
local localPlayerChanged = setmetatable({
	Add = function(handler) changed[#changed + 1] = handler; end,
	Remove = function(handler)
		for i = #changed, 1, -1 do
			if changed[i] == handler then table.remove(changed, i); end
		end
	end,
}, { __index = function(_, key) return realEvents.LocalPlayerChanged[key]; end });
local judgedEvents = {};
Events = setmetatable({}, { __index = function(_, name)
	if name == "LocalPlayerChanged" then return localPlayerChanged; end
	local real = realEvents[name];
	local judge = JUDGED[name];
	if real == nil or judge == nil then return real; end
	if judgedEvents[name] == nil then judgedEvents[name] = judgedEvent(name, real, judge); end
	return judgedEvents[name];
end });

-- The shipped script, unchanged and unread: a context's id is the name of the
-- script the game loads into it (CivvisControlAutoClose.lua). Standard UI mods
-- that replace these map layers (Better Builder Charges Tracking for
-- UnitFlagManager, Sukritact's Simple UI Adjustments for CityBannerManager,
-- Detailed Map Tacks for MapPinManager) and the Barbarian Clans mode wrap the
-- shipped script in turn; try their VFS files first so both the UI mod and the
-- see-through layer work together, falling back to the shipped file otherwise.
local function modeOn(id)
	local on = false;
	pcall(function()
		local value = GameConfiguration.GetValue(id);
		on = value == true or value == 1;
	end);
	return on;
end
-- Whether the shipped script is in this context (bare globals: `_G[name]` is
-- not this context's, CivvisControlAutoClose.lua `haveScreen`).
local function loaded()
	if NAME == "UnitFlagManager" then return type(OnUnitVisibilityChanged) == "function"; end
	if NAME == "CityBannerManager" then return type(OnCityVisibilityChanged) == "function"; end
	if NAME == "WorldViewIconsManager" then return type(Rebuild) == "function"; end
	if NAME == "MapPinManager" then return type(Refresh) == "function"; end
	return false;
end
CivvisView = { name = NAME, reload = nil };
if NAME == "UnitFlagManager" then
	pcall(function() include("UnitFlagManager_BuilderCharges"); end);
	if not loaded() then pcall(function() include("unitflagmanager_CQUI"); end); end
	if not loaded() and modeOn("GAMEMODE_BARBARIAN_CLANS") then
		pcall(function() include("UnitFlagManager_BarbarianClansMode"); end);
	end
elseif NAME == "CityBannerManager" then
	-- Sukritact's script under the name our copy exports it by
	-- (player_mods.py SUKRITACT_BANNER_EXPORT). Not CityBannerManager_Suk_UI:
	-- the shipped script ends with
	--     include("CityBannerManager_", true);
	-- (CityBannerManager.lua:3836), so that name loads twice and its
	-- CityBanner.Initialize calls itself without end at the first city.
	pcall(function() include("CivvisSuk_CityBannerManager"); end);
elseif NAME == "WorldViewIconsManager" then
	pcall(function() include("DL_WorldViewIconsManager"); end);
	if not loaded() then pcall(function() include("WorldViewIconsManager_CQUI"); end); end
elseif NAME == "MapPinManager" then
	pcall(function() include("mappinmanager_dmt"); end);
	if not loaded() then pcall(function() include("MapPinManager_CQUI"); end); end
end
if not loaded() then pcall(function() include(NAME); end); end

-- CIVVIS occupies human slots. UnitFlagManager.lua:377–382, 530–554,
-- 1680–1710 and 1877–1888 therefore dim those rivals to 65% when they
-- spend their moves and brighten them again on restoration. Only the
-- person needs a readiness indicator. Leave actual visibility alone.
if NAME == "UnitFlagManager" and type(UnitFlag) == "table" and type(UnitFlag.UpdateReadyState) == "function" then
	local ready = UnitFlag.UpdateReadyState;
	UnitFlag.UpdateReadyState = function(flag, ...)
		local seat = viewSeat();
		if seat ~= nil and flag.m_Player and type(flag.m_Player.GetID) == "function"
				and flag.m_Player:GetID() ~= seat and type(flag.SetDim) == "function" then
			return flag:SetDim(false);
		end
		return ready(flag, ...);
	end;
end

-- What each layer is told again when the seat it draws changes, from that
-- seat's own visibility (the shipped hotload paths, and what they leave out).
local function eachUnit(visit)
	for _, player in ipairs(realGame.GetPlayers{ Alive = true }) do
		local owner = player:GetID();
		for _, unit in player:GetUnits():Members() do pcall(visit, owner, unit); end
	end
end
-- WorldViewIconsManager.lua:292–305, 365–412 draws newly revealed
-- resources on research. PlotInfo.lua:525–568 caches yield icons separately
-- and only changes plots named in PlotYieldChanged. A discovery can arrive
-- without that event. Use the resource icon as the notification and read
-- the person's own GetYield amounts after the batch, as PlotToolTip.lua:802
-- does. Never ask for an amount while the playing seat is somebody else's.
local function followResources()
	local draw = SetResourceIcon;
	if type(draw) ~= "function" then return; end
	local pending, viewer = {}, nil;
	-- PlotInfo.lua:21–31 and 472–521. The game draws one stack per yield
	-- in database order, with numbers above five shown on the fifth icon.
	local names = { YIELD_FOOD = "Food", YIELD_PRODUCTION = "Production", YIELD_GOLD = "Gold",
		YIELD_SCIENCE = "Science", YIELD_CULTURE = "Culture", YIELD_FAITH = "Faith" };
	local function repaint(seat, id, kind)
		if PlayerVisibilityManager == nil or VisibilityLayerTypes == nil or UILens == nil then return; end
		local sight = PlayerVisibilityManager.GetPlayerVisibility(seat);
		if sight == nil or sight:GetState(id) ~= VISIBLE
				or sight:GetLayerValue(VisibilityLayerTypes.RESOURCES, id) ~= kind then return; end
		local player, resource = Players[seat], GameInfo.Resources[kind];
		if player:GetResources():IsResourceVisible(resource.Hash) ~= true then return; end
		if resource.PrereqTech and
				player:GetTechs():HasTech(GameInfo.Technologies[resource.PrereqTech].Index) ~= true then return; end
		if resource.PrereqCivic and
				player:GetCulture():HasCivic(GameInfo.Civics[resource.PrereqCivic].Index) ~= true then return; end
		local plot = Map.GetPlotByIndex(id);
		local district = plot:GetDistrictType();
		if district ~= -1 and district ~= GameInfo.Districts.DISTRICT_CITY_CENTER.Index then return; end
		local icons = {};
		for row in GameInfo.Yields() do
			local amount = plot:GetYield(row.Index);
			if amount > 0 then
				local name = names[row.YieldType];
				if not name then return; end
				local key = "Yield_" .. name .. "_" .. (amount > 5 and 5 or amount);
				local variation = {};
				if amount > 5 then
					variation[1] = { "Yield_Variation_" .. (amount > 11 and "Many" or amount), id };
				end
				icons[#icons + 1] = { key, variation };
			end
		end
		if type(UILens.SetLayerHexesArea) ~= "function" then return; end
		local layer = UILens.CreateLensLayerHash("Yield_Icons");
		local plots = { id };
		UILens.ClearHexes(layer, plots);
		for _, icon in ipairs(icons) do
			UILens.SetLayerHexesArea(layer, seat, plots, icon[2], icon[1]);
		end
	end
	local function note(plot, kind, state)
		local seat = viewSeat();
		if seat == nil or state ~= VISIBLE then return; end
		local resource = GameInfo.Resources[kind];
		if not resource or (not resource.PrereqTech and not resource.PrereqCivic) then return; end
		if viewer ~= seat then pending, viewer = {}, seat; end
		pending[plot:GetIndex()] = kind;
	end
	local function flush()
		if viewer == nil then return; end
		if viewer ~= viewSeat() then pending, viewer = {}, nil; return; end
		if viewer ~= realLocal() then return; end
		local plots, seat = pending, viewer;
		pending, viewer = {}, nil;
		for id, kind in pairs(plots) do pcall(repaint, seat, id, kind); end
	end
	realEvents.GameCoreEventPublishComplete.Add(flush);
	realEvents.LocalPlayerTurnBegin.Add(flush);
	SetResourceIcon = function(instance, plot, kind, state)
		pcall(note, plot, kind, state);
		return draw(instance, plot, kind, state);
	end;
end
if NAME == "UnitFlagManager" then
	CivvisView.reload = function(seat)
		eachUnit(function(owner, unit)
			if unit:IsDead() or unit:IsDelayedDeath() then return; end
			local id = unit:GetID();
			-- The shipped script's own globals, probed: a replacement that
			-- dropped one leaves that step out, not the rebuild. Skip
			-- CreateUnitFlag when a flag already exists to avoid leaking instances.
			if type(CreateUnitFlag) == "function"
					and (type(GetUnitFlag) ~= "function" or GetUnitFlag(owner, id) == nil) then
				CreateUnitFlag(owner, id, unit:GetX(), unit:GetY());
			end
			if owner == seat or seesUnit(seat, unit) then
				OnUnitVisibilityChanged(owner, id, VISIBLE);
			elseif type(GetUnitFlag) == "function" and GetUnitFlag(owner, id) ~= nil then
				OnUnitVisibilityChanged(owner, id, HIDDEN);
			end
		end);
	end;
elseif NAME == "CityBannerManager" then
	CivvisView.reload = function(seat)
		if type(Reload) == "function" then pcall(Reload); end
		-- (Reload shows the cities in sight; those only revealed are told here.)
		for _, player in ipairs(realGame.GetPlayers()) do
			local owner = player:GetID();
			pcall(function()
				for _, city in player:GetCities():Members() do
					local state = stateAt(seat, city:GetX(), city:GetY());
					if state == REVEALED then OnCityVisibilityChanged(owner, city:GetID(), REVEALED); end
				end
			end);
			pcall(function()
				for _, district in player:GetDistricts():Members() do
					local state = stateAt(seat, district:GetX(), district:GetY());
					if state == REVEALED and type(OnDistrictVisibilityChanged) == "function" then
						OnDistrictVisibilityChanged(owner, district:GetID(), REVEALED);
					end
				end
			end);
		end
	end;
elseif NAME == "WorldViewIconsManager" then
	CivvisView.reload = function() Rebuild(); end;
	pcall(followResources);
elseif NAME == "MapPinManager" then
	CivvisView.reload = function() Refresh(); end;
end

-- Lightweight end-of-wait reconcile: touch only flags or banners whose current
-- visibility disagrees with the person's ground truth, so already-steady flags
-- never fade and no leaked opponent flag or hidden own unit/city survives.
local function reconcile(glassOn)
	if glassOn ~= false then return; end
	local seat = viewSeat();
	if seat == nil then return; end
	if NAME == "UnitFlagManager" then
		eachUnit(function(owner, unit)
			if unit:IsDead() or unit:IsDelayedDeath() then return; end
			local id = unit:GetID();
			local want = (owner == seat or seesUnit(seat, unit)) and VISIBLE or HIDDEN;
			local flag = type(GetUnitFlag) == "function" and GetUnitFlag(owner, id) or nil;
			if flag == nil then
				if want == VISIBLE and type(CreateUnitFlag) == "function" then
					CreateUnitFlag(owner, id, unit:GetX(), unit:GetY());
					OnUnitVisibilityChanged(owner, id, VISIBLE);
				end
			elseif flag.m_eVisibility ~= want then
				OnUnitVisibilityChanged(owner, id, want);
			end
		end);
	elseif NAME == "CityBannerManager" then
		for _, player in ipairs(realGame.GetPlayers()) do
			local owner = player:GetID();
			pcall(function()
				for _, city in player:GetCities():Members() do
					local id = city:GetID();
					local want = (owner == seat) and VISIBLE or stateAt(seat, city:GetX(), city:GetY());
					local banner = type(GetCityBanner) == "function" and GetCityBanner(owner, id) or nil;
					if banner ~= nil and banner.m_FogState ~= want then
						OnCityVisibilityChanged(owner, id, want);
					end
				end
			end);
			pcall(function()
				for _, district in player:GetDistricts():Members() do
					local id = district:GetID();
					local want = (owner == seat) and VISIBLE or stateAt(seat, district:GetX(), district:GetY());
					local banner = type(GetMiniBanner) == "function" and GetMiniBanner(owner, id) or nil;
					if banner ~= nil and banner.m_FogState ~= want and type(OnDistrictVisibilityChanged) == "function" then
						OnDistrictVisibilityChanged(owner, id, want);
					end
				end
			end);
		end
	end
end

realEvents.LocalPlayerChanged.Add(onLocalPlayerChanged);
pcall(function() LuaEvents.CivvisViewSeat.Add(onViewChanged); end);
pcall(function() LuaEvents.CivvisCoverGlass.Add(reconcile); end);
local armed = loaded();
if armed then
	local seat = target();
	if type(seat) == "number" and seat >= 0 then built = seat; end
end
-- For the cover: this context draws the view seat's layers (`armed`), and how
-- often it was built again, a seat change let pass, an event lowered or dropped.
pcall(function()
	ExposedMembers.CivvisView = ExposedMembers.CivvisView or {};
	ExposedMembers.CivvisView.armed = ExposedMembers.CivvisView.armed or {};
	ExposedMembers.CivvisView.armed[NAME] = armed;
	ExposedMembers.CivvisView.counts = ExposedMembers.CivvisView.counts or {};
	ExposedMembers.CivvisView.counts[NAME] = function()
		return rebuilt.count, rebuilt.skipped, judged.lowered, judged.dropped, judged.steady;
	end;
end);
print("CivvisHotseatView: " .. NAME .. (armed and " armed" or " NOT armed (shipped script missing)"));
