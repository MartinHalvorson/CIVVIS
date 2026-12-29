-- WorldViewIconsManager.lua:593 releases every resource icon when the local
-- player changes. The events that follow build each one again, up to three
-- times, with its tooltip and a new fade (:73, :428, :492). A rival's End
-- Turn changes the player twice between two draws, so on a well explored map
-- thousands of events end with the picture the person already had. Keep that
-- picture through the exchange and draw only what differs afterwards.
include("WorldViewIconsManager");
local installed = false;
local function install(mark)
	local changed, build, unload, rebuild = OnLocalPlayerChanged, GetNonEmptyAt, UnloadResourceIconAt, Rebuild;
	local updates = { PlotVisibilityChanged = OnPlotVisibilityChanged, ResourceVisibilityChanged = OnResourceVisibilityChanged,
		ResourceAddedToMap = OnResourceChanged, ResourceRemovedFromMap = OnResourceRemovedFromMap };
	for _, stock in ipairs({ changed or 0, build or 0, unload or 0, rebuild or 0, updates.PlotVisibilityChanged or 0,
			updates.ResourceVisibilityChanged or 0, updates.ResourceAddedToMap or 0, updates.ResourceRemovedFromMap or 0,
			ClearImprovementRecommendations or 0, ClearSettlementRecommendations or 0 }) do
		if type(stock) ~= "function" then return; end
	end
	for _, event in ipairs({ "LocalPlayerChanged", "PlotVisibilityChanged", "ResourceVisibilityChanged",
			"ResourceAddedToMap", "ResourceRemovedFromMap", "GameCoreEventPublishComplete" }) do
		if not Events[event] or not Events[event].Remove then return; end
	end

	-- `away`: a rival is local and the person's icons are still on the map.
	-- `back`: the person is local again and Civ VI repeats what they can see.
	local away, back;
	-- What each plot's icon was last built from.
	local drawn = {};
	local function paired(open)
		return open and open.paired and open.person ~= nil and open.person ~= open.seat
			and ExposedMembers.CivvisSoloMark == mark and ExposedMembers.CivvisSoloHandoff == open
			and ExposedMembers.CivvisSoloViewer == open.person;
	end
	-- The same questions GetNonEmptyAt (:285) and its tooltip ask.
	local function key(plotIndex, state)
		local sight = PlayerVisibilityManager.GetPlayerVisibility(Game.GetLocalObserver());
		local plot = Map.GetPlotByIndex(plotIndex);
		if not sight or not plot or type(state) ~= "number" then return; end
		local resource = sight:GetLayerValue(VisibilityLayerTypes.RESOURCES, plotIndex) or -1;
		local covered = (plot:GetDistrictType() > 0 or plot:IsCity()) and 1 or 0;
		return (((resource + 1) * 4096 + plot:GetFeatureType() + 1) * 256 + plot:GetTerrainType() + 1) * 16
			+ state * 2 + covered;
	end
	GetNonEmptyAt = function(plotIndex, state, ...)
		local now = key(plotIndex, state);
		if back and now and drawn[plotIndex] == now then return; end
		local icon = build(plotIndex, state, ...);
		drawn[plotIndex] = now;
		return icon;
	end
	-- Released and unloaded icons both pass through here (:270).
	UnloadResourceIconAt = function(plotIndex, ...)
		drawn[plotIndex] = nil;
		return unload(plotIndex, ...);
	end
	Rebuild = function(...)
		-- A rival's new technology asks for this too (:395).
		if away and paired(away) then return; end
		back = nil;
		return rebuild(...);
	end

	local function player(id, ...)
		local open = ExposedMembers.CivvisSoloHandoff;
		local now = Game.GetLocalPlayer();
		local alone = Game.GetLocalObserver() == now;
		-- CivvisSoloMark.lua may already have closed the exchange in this
		-- event. Every event of the rival's was held back while it lasted,
		-- so the icons are still the person's.
		if away and now == away.person and alone then
			away, back = nil, true;
			return;
		end
		if not away and paired(open) and now == open.seat and alone then
			away, back = open, nil;
			ClearImprovementRecommendations();
			ClearSettlementRecommendations();
			return;
		end
		away, back = nil, nil;
		return changed(id, ...);
	end
	-- If the exchange fails, the rival stays local under a cover. The icons
	-- must then be the game's own again.
	local function guard(update)
		return function(...)
			if away then
				if paired(away) then return; end
				away = nil;
				changed();
			end
			return update(...);
		end
	end
	for event, update in pairs(updates) do
		Events[event].Remove(update);
		Events[event].Add(guard(update));
	end
	Events.LocalPlayerChanged.Remove(changed);
	Events.LocalPlayerChanged.Add(player);
	Events.GameCoreEventPublishComplete.Add(function() back = nil; end);
	-- The tooltip names a technology or civic the person still lacks.
	local function learned(id)
		if id == (away and away.person or Game.GetLocalPlayer()) then drawn = {}; end
	end
	for _, event in ipairs({ "ResearchCompleted", "CivicCompleted" }) do
		if Events[event] then Events[event].Add(learned); end
	end
	installed = true;
end
LuaEvents.CivvisSoloPlaying.Add(function()
	if not installed and ExposedMembers.CivvisSoloMark and Game.GetLocalObserver then install(ExposedMembers.CivvisSoloMark); end
end);
