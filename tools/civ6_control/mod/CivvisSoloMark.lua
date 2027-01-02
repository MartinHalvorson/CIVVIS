-- The interface half of CivvisSolo.lua: only this side can write the slot table
-- and press End Turn, and it watches for a turn nobody closes.
-- Ships in one file with CivvisSoloLive.lua
-- Ships in one file with CivvisSoloEmbedded.lua (verified Workshop build only)
local cfg = CivvisControlConfig or {};
local X = ExposedMembers;
-- A save can be loaded from inside a game. Should LuaEvents outlast that, one listener
-- there holds all of this. So they go at shutdown, as in the shipped ProductionPanel.lua:2475.
local heard = {};
local function hear(event, f)
	event.Add(f);
	heard[#heard + 1] = { event, f };
end
local function clock()
	local ok, now = pcall(function() return Automation.GetTime(); end);
	return ok and tonumber(now) or 0;
end
-- In a game a person set up, the seats left to the mod's own AI: all of them while
-- the CIVVIS program is away, and those CIVVIS has no agent for while it is here.
-- (rivals/Observe.lua, `inTest`, reads it.)
local rest = nil;
-- Read the actual worker assignments once per load, after the app has
-- answered the announcement. A stale reply must not seed another game.
local planLoad = nil;
local function plans()
	if not planLoad or X.CivvisSoloPlans then return; end
	if type(CivvisStatic) ~= "table" or type(CivvisStatic.attach) ~= "function" then return; end
	local path = string.gsub(tostring(cfg.OrdersDb or ""), "['\\]", "");
	if not CivvisStatic.attach(path, "civvisplans") then return; end
	local ok, rows = pcall(function()
		return DB.Query("SELECT seat, plan FROM civvisplans.solo_plans WHERE load_key = '" .. planLoad .. "'");
	end);
	pcall(function() DB.Query("DETACH DATABASE civvisplans"); end);
	if not ok or type(rows) ~= "table" or not rows[1] then return; end
	local found = {};
	local valid = { holy = true, tourist = true, moonshot = true, swing = true, siege = true, tally = true };
	for _, row in ipairs(rows) do
		local seat = tonumber(row.seat);
		if seat and valid[row.plan] then found[seat] = row.plan; end
	end
	X.CivvisSoloPlans = found;
end
local function standIn()
	if rest == nil then return; end
	local app = X.CivvisSoloApp;
	X.CivvisAiFixRest = CivvisSoloLive() and (app and app.rest or rest) or nil;
end
local function mark(pid, human)
	standIn();
	if human and (not CivvisSoloLive() or (cfg.SoloEmbedded == true and CivvisEmbedded.rests(pid))) then return false; end
	if human then pcall(plans); end
	PlayerConfigurations[pid]:SetSlotStatus(human and SlotStatus.SS_TAKEN or SlotStatus.SS_COMPUTER);
	Network.BroadcastPlayerInfo(pid);
	return true;
end
-- End Turn temporarily makes the rival local. A deal addressed to the
-- person must still be left for that person to answer.
local function person()
	local open = X.CivvisSoloOpen;
	return type(open) == "table" and open.person or Game.GetLocalPlayer();
end
-- The companion finds seats in the lobby. A controller trial lists them
-- in its settings instead. Both can have a trade with nobody left to answer.
local listed = {};
for _, seat in ipairs(cfg.SoloSeats or {}) do listed[tonumber(seat)] = true; end
-- A LocalPlayerTurnEnd for a rival can arrive AFTER the core has
-- released it. It must not mark the next seat a second time, bypassing
-- the pending deal check (parity-tradeset-20261225T122341Z t58).
local function home()
	if X.CivvisSoloOpen ~= nil or X.CivvisSoloAfter == nil then return nil; end
	local me = Game.GetLocalPlayer();
	if not (X.CivvisSoloSeats or listed)[me] then return me; end
end
-- Never a seat that still has something open with the person. While Civ VI plays one of
-- its own rivals it lets the person answer a computer player, but puts their answer to a
-- marked one in a queue behind that turn, and the turn waits for the answer: the game
-- stands still for good (single-20261224T165033Z t100, and on purpose at t88 of a saved
-- game). Unmarked, the seat is Civ VI's own for this one turn.
X.CivvisSoloMark = function(pid, human)
	local me = person();
	if human and (DiplomacyManager.FindOpenSessionID(pid, me) ~= nil
			or DealManager.HasPendingDeal(pid, me) == true or DealManager.HasPendingDeal(me, pid) == true) then
		return false;
	end
	return mark(pid, human);
end
local function unsettled(seat, me)
	return DiplomacyManager.FindOpenSessionID(seat, me) ~= nil
		or DealManager.HasPendingDeal(seat, me) == true or DealManager.HasPendingDeal(me, seat) == true;
end
-- ★ END TURN CAN COME BEFORE CIV VI HAS OPENED THE TURN: a quick player, or a slow PC.
-- Civ VI then ends that turn and opens the first rival's in one go, and every notice of the
-- end comes after that. The rival stayed unmarked and Civ VI's own AI played its turn: once
-- or twice in a long game, and 12 of 87 handovers in a Duel where End Turn was pressed at
-- once. So the rival stays marked until the turn is open (`opening` below). After a load
-- nobody marks it that early, and each frame asks for the press. That alone still missed 3
-- of 55: a frame can take a second there. With something open between the two, the end
-- itself decides, as before.
local function pressed()
	if UI.HasSentTurnComplete() ~= true then return; end
	local me = home();
	if me == nil or Players[me]:IsTurnActive() ~= true then return; end
	local nextSeat = X.CivvisSoloAfter(me, true);
	if nextSeat == nil or PlayerConfigurations[nextSeat]:GetSlotStatus() == SlotStatus.SS_TAKEN
			or unsettled(nextSeat, me) then
		return;
	end
	X.CivvisSoloEndPerson(me);
end
-- The observer controls fog. The HUD, plot icons and camera instead follow
-- the local player (TopPanel.lua:47, WorldViewIconsManager.lua:369). For
-- a person playing against CIVVIS, keep their camera and put those layers
-- out of sight for the handoff. Alpha leaves Civ VI's own hide/show state
-- alone, including a leader screen that opens while the round advances.
local view = nil;
-- The world's key bindings include Quick Save and the policy and
-- technology screens. They are separate from the context's own input
-- handler. Wait for a menu or leader above us to hand control back
-- before removing our context (InGameTopOptionsMenu.lua:263).
local heldKeys = false;
local function keys(hold)
	if InputContext == nil then include("InputSupport"); end
	local current = Input.GetActiveContext();
	if not heldKeys and hold and current == InputContext.World then
		Input.PushActiveContext(InputContext.Loading);
		heldKeys = true;
	elseif heldKeys and not hold and current == InputContext.Loading then
		Input.PopContext();
		heldKeys = false;
	end
end
-- The pause menu is above this context. It enables Save and Retire for
-- whichever local player has an active turn and shows their leader even
-- if the person has never met them. Leave Escape and Exit available.
-- InGameTopOptionsMenu.lua:303-386 sets the buttons again on each turn.
local function guardMenu()
	local menu = ContextPtr:LookUpControl("/InGame/TopOptionsMenu");
	if menu == nil or menu:IsHidden() then return; end
	view.buttons = view.buttons or {};
	for _, name in ipairs({
		"QuickSaveButton", "SaveGameButton", "LoadGameButton", "RetireButton",
		-- Multiplayer Helper's pause-menu entry (opens ForceEnd/Remap) and
		-- Base's Turn-1 Restart button must stay locked during rival handoff.
		"HelperButton", "RestartButton",
	}) do
		local button = ContextPtr:LookUpControl("/InGame/TopOptionsMenu/" .. name);
		if button ~= nil then
			-- Civ VI never enables these two again, so endView() does. The others it
			-- sets itself whenever a turn begins or ends (InGameTopOptionsMenu.lua:734),
			-- and what they were in the middle of a handoff must not come back: Save
			-- would work while the next opponent plays, or stay grey in the person's turn.
			if (name == "HelperButton" or name == "RestartButton") and view.buttons[name] == nil then
				local was = false;
				if button.IsDisabled then
					local ok, dis = pcall(function() return button:IsDisabled(); end);
					if ok and dis == true then was = true; end
				end
				view.buttons[name] = { button = button, was = was };
			end
			button:SetDisabled(true);
		end
	end
	local details = ContextPtr:LookUpControl("/InGame/TopOptionsMenu/DetailsBox");
	if details ~= nil and not details:IsHidden() then
		details:SetHide(true);
		view.details = details;
	end
end
local function keepMap()
	if view == nil or view.back or view.moving or view.x == nil then return; end
	view.moving = true;
	pcall(UI.LookAtPlot, view.x, view.y, view.combatZoom or view.zoom, 0.0, true);
	view.moving = false;
end
-- A glide to a visible move can cross several tiles. Its distance to
-- the target should never increase. Once the map has stopped, even a
-- small pan or zoom is the player's. Pause following for PAUSE seconds.
local gaze = { left = 0, PAUSE = 8 };
-- False means nothing selected. Nil means we have not seen the
-- selection yet, for example during a reload.
function gaze.selected()
	local city = UI.GetHeadSelectedCity and UI.GetHeadSelectedCity();
	local unit = UI.GetHeadSelectedUnit and UI.GetHeadSelectedUnit();
	return city and city:GetID() or false, unit and unit:GetID() or false;
end
function gaze.watch(open, dt)
	gaze.left = math.max(0, gaze.left - dt);
	if gaze.battle and open and gaze.battle.open ~= open then
		-- CombatVisEnd normally restores zoom. If the game advanced
		-- without it, leave any manual zoom the person made alone.
		local old = gaze.battle;
		gaze.battle = nil;
		if old.restore and UI.GetMapZoom() == old.zoom then UI.RestoreMapZoom(); end
	end
	if type(open) ~= "table" or Game.GetLocalPlayer() ~= open.person or (view and not view.back) then
		gaze.x, gaze.wx, gaze.zoom = nil, nil, nil;
		gaze.px, gaze.py, gaze.sliding = nil, nil, nil;
		if type(open) ~= "table" then gaze.goal = nil; end
		return;
	end
	local wx, wy = UI.GetMapLookAtWorldTarget();
	local x, y = UI.GetPlotCoordFromWorld(wx, wy);
	local id, unit = gaze.selected();
	if id ~= gaze.city then gaze.opened = id and gaze.city ~= nil; end
	if unit ~= gaze.unit then gaze.picked = unit and gaze.unit ~= nil; end
	gaze.city, gaze.unit = id, unit;
	local zoom = UI.GetMapZoom and UI.GetMapZoom();
	local pan = gaze.wx and gaze.wy and wx and wy and (math.abs(wx - gaze.wx) + math.abs(wy - gaze.wy)) or 0;
	local scale = zoom and gaze.zoom and math.abs(zoom - gaze.zoom) or 0;
	local moving = pan > 0.01 or scale > 0.0001;
	local goal = gaze.goal;
	local changed = gaze.x and x and (x ~= gaze.x or y ~= gaze.y);
	local away = false;
	if changed and goal then
		local far = Map.GetPlotDistance;
		-- The last tile can be off by one because of the camera tilt.
		away = far(x, y, goal.x, goal.y) > math.max(1, far(gaze.x, gaze.y, goal.x, goal.y));
	end
	if away or (not goal and (changed or pan > 0.1)) or (scale > 0.001 and not (goal and goal.zoom)) then
		gaze.left, gaze.goal = gaze.PAUSE, nil;
	elseif goal and not gaze.battle and dt > 0 then
		-- Ignore jitter where the glide ends. A slow draw alone
		-- cannot settle the camera before it starts to move.
		goal.rest = (moving or changed) and 0 or (goal.rest or 0) + math.min(dt, 0.1);
		if goal.rest >= 0.25 then gaze.goal = nil; end
	end
	gaze.x, gaze.y = x, y;
	-- A movement event can check the camera before the next UI
	-- update. Keep the previous draw for the planner's time budget.
	if dt > 0 then
		gaze.wx, gaze.wy, gaze.zoom = wx, wy, zoom;
		-- LookAtPlot sets the target at the start of the glide. The
		-- ground under a fixed screen point is still moving, even with
		-- that target and zoom constant (WorldInput.lua:523,535).
		if cfg.SoloEmbedded == true and UI.GetWorldFromNormalizedScreenPos_NoWrap then
			local ok, px, py = pcall(UI.GetWorldFromNormalizedScreenPos_NoWrap, 0.5, 0.5);
			if ok and px and py and gaze.px and gaze.py and math.abs(px - gaze.px) + math.abs(py - gaze.py) > 0.05 then
				moving = true;
			end
			gaze.px, gaze.py = ok and px, ok and py;
		end
		if cfg.SoloEmbedded == true then
			gaze.sliding = moving and open or nil;
			return moving;
		end
	end
end
-- PlotInfo.lua:507-522,667-687 and MinimapPanel.lua / More Lenses draw
-- world-space lens layers for `Game.GetLocalPlayer()`, independently of
-- WorldViewControls and the observer. Remember actual visibility, which can
-- differ from the saved preference in a city lens, and guard active 3D hex
-- lenses (including More Lenses' shared `Hex_Coloring_Appeal_Level` layer).
local LENS_LAYERS = {
	"Yield_Icons", "City_Yields",
	"Hex_Coloring_Appeal_Level", "Hex_Coloring_Water_Availablity",
	"Hex_Coloring_Owning_Civ", "Hex_Coloring_Continent",
	"Hex_Coloring_Government", "Hex_Coloring_Religion",
	"Hex_Coloring_Great_People", "Cultural_Identity_Lens",
	"Power_Lens", "Empire_Details", "Tourist_Tokens",
};
local yields, hidden, hiddenModal, tradeRouteWasOn = {}, {}, {}, false;
local ICONS = {"Yield_Icons", "City_Yields"};
local ICON_SET = { Yield_Icons = true, City_Yields = true };
-- Probe More Lenses' active modded lens (read-only no-op when More Lenses is absent).
local function activeModLens()
	if not (LuaEvents and LuaEvents.MinimapPanel_GetActiveModLens) then return nil; end
	local res = {};
	pcall(LuaEvents.MinimapPanel_GetActiveModLens, res);
	local name = res[1];
	if type(name) == "string" and name ~= "" and name ~= "NONE" and name ~= "VANILLA_APPEAL" then
		return name;
	end
	return nil;
end
-- Hide the HUD across the whole wait when requested. Each individual
-- handoff still owns its input, audio, notification and privacy guard.
local hideHUD, waitHUD = false, nil;
local function heldIcon(layer)
	return waitHUD and (layer == yields.Yield_Icons or layer == yields.City_Yields);
end
-- MinimapPanel.lua:449-491 plays a sound and repaints the map on
-- each layer toggle. Only these four layers paint once on activation.
-- Recheck the person's actual layers before borrowing the seat. Water
-- can update on publication, and yields can update even earlier.
local PAINT = { "Hex_Coloring_Continent", "Hex_Coloring_Appeal_Level",
	"Hex_Coloring_Owning_Civ", "Hex_Coloring_Government" };
local function readYield(name)
	local layer = yields[name] or UILens.CreateLensLayerHash(name);
	if layer == nil then return; end
	yields[name] = layer;
	return layer, UILens.IsLayerOn(layer);
end
local function hideYield(name, paint)
	local layer, on = readYield(name);
	if layer == nil then return; end
	-- Better Trade Screen's trader-path overlay ("TradeRoutes") is not cleared when
	-- SelectedUnit deselects during handoff; remember it so restore clears stale arrows.
	if name == "Yield_Icons" and not tradeRouteWasOn and UILens and UILens.IsLensActive then
		local ok, active = pcall(UILens.IsLensActive, "TradeRoutes");
		if ok and active then tradeRouteWasOn = true; end
	end
	if hidden[layer] == nil then
		hidden[layer] = on;
		-- SelectedUnit.OnLocalPlayerChanged exits VIEW_MODAL_LENS into Default/SELECTION
		-- and tears down ModalLensPanel/More Lenses state (and More Lenses auto-applied
		-- Builder/Scout/Archaeologist lenses share Hex_Coloring_Appeal_Level under Default).
		-- Remember modal/modded layers so restoreYield does not leave them orphaned.
		local modLens = on and name == "Hex_Coloring_Appeal_Level" and activeModLens() ~= nil;
		if on and not ICON_SET[name] and (modLens or (UILens.IsLensActive and UI.GetInterfaceMode
				and InterfaceModeTypes and InterfaceModeTypes.VIEW_MODAL_LENS ~= nil
				and (not UILens.IsLensActive("Default")
					or UI.GetInterfaceMode() == InterfaceModeTypes.VIEW_MODAL_LENS))) then
			hiddenModal[layer] = true;
		end
	end
	if on and not (paint and paint[layer]) then UILens.ToggleLayerOff(layer); end
end
local function restoreYield(layer)
	local paint = view and view.paint;
	local inDefaultSelection = UILens.IsLensActive and UI.GetInterfaceMode
		and InterfaceModeTypes and InterfaceModeTypes.SELECTION ~= nil
		and UILens.IsLensActive("Default") and UI.GetInterfaceMode() == InterfaceModeTypes.SELECTION;
	local modalTornDown = hiddenModal[layer] and inDefaultSelection;
	if hidden[layer] and not modalTornDown then
		if not (paint and paint[layer]) or not UILens.IsLayerOn(layer) then UILens.ToggleLayerOn(layer); end
	elseif (layer == yields.Yield_Icons or layer == yields.City_Yields) and UILens.IsLayerOn(layer) then
		-- Both player changes can arrive before the next publication.
		-- Discard a late repaint of a layer the person had off.
		UILens.ToggleLayerOff(layer);
	end
	if modalTornDown and layer == yields.Hex_Coloring_Appeal_Level
			and (not UI.GetHeadSelectedUnit or UI.GetHeadSelectedUnit() == nil)
			and activeModLens() ~= nil then
		if LuaEvents and LuaEvents.MinimapPanel_SetActiveModLens then
			pcall(LuaEvents.MinimapPanel_SetActiveModLens, "NONE");
		end
		if LuaEvents and LuaEvents.ML_CloseLensPanels then
			pcall(LuaEvents.ML_CloseLensPanels);
		end
	end
	if tradeRouteWasOn and inDefaultSelection
			and (not UI.GetHeadSelectedUnit or UI.GetHeadSelectedUnit() == nil) then
		tradeRouteWasOn = false;
		if UILens and UILens.CreateLensLayerHash and UILens.ClearLayerHexes then
			local tr = UILens.CreateLensLayerHash("TradeRoutes");
			if tr ~= nil then pcall(UILens.ClearLayerHexes, tr); end
		end
	end
	hidden[layer], hiddenModal[layer] = nil, nil;
end

-- NotificationPanel cannot suppress sounds played by Civ VI itself
-- (Notification_Discover_Ruins). Options.lua:123-125,227,1528 uses
-- 0 for a temporary change, 1 for a saved one. Leave music and master
-- alone. The menu must see the real volumes before it opens Options.
local buses = { "SFX Volume", "Ambience Volume", "Speech Volume" };
local muted = {};
local function volume(bus, quiet)
	if quiet then
		if muted[bus] then return; end
		local value = tonumber(Options.GetAudioOption("Sound", bus));
		if value and value > 0 then
			Options.SetAudioOption("Sound", bus, 0, 0);
			muted[bus] = value;
		end
	elseif muted[bus] then
		Options.SetAudioOption("Sound", bus, muted[bus], 0);
		muted[bus] = nil;
	end
end
local function menuUp()
	local menu = ContextPtr:LookUpControl("/InGame/TopOptionsMenu");
	return menu and (not menu:IsHidden() or (UIManager and UIManager:IsInPopupQueue(menu)));
end
local function shows(view)
	local screen = ContextPtr:LookUpControl("/InGame/" .. view);
	return screen ~= nil and not screen:IsHidden();
end
-- SelectedUnit.lua:109-139,193-201 opens lenses for these units.
-- Reopening a special lens could repeat its sounds on every handoff.
function gaze.ordinary(unit, person)
	if not unit or unit:GetOwner() ~= person or unit:IsDead() or unit:IsDelayedDeath() then return false; end
	local row, great = GameInfo.Units[unit:GetUnitType()], unit:GetGreatPerson();
	return row and not row.FoundCity and unit:GetReligiousStrength() == 0 and not (great and great:IsGreatPerson());
end
-- SelectedUnit.lua:407-428 clears the selection on both player changes.
-- Remember only an id while the person can still change their mind.
local function inspect(open)
	open.inspected, open.inspectedUnit, open.paint = nil, nil, nil;
	-- A lens callback can see the rival's ID and already changed layers
	-- before LocalPlayerChanged. Sample the person's actual layers here.
	if not waitHUD and UILens then
		open.mapYields = open.mapYields or {};
		for _, name in ipairs(ICONS) do
			local layer, on = readYield(name);
			if layer then open.mapYields[layer] = on; end
		end
	end
	local city = UI.GetHeadSelectedCity and UI.GetHeadSelectedCity();
	if city and city:GetOwner() == open.person and UI.GetInterfaceMode() == InterfaceModeTypes.SELECTION then
		open.inspected = city:GetID();
	end
	if city or not Game.GetLocalObserver or Game.GetLocalObserver() ~= open.person
			or not Events.GameCoreEventPublishComplete or not Events.LensLayerOn or not UILens
			or not UILens.IsLensActive or not UILens.IsLensActive("Default")
			or UI.GetInterfaceMode() ~= InterfaceModeTypes.SELECTION then return; end
	local paint = {};
	local modLens = activeModLens();
	for _, name in ipairs(PAINT) do
		if not (modLens ~= nil and name == "Hex_Coloring_Appeal_Level") then
			local layer = yields[name] or UILens.CreateLensLayerHash(name);
			if layer and UILens.IsLayerOn(layer) then paint[layer] = true; end
		end
	end
	if next(paint) then open.paint = paint; return; end
	-- Leave the unit selected at End Turn to the game's usual cleanup.
	-- A new pick can also arrive before the next camera sample.
	local unit = UI.GetHeadSelectedUnit and UI.GetHeadSelectedUnit();
	if unit and gaze.unit ~= nil and (gaze.picked or unit:GetID() ~= gaze.unit) and gaze.ordinary(unit, open.person) then
		open.inspectedUnit = unit:GetID();
	end
end
local function mapCovered()
	return menuUp() or shows("DiplomacyActionView") or shows("DiplomacyDealView") or shows("EndGameMenu");
end
-- Returning to the person can queue a pan to the capital. It can run
-- after LocalPlayerChanged, even if the target still looks unchanged.
-- FocusMap retains the target but can spend a draw at the capital.
-- Use the immediate move from NaturalDisasterPopup.lua:151 instead.
local function refocus(open, previous)
	if not open.paired or not previous.wx or not previous.wy or not UI.LookAtPosition
			or previous.me ~= open.person or Game.GetLocalObserver() ~= open.person or mapCovered() then return; end
	local city, unit = gaze.selected();
	if city and city ~= open.inspected then return; end
	if unit and (open.inspected or (open.inspectedUnit and unit ~= open.inspectedUnit)) then return; end
	UI.LookAtPosition(previous.wx, previous.wy, true);
end
local function reselect(open)
	if UI.GetHeadSelectedCity() or UI.GetHeadSelectedUnit() or UI.GetInterfaceMode() ~= InterfaceModeTypes.SELECTION
			or mapCovered() then return; end
	if open.inspectedUnit then
		if not open.paired or Game.GetLocalObserver() ~= open.person or not UILens.IsLensActive("Default") then return; end
		local unit = UnitManager.GetUnit(open.person, open.inspectedUnit);
		if gaze.ordinary(unit, open.person) and unit:GetID() == open.inspectedUnit then
			X.CivvisSoloReselect = open;
			if not pcall(UI.SelectUnit, unit) then X.CivvisSoloReselect = nil; end
		end
		return;
	end
	-- A city may have fallen in the meantime. Do not move the camera.
	local city = CityManager.GetCity(open.person, open.inspected);
	if city and city:GetOwner() == open.person then
		-- CitySelectionChanged can arrive after gameplay opens the next seat.
		X.CivvisSoloReselect = open;
		if not pcall(UI.SelectCity, city, false) then X.CivvisSoloReselect = nil; end
	end
end
-- WorldInput.lua:4032-4038 changes the yield option after the hotkey
-- event. Read it only at the two ends of the person's hidden HUD wait.
local function yieldOption(person)
	if not UserConfiguration or not UserConfiguration.ShowMapYield then return; end
	local ok, on = pcall(function()
		if Game.GetLocalPlayer() == person then return UserConfiguration.ShowMapYield(); end
	end);
	if ok and type(on) == "boolean" then return on; end
end
-- A new UI context may load before the old one's shutdown. Retire the
-- old guard first. Its delayed callbacks must leave the next game alone.
local function restore(finish)
	if X.CivvisSoloRestore ~= restore then return; end
	X.CivvisSoloViewer, X.CivvisSoloHandoff = nil, nil;
	if finish and waitHUD then
		-- Keep the actual starting layer (e.g. in a city lens) unless
		-- the person made a different choice while the HUD was hidden.
		local icons = yields.Yield_Icons;
		if icons and hidden[icons] ~= nil and waitHUD.option ~= nil then
			local on = yieldOption(waitHUD.me);
			if on ~= nil and on ~= waitHUD.option then hidden[icons] = on; end
		end
		for layer, pos in pairs(waitHUD.offsets) do
			pcall(function() layer:SetOffsetVal(pos[1], pos[2]); end);
		end
		waitHUD = nil;
		if Controls.TurnWait then Controls.TurnWait:SetHide(true); end
	end
	for layer in pairs(hidden) do
		if not heldIcon(layer) then pcall(restoreYield, layer); end
	end
	for bus in pairs(muted) do pcall(volume, bus, false); end
	if not waitHUD and not next(hidden) and not next(muted) then X.CivvisSoloRestore = nil; end
end
if X.CivvisSoloRestore then
	pcall(X.CivvisSoloRestore, true);
	X.CivvisSoloViewer, X.CivvisSoloHandoff, X.CivvisSoloRestore = nil, nil, nil;
end
local function betweenTurns(open, ending)
	if waitHUD then
		-- The person becomes local again after *each* switch. Only the
		-- active turn ends the wait, including a refused End Turn.
		if (open and not ending) or view or X.CivvisSoloHandoff or Game.GetLocalPlayer() ~= waitHUD.me then return; end
		local p = Players[waitHUD.me];
		if ending or not p or p:IsTurnActive() or not p:IsAlive() or not CivvisSoloLive() then restore(true); end
	elseif type(open) == "table" and open.person ~= nil and not shows("EndGameMenu") then
		waitHUD = { me = open.person, offsets = {}, option = yieldOption(open.person) };
		X.CivvisSoloRestore = restore;
		-- InGame.lua's bulk show after a popup resets SetHide. Move the
		-- controls and their hit targets together. Leave the map input,
		-- diplomacy, popup and menu contexts in place (InGame.xml).
		for _, group in ipairs({"HUD", "TopLevelHUD", "PartialScreens", "WorldViewControls"}) do
			pcall(function()
				local layer = ContextPtr:LookUpControl("/InGame/" .. group);
				if not layer then return; end
				local x, y = layer:GetOffsetX(), layer:GetOffsetY();
				waitHUD.offsets[layer] = {x, y};
				layer:SetOffsetVal(x, 30000);
			end);
		end
		if UILens then pcall(hideYield, "Yield_Icons"); pcall(hideYield, "City_Yields"); end
		if Controls.TurnWait then Controls.TurnWait:SetHide(false); end
	end
end
local function protect(brief)
	X.CivvisSoloViewer, X.CivvisSoloRestore = view.me, restore;
	if UILens then
		for _, name in ipairs(LENS_LAYERS) do pcall(hideYield, name, brief and view.paint); end
	end
	if not brief and Options then
		local ok, menu = pcall(menuUp);
		for _, bus in ipairs(buses) do pcall(volume, bus, not (ok and menu)); end
	end
end
local function endView()
	restore();
	if heldKeys then pcall(keys, false); end
	if view == nil then return; end
	for layer, alpha in pairs(view.layers) do pcall(function() layer:SetAlpha(alpha); end); end
	for _, entry in pairs(view.buttons or {}) do pcall(function() entry.button:SetDisabled(entry.was); end); end
	if view.details then pcall(function() view.details:SetHide(false); end); end
	view = nil;
	if not waitHUD and Controls.TurnWait ~= nil then Controls.TurnWait:SetHide(true); end
end
local function beginView(open, brief, paint)
	if cfg.RequireHarness ~= true then return; end
	if view ~= nil and view.back then endView(); end
	if view ~= nil then
		-- A publication or a draw can split the pair. Cover even the
		-- old, already painted layers before letting Civ VI draw it.
		if view.paint and not paint then view.paint = nil; protect(true); end
		return;
	end
	view = { me = open.person, layers = {}, dark = 0, paint = paint };
	-- By the first callback the game can have changed either layer,
	-- even if its lens event is still pending. Restore what the person
	-- last saw. With Hide HUD on, the wait keeps both original states.
	if open.paired and open.mapYields and not waitHUD then
		for key, on in pairs(open.mapYields) do hidden[key] = on; end
	end
	protect(brief);
	pcall(keys, true);
	pcall(function()
		local wx, wy = UI.GetMapLookAtWorldTarget();
		view.wx, view.wy = wx, wy;
		view.zoom = UI.GetMapZoom();
		if gaze.battle and gaze.battle.open == open then
			view.zoom, view.combatZoom = gaze.battle.prior, gaze.battle.zoom;
		elseif gaze.goal and gaze.goal.zoom and gaze.goal.prior then
			view.zoom = gaze.goal.prior; -- still on its way back from a fight
		end
		view.x, view.y = UI.GetPlotCoordFromWorld(wx, wy);
	end);
	-- InGame.lua:161, plus the new turn strip. Leave the menu, diplomacy
	-- and end game accessible to the person.
	for _, group in ipairs({ "WorldViewControls", "HUD", "PartialScreens", "Screens", "TopLevelHUD", "Network" }) do
		pcall(function()
			local layer = ContextPtr:LookUpControl("/InGame/" .. group);
			if layer ~= nil then
				view.layers[layer] = layer:GetAlpha();
				layer:SetAlpha(0);
			end
		end);
	end
	-- Mod <AddUserInterfaces> contexts live under /InGame/AdditionalUserInterfaces
	-- (InGame.xml:132-133). Hide sibling mod panels during handoff while leaving
	-- this context (`ContextPtr`, owning TurnWait/Notice) visible.
	pcall(function()
		local extra = ContextPtr:LookUpControl("/InGame/AdditionalUserInterfaces");
		if extra ~= nil and extra.GetChildren ~= nil then
			for _, child in ipairs(extra:GetChildren() or {}) do
				if child ~= nil and child ~= ContextPtr then
					view.layers[child] = child:GetAlpha();
					child:SetAlpha(0);
				end
			end
		end
	end);
end
-- The seconds the HUD takes to fade back in between two rivals, and the
-- seconds of a handoff before the strip says what everybody waits for.
local FADE, PATIENCE = 0.3, 0.3;
local function fade(share)
	for layer, alpha in pairs(view.layers) do pcall(function() layer:SetAlpha(alpha * share); end); end
end
-- The rival's End Turn has not begun, so our player stays local until it does.
local function thinks(open)
	return open.close == nil and open.asked == nil and open.prepared == nil and not open.borrowed;
end
-- A diplomatic action can finish a turn in gameplay several frames
-- before the UI receives either local player change. Keep the UI's
-- handoff separate from the active turn until the return arrives.
local LATE = 5;
local function updateView(open, dt)
	local paired = X.CivvisSoloHandoff;
	if paired then
		if Game.GetLocalPlayer() ~= paired.person then
			-- Even a client that splits the two changes across frames
			-- must never draw the rival's yields or accept their input.
			beginView(paired, true);
		elseif view or not paired.paired then
			endView();
		else
			pcall(inspect, paired);
			if paired == open then return; end
			-- Only a lost event needs a timeout. Cover no frames while
			-- the person is still local and the changes are queued.
			paired.lag = (UI.IsProcessingMessages() or UI.IsGameCoreBusy()) and 0 or (paired.lag or 0) + dt;
			if paired.presses and paired.lag < LATE then return; end
			endView();
		end
	end
	if view == nil then
		restore();
		if heldKeys then pcall(keys, false); end
		return;
	end
	-- The core can release one seat before the interface has even seen
	-- it become local. Wait for our player and a quiet frame before showing
	-- anything. A rival can think for seconds, and in any game of Civ VI the
	-- person looks around their empire meanwhile (#11799). So each handoff
	-- hides the view by itself. While the next rival thinks, the map and the
	-- keys are theirs at once and the HUD fades in, which leaves no flash
	-- for one that is done in a moment.
	if Game.GetLocalPlayer() ~= view.me then
		if view.back then view.back = nil; fade(0); end
		-- A local ID can change one update before LocalPlayerChanged.
		-- Cover that update too, without ducking the audio for a frame.
		protect(paired and paired.paired and view.dark == 0);
		if not heldKeys then pcall(keys, true); end
		pcall(guardMenu);
		keepMap();
	elseif type(open) ~= "table" then
		if not UI.IsProcessingMessages() then endView(); else protect(); end
		return;
	elseif view.back or (thinks(open) and not UI.IsProcessingMessages()) then
		if heldKeys then pcall(keys, false); end
		restore();
		if not waitHUD and view.back == nil and Controls.TurnWait ~= nil then Controls.TurnWait:SetHide(true); end
		view.back = (view.back or 0) + dt;
		if view.back >= FADE then endView(); return; end
		fade(view.back / FADE);
		return;
	else
		protect();
	end
	view.dark = view.dark + dt;
	if not waitHUD and view.dark >= PATIENCE and Controls.TurnWait ~= nil then Controls.TurnWait:SetHide(false); end
end
if cfg.RequireHarness == true then
	if Events.Camera_Updated then Events.Camera_Updated.Add(keepMap); end
	local function earlyYield(layer)
		local open = X.CivvisSoloHandoff;
		if X.CivvisSoloRestore ~= restore or view or waitHUD or not open or not open.paired
				or not open.mapYields or open.mapYields[layer] == nil then return false; end
		local id = Game.GetLocalPlayer();
		-- A hotkey (WorldInput.lua:4032-4038) or a city preview can
		-- change the person's map between the last update and the switch.
		if id == open.person then
			local ok, on = pcall(UILens.IsLayerOn, layer);
			if ok then open.mapYields[layer] = on; end
		end
		-- Hiding one layer can leave the other showing the rival's map.
		if id ~= open.seat then return false; end
		beginView(open, true, open.paint);
		return true;
	end
	if Events.LensLayerOff then
		Events.LensLayerOff.Add(function(layer) earlyYield(layer); end);
	end
	if LuaEvents and LuaEvents.PlotInfo_HideYieldIcons then
		hear(LuaEvents.PlotInfo_HideYieldIcons, function() earlyYield(yields.Yield_Icons); end);
	end
	-- MinimapPanel.lua:242,525 can reapply the person's yield option
	-- during a switch. LensLayerOn may arrive a draw later. Leave
	-- the person's map alone while the switch is merely queued.
	if LuaEvents and LuaEvents.PlotInfo_ShowYieldIcons then
		hear(LuaEvents.PlotInfo_ShowYieldIcons, function()
			if X.CivvisSoloRestore ~= restore or earlyYield(yields.Yield_Icons) then return; end
			if waitHUD or (view and X.CivvisSoloViewer ~= nil) then
				pcall(hideYield, "Yield_Icons");
			end
		end);
	end
	if Events.LensLayerOn then
		Events.LensLayerOn.Add(function(layer)
			-- A minimap or lens refresh can happen between frames.
			if X.CivvisSoloRestore ~= restore or earlyYield(layer) or hidden[layer] == nil then return; end
			if not X.CivvisSoloViewer and not heldIcon(layer) then return; end
			if layer == yields.Yield_Icons or layer == yields.City_Yields then
				-- A late notification may refer to an already hidden layer.
				pcall(hideYield, layer == yields.Yield_Icons and "Yield_Icons" or "City_Yields");
			else
				pcall(UILens.ToggleLayerOff, layer);
			end
		end);
	end
	if ContextPtr.SetInputHandler then
		-- Legacy 2-arg handler receives (uiMsg, wParam) (FrontEnd/Mods.lua:847).
		-- Pass KeyUp and Mouse*Up through so held keys/buttons tracked by mods
		-- (WASD Camera Panning, Detailed Map Tacks, CQUI) never stick down.
		ContextPtr:SetInputHandler(function(uiMsg, key)
			if view == nil or Game.GetLocalPlayer() == view.me or key == Keys.VK_ESCAPE then
				return false;
			end
			if uiMsg ~= nil then
				if KeyEvents ~= nil and uiMsg == KeyEvents.KeyUp then return false; end
				if MouseEvents ~= nil and (uiMsg == MouseEvents.LButtonUp
						or uiMsg == MouseEvents.RButtonUp
						or uiMsg == MouseEvents.MButtonUp
						or uiMsg == MouseEvents.PointerUp) then
					return false;
				end
			end
			return true;
		end);
	end
end
-- ExposedMembers survives Load Game. Drop the old grant reports as we
-- leave, even if the next game loads no bonus script. Clearing at startup
-- can lose real opening grants from either the controller or AI fix.
local thisMark = X.CivvisSoloMark;
-- CameraManager.lua:12-54 follows fights involving the observer.
-- During a handoff keepMap would immediately undo that pan. Admit only
-- events visible to the person and pin the view at that new location
-- instead. Never trust the temporary local player's visibility.
if cfg.RequireHarness == true then
	local fighting;
	-- UnitFlagManager.lua:1730-1733 indexes combat by role. In a Mac
	-- ranged attack slot 1 held the defender and slot 2 was unused.
	local combatants = CombatVisType and { CombatVisType.ATTACKER, CombatVisType.DEFENDER };
	local function follow(owner, x, y, unitID, visible, members)
		local open = X.CivvisSoloOpen;
		if not thisMark or X.CivvisSoloMark ~= thisMark or not open or owner ~= open.seat
				or not (X.CivvisSoloSeats or listed)[owner] or GameConfiguration.IsAnyMultiplayer() then return; end
		local me = open.person;
		if me == nil or owner == me or Game.GetLocalObserver() ~= me or menuUp() then return; end
		local sight = PlayersVisibility and PlayersVisibility[me];
		if not sight or not sight:IsVisible(x, y) then return; end
		local style = Options.GetUserOption("Gameplay", "LookAtPlayerOffTurnCombat");
		if style ~= 1 and style ~= 2 then return; end
		local defender = members and members[CombatVisType.DEFENDER];
		local own = defender and defender.playerID == me;
		if unitID ~= nil then
			-- TutorialUIRoot.lua:2469. A visible tile is insufficient for
			-- stealth units, including submarines. Ignore stale destinations.
			-- On Mac, UnitMoveComplete omits visibleToLocalPlayer.
			-- Respect an explicit veto and always check the observer below.
			if fighting == open or visible == false or UserConfiguration.IsQuickMovement() then return; end
			local unit = UnitManager.GetUnit(owner, unitID);
			if not unit or not sight:IsUnitVisible(unit) or unit:GetX() ~= x or unit:GetY() ~= y then return; end
		else
			if UserConfiguration.IsQuickCombat() then return; end
			-- UnitFlagManager.lua:1714-1733 identifies units by component.
			-- A visible plot can still hold a hidden submarine. Fights
			-- against the person are already shown by CameraManager.
			if not own and ComponentType and ComponentType.UNIT ~= nil then
				for _, role in ipairs(combatants) do
					local member = members[role];
					if member and member.componentType == ComponentType.UNIT then
						local unit = UnitManager.GetUnit(member.playerID, member.componentID);
						if not unit or not sight:IsUnitVisible(unit) then return; end
					end
				end
			end
			-- A missing CombatVisEnd must not hold any later rival's camera.
			fighting = open;
		end
		-- CameraManager shows the person a fight of their own all the same.
		pcall(gaze.watch, open, 0);
		if not own and (gaze.left > 0 or gaze.opened or gaze.picked) then return; end
		-- The person's own level, while a fight on this seat's turn holds
		-- another or the map is still on its way back from one. Reading
		-- the map then would keep the combat level, or one in between.
		local battle = gaze.battle and gaze.battle.open == open and gaze.battle or nil;
		local home = battle and battle.prior or gaze.goal and gaze.goal.zoom and gaze.goal.prior or nil;
		gaze.goal = { x = x, y = y };
		-- CameraManager.lua:37-61 remembers the prior zoom for the
		-- person's own battles and restores it at CombatVisEnd. Do the
		-- same for a visible fight between rivals in Move and Zoom mode.
		local zoom, prior;
		if members and style == 2 and UI.SetRestoreMapZoom and UI.RestoreMapZoom then
			pcall(function()
				local level = Options.GetUserOption("Gameplay", "LookAtPlayerOffTurnCombatZoomLevel");
				local current = UI.GetMapZoom();
				if type(level) ~= "number" or type(current) ~= "number" then return; end
				zoom, prior = level, home or current;
			end);
		end
		-- A move on the way back leaves the zoom to finish by itself.
		gaze.goal.zoom, gaze.goal.prior = zoom ~= nil or home ~= nil, prior or home;
		if view and not view.back then
			view.wx, view.wy = nil, nil; -- the new visible action takes precedence
			view.x, view.y, view.combatZoom = x, y, zoom;
			keepMap();
		elseif zoom then
			UI.LookAtPlot(x, y, zoom);
		else
			UI.LookAtPlot(x, y);
		end
		if zoom then
			-- CameraManager has already set the level for the person's own
			-- fight, from the map as it stood.
			if not own or home then UI.SetRestoreMapZoom(prior); end
			gaze.battle = { open = open, prior = prior, zoom = zoom, restore = not own or battle ~= nil and battle.restore };
		end
	end
	if Events.UnitMoveComplete then
		Events.UnitMoveComplete.Add(function(owner, id, x, y, visible)
			if id ~= nil and X.CivvisSoloOpen then pcall(follow, owner, x, y, id, visible); end
		end);
	end
	if Events.CombatVisBegin and Events.CombatVisEnd then
		Events.CombatVisBegin.Add(function(members)
			local attacker = members and CombatVisType and members[CombatVisType.ATTACKER];
			if not attacker then return; end
			pcall(follow, attacker.playerID, members.x, members.y, nil, nil, members);
		end);
		Events.CombatVisEnd.Add(function()
			fighting, gaze.battle = nil, nil;
			if view and view.combatZoom then
				view.combatZoom = nil;
				keepMap();
			end
		end);
	end
end
-- "Opponent animations" in Advanced Setup (rivals/CivvisSetup.sql), as in Civ VI unless chosen.
-- Civ VI plays every march and battle in the person's sight before it lets a turn end,
-- and a rival's order waits for it too. At the end of the rivals' turns alone that was
-- 7 s of a round of 19 to 21 on turns 89 to 92 of a Huge game (#13714).
--
-- `fast` plays them at three times the speed with Civ VI's own command `timescale`
-- (Automation_Profile.lua:208 gives commands this way). 60 recorded games ran at 3 from
-- turn 1 on. Quick Combat leaves 0.66 s of a battle; a scale of 2 made it 0.38 (#3966).
-- Only while one plays: the rest of the map, a talk and the menu keep their pace.
-- `skip` turns Civ VI's own two quick settings on, as Options.lua:237-238 does in a
-- running game. What the person chose stays in `Options` and comes back from there, so a
-- choice made on the options screen while rivals play is kept as well.
--
-- Neither in the turn of anybody the person is at war with, barbarians included: an
-- attack on them is theirs to see.
local hurry = { FAST = 3, ui = 0, wall = 0 };
function hurry.peaceful(pid)
	local me = X.CivvisSoloPerson;
	return me ~= nil and pid ~= nil and pid ~= me and not GameConfiguration.IsAnyMultiplayer()
		and Players[me]:GetDiplomacy():IsAtWarWith(pid) == false;
end
-- All contexts read the real time from `rate` (CivvisSoloSeat.lua). The planner takes the
-- scale for its own (CivvisSoloEmbedded.lua, `advance`).
function hurry.pace()
	local rate = X.CivvisSoloMark == thisMark and hurry.rate;
	if not rate then return; end
	local want = hurry.mode == "fast" and (hurry.march or hurry.battle) and gaze.left <= gaze.PAUSE - 0.5
		and hurry.peaceful(hurry.seat) and not mapCovered() and hurry.FAST or 1;
	if want == rate.scale then return; end
	local ui = UI.GetElapsedTime();
	if not pcall(function() AutoProfiler.RunCommand("timescale " .. want); end) then hurry.mode = nil; return; end
	rate.offset = ui / rate.scale + rate.offset - ui / want;
	rate.scale, X.CivvisTimeScale = want, want;
	if hurry.works == nil then hurry.check(ui, want); end
end
-- Where the command does nothing, Civ VI's clock runs no faster with it than SQLite's,
-- and after a second of it in all it is not given again.
function hurry.check(ui, want)
	local ok, rows = pcall(DB.Query, "SELECT (julianday('now') - 2440587.5) * 86400 AS seconds");
	local wall = ok and type(rows) == "table" and rows[1] and tonumber(rows[1].seconds);
	local from = hurry.from;
	hurry.from = want > 1 and wall and { ui = ui, wall = wall } or nil;
	if want > 1 or not from or not wall then return; end
	hurry.ui, hurry.wall = hurry.ui + ui - from.ui, hurry.wall + wall - from.wall;
	if hurry.wall < 1 then return; end
	hurry.works = hurry.ui > hurry.wall * 2;
	if not hurry.works then hurry.mode = nil; end
	pcall(function()
		Automation.Log(string.format("CIVVIS_SOLO animations seconds=%.2f shown=%.2f works=%s\n", hurry.wall, hurry.ui, tostring(hurry.works)));
		Automation.Log("CIVVIS_SOLO .\n");
	end);
end
-- Each draw: real seconds from Civ VI's.
function hurry.draw(dt)
	local rate = hurry.rate;
	if not rate then return dt; end
	local scale = rate.scale;
	if hurry.march or hurry.battle then
		-- An end that never came does not hold the scale for longer.
		hurry.long = (hurry.long or 0) + dt / scale;
		if hurry.long > LATE then hurry.march, hurry.battle = nil, nil; end
	end
	pcall(hurry.pace);
	return dt / scale;
end
function hurry.turn(pid)
	if X.CivvisSoloMark ~= thisMark then return; end
	if pid ~= hurry.seat then hurry.seat, hurry.march, hurry.battle = pid, nil, nil; end
	pcall(hurry.pace);
	if hurry.mode ~= "skip" then return; end
	local hide = hurry.peaceful(pid);
	for name, quick in pairs({ QuickMovement = UserConfiguration.IsQuickMovement, QuickCombat = UserConfiguration.IsQuickCombat }) do
		local own = Options.GetUserOption("Gameplay", name);
		if (own == 0 or own == 1) and not UserConfiguration.IsValueLocked(name) then
			local want = hide or own == 1;
			if quick() ~= want then UserConfiguration.SetValue(name, want and 1 or 0); end
		end
	end
end
function hurry.choose(mode)
	hurry.mode = (mode == "skip" or mode == "fast" and tonumber(X.CivvisTimeScale or 1) == 1) and mode or nil;
	if hurry.mode == "fast" then
		hurry.rate = { scale = 1, offset = 0 };
		X.CivvisSoloRate = hurry.rate;
	end
end
if Events.PlayerTurnActivated then
	local function on(name, f) if Events[name] then hear(Events[name], f); end end
	local function plays(what, value)
		return function()
			if not hurry.rate then return; end
			hurry[what], hurry.long = value, 0;
			pcall(hurry.pace);
		end;
	end
	on("PlayerTurnActivated", function(pid) pcall(hurry.turn, pid); end);
	on("LocalPlayerTurnBegin", function()
		if Game.GetLocalPlayer() == X.CivvisSoloPerson then pcall(hurry.turn, X.CivvisSoloPerson); end
	end);
	-- War declared in the middle of a rival's turn: what follows is shown.
	on("DiplomacyDeclareWar", function() if hurry.seat then pcall(hurry.turn, hurry.seat); end end);
	on("UnitMoved", plays("march", true));
	on("GameCoreEventPlaybackComplete", plays("march", nil));
	on("CombatVisBegin", plays("battle", true));
	on("CombatVisEnd", plays("battle", nil));
end
if ContextPtr.SetShutdown then
	ContextPtr:SetShutdown(function()
		pcall(hurry.turn, X.CivvisSoloPerson);
		if hurry.rate then X.CivvisSoloRate, X.CivvisTimeScale = nil, nil; end
		endView();
		restore(true);
		for _, h in ipairs(heard) do pcall(h[1].Remove, h[2]); end
		if cfg.SoloEmbedded == true then CivvisEmbedded.shutdown(); end
		if X.CivvisSoloMark == thisMark then
			X.CivvisSoloApp, X.CivvisSoloReselect = nil, nil;
			X.CivvisRivalsEngine, X.CivvisRivalsAppLane, X.CivvisRivalsTactics = nil, nil, nil;
			X.CivvisHandicapReports, X.CivvisHandicapRelayed = nil, nil;
		end
		thisMark = nil;
	end);
end
-- An open session holds the end of a turn, and Civ VI opens some for a rival's seat by
-- itself. They are closed here; the person's is theirs (`talking`).
--
-- Never in the same breath as End Turn: the next rival's turn then began while the
-- session was still closing, and the game core stopped (solo-20261224T053607Z t13).
local function closeSessions(open)
	local closed = false;
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= open.seat and other ~= person() then
			local session = DiplomacyManager.FindOpenSessionID(open.seat, other);
			if session ~= nil then
				open.shutting = open.shutting or {};
				open.shutting[session], closed = true, true;
				DiplomacyManager.CloseSession(session);
			end
		end
	end
	return closed;
end
-- An offer or an answer can also be left waiting with no session to close (the person
-- put an offer's screen away, or Civ VI's own code asked something), and it holds the
-- open seat's turn for good: closing or withdrawing it only files it again. Turned
-- down inside a session asked for from the OTHER side, it is gone and the turn ends at
-- once (solo-20261224T075119Z t16-t24, 20261224T083122Z t12). One a call; true while
-- there is one.
local stuck = nil;
--
-- With the person it shows on their screen as a refusal, so theirs waits until the turn
-- has been refused a good while longer.
local function release(open)
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= open.seat and (other ~= person() or (open.presses or 0) >= 8) and (DealManager.HasPendingDeal(open.seat, other) == true
				or DealManager.HasPendingDeal(other, open.seat) == true) then
			stuck = { seat = open.seat, other = other, wait = 0 };
			DiplomacyManager.RequestSession(other, open.seat, "MAKE_DEAL");
			return true;
		end
	end
	return false;
end
-- Its second half, a moment later: before anything else looks at that session, and
-- also when asking for it was enough to end the turn.
local function released(dt)
	if stuck == nil then return false; end
	stuck.wait = stuck.wait + dt;
	if stuck.wait >= (stuck.after or 0.05) then
		local seat, other = stuck.seat, stuck.other;
		stuck = nil;
		pcall(DealManager.SendWorkingDeal, DealProposalAction.REJECTED, seat, other);
		local session = DiplomacyManager.FindOpenSessionID(seat, other);
		if session ~= nil then DiplomacyManager.CloseSession(session); end
	end
	return true;
end

-- Ask the core to finish moves and make the seat local. In a saved game
-- (parity-v8soloback-20261225T112414Z) all 339 requests made in that same
-- call still went to player 0. Wait for the interface to catch up.
-- Once the rival is local the interface knows whether End Turn was
-- taken. Late operations can arrive in the next seat's turn (237 sent
-- after completion in parity-back58b-20261225T123326Z).
local function leaving(open)
	return X.CivvisSoloOpen ~= open or (open.borrowed and (Game.GetLocalPlayer() ~= open.seat
		or UI.HasSentTurnComplete() or not Players[open.seat]:IsTurnActive()
		or UI.IsProcessingMessages() or UI.IsGameCoreBusy()));
end
-- On Clans t17 the person's sent flag survived the change to the first
-- rival. It cleared on the return, half a second before the next switch.
-- Never override a flag first seen on the rival, auto-end or a deal.
-- The first rival to switch need not be the first to play: those before it can end
-- without a switch (`quietly`) and leave the flag. Missed there, rival 6 of a Huge
-- game switched twice in each of two rounds, 1.1 s a time with 60% of the map known.
local function readyToEnd(open)
	return Game.GetLocalObserver() == open.seat and not UI.IsProcessingMessages() and not UI.IsGameCoreBusy()
		and UserConfiguration.IsAutoEndTurn() == false and UI.CanEndTurn() == true
		and EndTurnBlockingTypes.NO_ENDTURN_BLOCKING ~= nil
		and NotificationManager.GetFirstEndTurnBlocking(open.seat) == EndTurnBlockingTypes.NO_ENDTURN_BLOCKING;
end
local function endTurn(open)
	if not UI.HasSentTurnComplete() then
		UI.RequestAction(ActionTypes.ACTION_ENDTURN, { REASON = "UserForced" });
	elseif open and open.personSent and open.presses == 1 then
		-- Use the normal, unforced button (ActionPanel.lua:571). If any
		-- of its checks are unavailable keep the usual wait for a return.
		local ok, ready = pcall(readyToEnd, open);
		if ok and ready then UI.RequestAction(ActionTypes.ACTION_ENDTURN); end
	end
end
-- NotificationPanel.lua:1794 and this context can see the new local
-- player in either order. Cover it at the first callback. A different
-- listener can repaint before the second, ahead of the lens events.
local function coverSwitch(open, publishing)
	if not thisMark or X.CivvisSoloMark ~= thisMark or X.CivvisSoloHandoff ~= open
			or Game.GetLocalPlayer() ~= open.seat then return; end
	if view and not view.back and UILens and not (publishing and view.paint) then
		for _, name in ipairs(ICONS) do pcall(hideYield, name); end
	end
	-- Between callbacks in one publication keep the person's static
	-- paint. At publication end, cover it too if the rival is still local.
	beginView(open, true, not publishing and open.paired and open.paint);
end
-- Gameplay cannot target End Turn at another seat. During this UI
-- callback Civ VI has applied the first change but not yet the return.
-- Both normally arrive between draws, with no need to mute the mixer
-- or fade the HUD. Never act on an old load, an echo or the person's turn.
local canPair = cfg.RequireHarness == true and Events.LocalPlayerChanged ~= nil;
local moving, combat;
local function notePlaybackActivity(owner)
	local open = X.CivvisSoloOpen;
	if type(open) == "table" and not open.close and (owner == nil or open.seat == owner) then
		open.activity = true;
		if cfg.SoloEmbedded == true and CivvisEmbedded and CivvisEmbedded.noteActivity then
			CivvisEmbedded.noteActivity(open);
		end
	end
end
if Events.UnitMoveComplete then
	Events.UnitMoveComplete.Add(function(owner) notePlaybackActivity(owner); end);
end
if not canPair then
	if Events.UnitMoved then
		Events.UnitMoved.Add(function(owner) notePlaybackActivity(owner); end);
	end
	if Events.CombatVisBegin then
		Events.CombatVisBegin.Add(function(members)
			local attacker = type(members) == "table" and CombatVisType and members[CombatVisType.ATTACKER];
			notePlaybackActivity(type(attacker) == "table" and attacker.playerID or nil);
		end);
	end
end
if canPair then
	-- A restored slot takes a network update to change. Once the
	-- turn really ends, request its release in time for the next
	-- activation. The core still checks it there and closes the turn.
	if Events.PlayerTurnDeactivated then
		Events.PlayerTurnDeactivated.Add(function(id)
			local open = X.CivvisSoloOpen;
			if not open or id ~= open.seat or not open.reclaimed or open.unmarked or open.borrowed
					or not thisMark or X.CivvisSoloMark ~= thisMark or Players[id]:IsTurnActive() then return; end
			open.unmarked = X.CivvisSoloMark(id, false);
		end);
	end
	-- UnitMoveComplete can precede the animation by seconds. On Huge
	-- t215 it arrived with UnitMoved, then three more seconds of the
	-- march played while both busy flags were false. Wait for the same
	-- playback boundary as the game's UnitFlagManager.lua:2036.
	if Events.UnitMoved and Events.GameCoreEventPlaybackComplete then
		Events.UnitMoved.Add(function(owner)
			local open = X.CivvisSoloOpen;
			if open and open.seat == owner then
				moving = open;
				notePlaybackActivity(owner);
			end
		end);
		Events.GameCoreEventPlaybackComplete.Add(function()
			if moving and moving == X.CivvisSoloOpen then notePlaybackActivity(moving.seat); end
			moving = nil;
		end);
	end
	if Events.CombatVisBegin and Events.CombatVisEnd then
		Events.CombatVisBegin.Add(function(members)
			combat = X.CivvisSoloOpen;
			local attacker = type(members) == "table" and CombatVisType and members[CombatVisType.ATTACKER];
			notePlaybackActivity(type(attacker) == "table" and attacker.playerID or nil);
		end);
		Events.CombatVisEnd.Add(function()
			if combat and combat == X.CivvisSoloOpen then notePlaybackActivity(combat.seat); end
			combat = nil;
		end);
	end
	-- After a move, a batch can publish the new local ID before either
	-- change is delivered. Protect the view as soon as the batch ends
	-- (CityBannerManager.lua:2939). Only LocalPlayerChanged may submit.
	if Events.GameCoreEventPublishComplete then
		Events.GameCoreEventPublishComplete.Add(function()
			local open = X.CivvisSoloHandoff;
			-- PlotInfo.lua:655-658 can run after our listener. Check both
			-- layers even if the player change already covered the HUD.
			if open and open.paired then coverSwitch(open, true); end
		end);
	end
	Events.LocalPlayerChanged.Add(function(player)
		local open = X.CivvisSoloHandoff;
		if not open or not thisMark or X.CivvisSoloMark ~= thisMark then return; end
		local id = Game.GetLocalPlayer();
		if player ~= nil and player ~= id then return; end
		if id == open.person and view then
			local previous = view;
			endView();
			-- A deal may already have advanced gameplay. Later listeners
			-- can recognize the return, but only in this UI context.
			open.returned = thisMark;
			-- This pair can arrive after the callback wait. If diplomacy
			-- disabled End Turn, start the wait for acceptance here too.
			if open.paired and not open.prepared and not open.submitted then open.ending = -0.35; end
			if open.inspected or open.inspectedUnit then pcall(reselect, open); end
			pcall(refocus, open, previous);
		elseif id == open.seat then
			coverSwitch(open);
			-- An embassy or denouncement queued with the switch can end
			-- this turn itself. The UI can still say active after Civ VI
			-- has disabled End Turn (ActionPanel.lua:152).
			if X.CivvisSoloOpen == open and open.paired and open.presses == open.pairPress and not open.submitted
					and Players[id]:IsTurnActive() and Players[id]:IsTurnActiveComplete() then
				open.submitted = true;
				-- Even a late submission gets the normal wait for acceptance.
				open.prepared = open.prepared or 0;
				endTurn(open);
			end
		end
	end);
end
local switched = nil; -- the turn of the last switch
local function press(open, waking)
	if open.asked ~= nil or open.prepared ~= nil or leaving(open) then return; end
	if not waking then
		if X.CivvisSoloHandoff and X.CivvisSoloHandoff ~= open then return; end
		-- A turn may still be active after a successful round trip.
		-- Retry once without muting, only if this UI saw the return and
		-- the person has both the map and control again. A lost change
		-- or a second refusal still needs the covered path.
		local retry = open.presses == 1 and thisMark and open.returned == thisMark
			and not view and Game.GetLocalObserver and Game.GetLocalObserver() == open.person
			and not UI.IsProcessingMessages() and not UI.IsGameCoreBusy()
			and Players[open.seat]:IsTurnActive() and Players[open.seat]:IsTurnActiveComplete();
		if canPair and (not open.presses or retry) and not open.borrowed and Game.GetLocalPlayer() == open.person then
			if view then endView(); end
			open.personSent = not open.presses and open.markConfirmed and open.close == "agent" and not open.words and not open.missions
				and UI.HasSentTurnComplete() == true and Game.GetLocalObserver and Game.GetLocalObserver() == open.person
				and switched ~= open.turn;
			open.pairPress = (open.presses or 0) + 1;
			open.submitted, open.returned, open.waits = nil, nil, nil;
			pcall(inspect, open);
			X.CivvisSoloHandoff, open.paired, open.coverView = open, true, coverSwitch;
			X.CivvisSoloViewer, X.CivvisSoloRestore = open.person, restore;
		else
			X.CivvisSoloHandoff, open.paired = nil, nil;
			beginView(open);
		end
		switched = open.turn;
	end
	open.asked, open.waking = 0, waking;
	UI.RequestPlayerOperation(open.seat, PlayerOperations.EXECUTE_SCRIPT, { OnStart = "CivvisSoloPressed" });
end
local function returned(open)
	return thisMark and open.returned == thisMark and open.presses == open.pairPress;
end
local function pressing(open, dt)
	local phase = open.prepared ~= nil and "prepared" or "asked";
	if open[phase] == nil then return false; end
	open[phase] = open[phase] + dt;
	if UI.IsGameCoreBusy() or UI.IsProcessingMessages() or X.CivvisSoloOpen ~= open then return true; end
	if phase == "prepared" and open.paired then
		-- A lost callback or a refusal still goes through finish's
		-- session checks before another attempt. Allow several updates
		-- for the game to publish a slow draw.
		if not open.submitted then
			open.waits = (open.waits or 0) + 1;
			if open.waits <= 3 or open.prepared < 0.35 then return true; end
			-- The core already switched. A delayed event can still
			-- deliver the request, so don't queue a second switch.
			if Game.GetLocalPlayer() == open.seat and open.prepared < LATE then return true; end
		end
		-- The UI can still publish both changes while finish checks for
		-- sessions before a retry. Keep the notification and view guards
		-- until the return or until press takes over with a covered switch.
		if open.submitted or X.CivvisSoloHandoff ~= open then open.paired = nil; end
		open.prepared = nil;
		-- A diplomatic message can finish the turn without a UI
		-- request. Give the observed return the same settling time.
		open.ending = (open.submitted or returned(open)) and -0.35 or 0;
	elseif phase == "prepared" and Game.GetLocalPlayer() == open.seat and Players[open.seat]:IsTurnActive() then
		open.prepared = nil;
		endTurn();
		open.ending = -0.35;
	elseif open[phase] >= LATE then
		-- The core took no operation. Retry through the core on a live
		-- turn. Only a seat already gone can be let go here.
		open[phase] = nil;
		if not open.borrowed and not Players[open.seat]:IsTurnActive() then X.CivvisSoloRelease(open); end
	end
	return true;
end

-- The game core changes its lists of open talks and deals as it works. Civ VI has crashed
-- where one was looked up at that moment (`rested` below), and twice 0.1 s after one was
-- opened then (hot seat, 2026-12-31). So in a rival's turn all of that waits until the
-- core rests, for `most` seconds of work without a pause (`open.work`, counted once a
-- frame): a message can stay pending until End Turn.
local function working(open, most)
	return (open.work or 0) < most and (UI.IsGameCoreBusy() or UI.IsProcessingMessages());
end
-- The person is in a leader's screen: that rival's session, or nil. Everybody
-- waits for them, as in any game of Civ VI. With nobody in the seat (a game between
-- the rivals only) it is closed after a while.
local talked = 0;
local function talking()
	local me = person();
	for _, other in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if other ~= me then
			local session = DiplomacyManager.FindOpenSessionID(other, me);
			if session ~= nil then return session; end
		end
	end
	return nil;
end
-- Reserve the next seat. A blocked mark can be retried once in finish.
local function ready(open)
	if open.marked ~= nil then return false; end
	open.marked = X.CivvisSoloAfter(open.seat) or false;
	if open.marked then
		local marked = X.CivvisSoloMark(open.marked, true);
		open.retryMark = marked == false and (cfg.SoloEmbedded == true
			or (X.CivvisSoloApp ~= nil and open.close == "agent"));
	end
	return open.marked ~= false;
end
-- Civ VI's own remarks (thanks for a friendship, a warning about troops) can be left
-- waiting too, for the core brings them up only when it next has something to do. With
-- the turn played it has nothing, and everybody waited for an answer to a remark nobody
-- could see (single-20261224T123958Z t18, for good).
-- Give it a script operation to process without making the rival local
-- while the person is trying to answer. Still not there after
-- `LATE` seconds, it is closed.
--
-- So is a leader's screen with nothing on it to press: Civ VI takes its trade screen away
-- with the person's answer, ignores Escape until the next statement comes, and once none
-- came (single-20261224T165033Z t58).
local unseen, woken = 0, 0;
local function blank()
	for _, part in ipairs({ "ConversationContainer", "OverviewContainer", "VoiceoverTextContainer" }) do
		local box = ContextPtr:LookUpControl("/InGame/DiplomacyActionView/" .. part);
		if box == nil or not box:IsHidden() then return false; end
	end
	return not shows("DiplomacyDealView");
end
local function waitForPerson(open, dt)
	if working(open, 0.5) then return open.talking == true; end
	local session = talking();
	open.talking = session ~= nil;
	if session == nil then talked, unseen, woken = 0, 0, 0; return false; end
	open.checkingMark = nil;
	open.ending = 0;
	talked = talked + dt;
	if cfg.RequireHarness ~= true and talked > (tonumber(cfg.SoloTalkSeconds) or 5) then
		talked = 0;
		DiplomacyManager.CloseSession(session);
	elseif (shows("DiplomacyActionView") or shows("DiplomacyDealView")) and not blank() then
		unseen, woken = 0, 0;
	else
		unseen, woken = unseen + dt, woken + dt;
		if unseen >= LATE then
			unseen = 0;
			DiplomacyManager.CloseSession(session);
		elseif woken >= 0.5 then
			woken = 0;
			if not ready(open) then press(open, true); end
		end
	end
	return true;
end

-- What the open seat has to say to another rival (CivvisSoloSeat.lua), the next thing.
-- What it left unsaid in an earlier turn is dropped.
local function nextAsk(open)
	local list = X.CivvisSoloAsks ~= nil and X.CivvisSoloAsks[open.seat] or {};
	for i = #list, 1, -1 do
		if list[i].turn ~= open.turn then table.remove(list, i); end
	end
	for i, ask in ipairs(list) do
		if ask.kind == "ACCEPTED" and ask.to ~= person() and (X.CivvisSoloSeats or listed)[ask.to] then
			return table.remove(list, i);
		end
	end
	return nil;
end

-- The proposal, the other engine's answer and the deal the game validated must
-- describe the same exchange. Civ VI can reorder items. Match each only once.
local function sameTerms(a, b)
	if #a ~= #b then return false; end
	local used = {};
	for _, item in ipairs(a) do
		local found;
		for i, term in ipairs(b) do
			if not used[i] and item.from == term.from and item.kind == term.kind
					and item.sub == term.sub and item.value == term.value
					and item.war_type == term.war_type
					and item.locked == term.locked
					and item.amount == term.amount and item.duration == term.duration then
				used[i], found = true, true;
				break;
			end
		end
		if not found then return false; end
	end
	return true;
end

-- Both the seat and this context read the same fields. Keep only plain values:
-- the agent will use the working deal again while this one waits.
local function readTerms(from, to, expected)
	local deal = DealManager.GetWorkingDeal(DealDirection.OUTGOING, from, to);
	local items, along = {}, 0;
	for item in deal:Items() do
		-- What a city brings with it, a resource or a Great Work, Civ VI adds by itself
		-- (DiplomacyDealView.lua:2286). It is no term: counted as one, every trade for such
		-- a city looked changed and was dropped (35 of 50 offers to a person, 2027-01-02).
		if deal.GetItemParent ~= nil and deal:GetItemParent(item) ~= nil then
			along = along + 1;
		else
			local owner, kind = item:GetFromPlayerID(), item:GetType();
			if (owner ~= from and owner ~= to) or kind == nil then return nil; end
			local term = { from = owner, kind = kind, amount = item:GetAmount(), duration = item:GetDuration() or 0 };
			if item.IsLocked ~= nil and item:IsLocked() == true then term.locked = true; end
			if kind ~= DealItemTypes.GOLD and kind ~= DealItemTypes.FAVOR then
				term.sub, term.value = item:GetSubType(), item:GetValueType();
				if kind == DealItemTypes.AGREEMENTS and DealAgreementTypes and DealAgreementTypes.JOINT_WAR
						and term.sub == DealAgreementTypes.JOINT_WAR then
					term.war_type = item:GetParameterValue("WarType");
					if type(term.war_type) ~= "number" or type(term.value) ~= "number" then return nil; end
				end
			end
			items[#items + 1] = term;
		end
	end
	if #items == 0 or #items + along ~= deal:GetItemCount() then return nil; end
	if expected ~= nil and not sameTerms(items, expected) then return nil; end
	return items;
end
X.CivvisSoloTerms = function(from, to, expected)
	local ok, items = pcall(readTerms, from, to, expected);
	if ok then return items; end
end

-- Civ VI's deal screen has "Stop asking" on every Great Work, city and pact that a rival
-- wants from the person (DiplomacyDealView.lua:1637-1653). Civ VI's AI keeps to it, but the
-- offers made here are not its own. So what the person marked is kept for each rival, as
-- ",kind:which:value,", and in their save as well (CivvisSolo.lua, `CivvisSoloHeard`).
local function markable(kind, sub, value)
	if kind == nil or (kind ~= DealItemTypes.GREATWORK and kind ~= DealItemTypes.CITIES
			and kind ~= DealItemTypes.AGREEMENTS) then return nil; end
	return "," .. tostring(kind) .. ":" .. tostring(sub) .. ":" .. tostring(value) .. ",";
end
local function unwanted(seat, term, item)
	local key = markable(term.kind, term.sub, term.value);
	if key == nil then return false; end
	if string.find((X.CivvisSoloNever or {})[seat] or "", key, 1, true) then return true; end
	-- Civ VI's own word on it. An offer of peace is never held back for that.
	local ok, no = pcall(function() return item:IsUnacceptable(); end);
	return ok and no == true and not (term.kind == DealItemTypes.AGREEMENTS
		and DealAgreementTypes and term.sub == DealAgreementTypes.MAKE_PEACE);
end

-- Put the agreed terms on the open seat's side of the table,
-- item by item as the trade screen does (DiplomacyDealView.lua:870-879, :1336-1342).
-- False when it cannot be had as agreed: the goods are gone, or the Gold is spent, or
-- (`asks`, an offer to the person) they do not want to be asked for it.
local function lay(from, to, items, asks)
	DealManager.ClearWorkingDeal(DealDirection.OUTGOING, from, to);
	local deal = DealManager.GetWorkingDeal(DealDirection.OUTGOING, from, to);
	for _, term in ipairs(items) do
		local city = DealItemTypes.CITIES ~= nil and term.kind == DealItemTypes.CITIES;
		local item;
		if city then
			if type(term.sub) ~= "number" or type(term.value) ~= "number" then return false; end
			local receiver = term.from == from and to or from;
			item = deal:AddItemOfType(term.kind, term.from, receiver, term.sub, term.value);
		else
			item = deal:AddItemOfType(term.kind, term.from);
		end
		if item == nil then return false; end
		if term.kind ~= DealItemTypes.GOLD and term.kind ~= DealItemTypes.FAVOR then
			if term.sub ~= nil then item:SetSubType(term.sub); end
			if term.value ~= nil then item:SetValueType(term.value); end
		end
		if not city then item:SetDuration(term.duration); end
		if term.war_type ~= nil then item:SetParameterValue("WarType", term.war_type); end
		if term.locked and item.SetLocked ~= nil then item:SetLocked(true); end
		if not city and (term.amount or 0) > 0 then
			item:SetAmount(term.amount);
			if item:GetAmount() ~= term.amount then return false; end
		end
		if asks and term.from == to and unwanted(from, term, item) then return false; end
	end
	deal:Validate();
	return deal:IsValid() == true and X.CivvisSoloTerms(from, to, items) ~= nil;
end

-- A deal both engines have agreed to is made: the ACCEPTED alone, in a session with the
-- seat marked again for the moment it takes (or the session would end its turn). No
-- offer goes before it, for Civ VI would answer that for the other seat, and its answer
-- is left waiting and holds that seat's turn (eleven ways tried in
-- solo-20261224T075119Z; this one moved the exact Gold and left nothing behind).
--
-- Civ VI takes these in turn behind whatever it is busy with, a rival's army on the move
-- among them. Unmarked by a clock before the session was really closed, the seat lost the
-- rest of its turn (solo-20261224T082256Z t55, t58), so each step waits for the game to
-- say the one before is done, and goes on without that after `LATE` seconds. And each
-- waits until the core rests (`working`): four draws of it before the first, for it
-- begins with a seat's orders only a draw or two after they are given.
local deal = nil;
pcall(function()
	-- Other pairs trade and close their own screens while our requests wait
	-- in the core. Only the matching event can finish either wait.
	Events.DiplomacyDealEnacted.Add(function(from, to)
		if deal ~= nil and deal.step == 2 and
			((from == deal.seat and to == deal.to) or (from == deal.to and to == deal.seat)) then
			deal.made = tostring(from) .. ":" .. tostring(to);
		end
	end);
	Events.DiplomacySessionClosed.Add(function(session)
		if session == nil then return; end
		if deal ~= nil and deal.closing == session then deal.closed = true; end
		local open = X.CivvisSoloOpen;
		if type(open) ~= "table" then return; end
		if open.heldSession == session then open.heldClosed = true; end
		if open.shutting then
			open.shutting[session] = nil;
			if next(open.shutting) == nil then open.shutting, open.shut = nil, true; end
		end
	end);
end);
local function shut()
	local session = DiplomacyManager.FindOpenSessionID(deal.seat, deal.to);
	deal.closing = session;
	if session ~= nil then DiplomacyManager.CloseSession(session); end
	return session ~= nil;
end
-- True while one is under way.
local function trade(open, dt)
	if deal == nil then
		local ask = nextAsk(open);
		if ask == nil then return false; end
		deal = { seat = open.seat, turn = open.turn, to = ask.to, items = ask.items, wait = 0, calm = 0, step = 0 };
		return true;
	end
	if working(open, LATE) then
		deal.calm = 0;
		if deal.step == 0 then deal.wait = 0; end
		return true;
	end
	-- One slow frame does not use up the time that the game has for its answer.
	deal.wait, deal.calm = deal.wait + math.min(dt, 0.1), deal.calm + 1;
	if deal.step == 0 and deal.wait >= 0.05 and deal.calm >= 4 then
		deal.step, deal.wait = 1, 0;
		DiplomacyManager.RequestSession(deal.seat, deal.to, "MAKE_DEAL");
	elseif deal.step == 1 then
		local there = DiplomacyManager.FindOpenSessionID(deal.seat, deal.to) ~= nil;
		if not there and deal.wait <= 0.5 then return true; end
		local ok, laid = false, false;
		if there then ok, laid = pcall(lay, deal.seat, deal.to, deal.items); end
		-- The game may confirm the deal inside SendWorkingDeal itself.
		deal.step, deal.wait = 2, 0;
		deal.sent = ok and laid and pcall(DealManager.SendWorkingDeal, DealProposalAction.ACCEPTED, deal.seat, deal.to);
	elseif deal.step == 2 and deal.wait >= 0.05 and (deal.made ~= nil or not deal.sent or deal.wait >= LATE) then
		deal.step, deal.wait = shut() and 3 or 4, 0;
	elseif deal.step == 3 and (deal.closed or deal.wait >= LATE) then
		deal.step, deal.wait = 4, 0;
	elseif deal.step == 4 and deal.wait >= 0.1 then
		pcall(function()
			Automation.Log("CIVVIS_SOLO deal seat=" .. deal.seat .. " to=" .. deal.to .. " turn=" .. deal.turn
				.. " sent=" .. tostring(deal.sent) .. " made=" .. tostring(deal.made) .. "\n");
		end);
		deal = nil;
	end
	return true;
end

-- What the rivals say to the person is sent while the game core opens the person's own
-- turn (CivvisSolo.lua, `PlayerTurnStartComplete`), as Civ VI's computer players do it.
-- By then no rival's turn is open and no seat is marked. A moment later is too late: the
-- core has nothing more to do, and an offer sent then came up in the middle of a rival's
-- turn (single-20261224T122015Z t63).
--
-- Each rival says one thing a turn. One offer a turn from all of them together, and each
-- lets some turns pass before its next, or five of them would be at the door every turn.
-- A war or a denouncement is no question and is never held back.
--
-- An offer is only laid and sent: Civ VI then opens the screen for it by itself. In a
-- session asked for first, the two crossed, the screen shut at once and the offer was
-- left waiting (single-20261224T093510Z t55, t63, t67). Everything else is a session.
local offers, telling, showing, hearer = {}, {}, nil, nil;
local wants = {}; -- by seat: the terms of its last offer
local begun = {}; -- by seat: the turn on which it last began a talk
local function say(seat, ask)
	if ask.kind == "MAKE_DEAL" then
		local ok, laid = pcall(lay, seat, ask.to, ask.items, true);
		if not (ok and laid) then
			pcall(DealManager.ClearWorkingDeal, DealDirection.OUTGOING, seat, ask.to);
			return false;
		end
		wants[seat] = ask.items;
		DealManager.SendWorkingDeal(DealProposalAction.PROPOSED, seat, ask.to);
	else
		DiplomacyManager.RequestSession(seat, ask.to, ask.kind);
	end
	telling[seat] = 0;
	return true;
end
-- Whether a rival has something for the person.
local function speaks(seat, me)
	for _, ask in ipairs(X.CivvisSoloAsks ~= nil and X.CivvisSoloAsks[seat] or {}) do
		if ask.to == me then return true; end
	end
	return false;
end
-- What a rival has for the person; what it wanted to say two turns ago is old news.
local function word(seat, me, turn)
	local list = X.CivvisSoloAsks ~= nil and X.CivvisSoloAsks[seat] or {};
	for i = #list, 1, -1 do
		if turn - list[i].turn > 1 then table.remove(list, i); end
	end
	for i, ask in ipairs(list) do
		-- The game may have refused the war it is about.
		if ask.to == me and (not string.find(ask.kind, "WAR") or Players[seat]:GetDiplomacy():IsAtWarWith(me)) then
			return table.remove(list, i);
		end
	end
	return nil;
end
local function isPeaceDeal(items)
	local peace = DealAgreementTypes and DealAgreementTypes.MAKE_PEACE;
	if peace == nil or type(items) ~= "table" then return false; end
	for _, term in ipairs(items) do
		if term.kind == DealItemTypes.AGREEMENTS and term.sub == peace then return true; end
	end
	return false;
end
local function isAllianceDeal(items)
	local alliance = DealAgreementTypes and DealAgreementTypes.ALLIANCE;
	if alliance == nil or type(items) ~= "table" then return false; end
	for _, term in ipairs(items) do
		if term.kind == DealItemTypes.AGREEMENTS and term.sub == alliance then return true; end
	end
	return false;
end
X.CivvisSoloSpeak = function(me)
	local turn, offered = Game.GetCurrentGameTurn(), false;
	telling, showing, hearer = {}, nil, me;
	for seat = 0, 62 do
		if (X.CivvisSoloSeats or listed)[seat] then
			pcall(function()
				local mePlayer, seatPlayer = Players[me], Players[seat];
				local mDiplo = mePlayer and mePlayer.GetDiplomacy and mePlayer:GetDiplomacy();
				local sDiplo = seatPlayer and seatPlayer.GetDiplomacy and seatPlayer:GetDiplomacy();
				local alliedNow = (mDiplo and mDiplo.GetAllianceType and (tonumber(mDiplo:GetAllianceType(seat)) or -1) >= 0)
					or (sDiplo and sDiplo.GetAllianceType and (tonumber(sDiplo:GetAllianceType(me)) or -1) >= 0);
				if alliedNow then
					local allied = X.CivvisSoloAllied;
					local saved = mePlayer and mePlayer.GetProperty and mePlayer:GetProperty("CivvisSoloAllied1_" .. seat);
					if (type(allied) == "table" and allied[seat] ~= nil) or (type(saved) == "string" and saved ~= "") then
						if type(allied) == "table" then allied[seat] = nil; end
						UI.RequestPlayerOperation(me, PlayerOperations.EXECUTE_SCRIPT,
							{ OnStart = "CivvisSoloHeard", Target = seat, Turn = turn, Kind = "ALLIANCE" });
					end
				end
			end);
		end
		local ask = word(seat, me, turn);
		if ask ~= nil then
			local peace = ask.kind == "MAKE_DEAL" and isPeaceDeal(ask.items);
			local alliance = ask.kind == "MAKE_DEAL" and isAllianceDeal(ask.items);
			local offer = (ask.kind == "MAKE_DEAL" and not peace)
				or ask.kind == "DECLARE_FRIEND"
				or ask.kind == "DIPLOMATIC_DELEGATION"
				or ask.kind == "RESIDENT_EMBASSY";
			local last = offers[seat];
			local wait = offer and (offered or (last ~= nil and turn - last < (tonumber(cfg.SoloOfferTurns) or 6)));
			if not wait and say(seat, ask) then
				if offer then offered, offers[seat] = true, turn; end
				if alliance then
					local allied = X.CivvisSoloAllied or {};
					X.CivvisSoloAllied = allied;
					local prev = allied[seat];
					if prev == nil or prev.turn ~= turn then
						allied[seat] = { turn = turn, times = (prev ~= nil and prev.times or 0) + 1 };
						if (X.CivvisSoloSeats or listed)[seat] then
							pcall(UI.RequestPlayerOperation, me, PlayerOperations.EXECUTE_SCRIPT,
								{ OnStart = "CivvisSoloHeard", Target = seat, Turn = turn, Kind = "ALLIANCE" });
						end
					end
				end
			end
		end
	end
end
-- The button marks the item on the person's own copy of the offer and has the rival look at
-- it again. Its answer is the moment to read the mark, before or after the screen has copied
-- that answer. Civ VI's AI can mark things in an offer too: only what this rival had asked for
-- counts.
local function stopAsking(seat, me)
	local old = (X.CivvisSoloNever or {})[seat] or ",";
	local list = old;
	for item in DealManager.GetWorkingDeal(DealDirection.OUTGOING, me, seat):Items() do
		local key = item:GetFromPlayerID() == me and item:IsUnacceptable() == true
			and markable(item:GetType(), item:GetSubType(), item:GetValueType());
		for _, term in ipairs(key and not string.find(list, key, 1, true) and wants[seat] or {}) do
			if term.from == me and markable(term.kind, term.sub, term.value) == key then
				list = list .. string.sub(key, 2);
				break;
			end
		end
	end
	if list == old then return; end
	X.CivvisSoloNever = X.CivvisSoloNever or {};
	X.CivvisSoloNever[seat] = list;
	UI.RequestPlayerOperation(me, PlayerOperations.EXECUTE_SCRIPT,
		{ OnStart = "CivvisSoloHeard", Target = seat, Turn = Game.GetCurrentGameTurn(), Kind = "NEVER" });
end
pcall(function()
	Events.DiplomacyStatement.Add(function(from, to, said)
		-- Not `GetLocalPlayer`: while End Turn is pressed that is the seat itself.
		if to ~= hearer or not thisMark or thisMark ~= X.CivvisSoloMark then return; end
		telling[from], showing = nil, from;
		-- The button is there only in a talk the rival began. Its offer names it as the one who
		-- did, its answer to the button names nobody (-1, seen in Civ VI on 2027-01-01).
		if type(said) == "table" then
			local began = said.Initiator;
			if began == from then begun[from] = Game.GetCurrentGameTurn();
			elseif began == to then begun[from] = nil; end
			local act = said.RespondingToDealAction;
			if begun[from] == Game.GetCurrentGameTurn()
				and (act == DealProposalAction.INSPECT or act == DealProposalAction.REJECTED_PERMANENT) then
				pcall(stopAsking, from, to);
			end
		end
		-- A friendship offered, for when to ask again (CivvisSoloSeat.lua, `befriend`). One
		-- sent while the person had the trade table open with that rival never came up
		-- (single-20261225T033350Z t66), so it counts when it is heard.
		if type(said) ~= "table" or said.Initiator ~= from
			or DiplomacyManager.GetKeyName(said.StatementType) ~= "DECLARE_FRIEND" then return; end
		local wooed, turn = X.CivvisSoloWooed or {}, Game.GetCurrentGameTurn();
		X.CivvisSoloWooed = wooed;
		local last = wooed[from];
		if last == nil or last.turn ~= turn then
			wooed[from] = { turn = turn, times = (last ~= nil and last.times or 0) + 1 };
			if (X.CivvisSoloSeats or listed)[from] then
				pcall(UI.RequestPlayerOperation, to, PlayerOperations.EXECUTE_SCRIPT,
					{ OnStart = "CivvisSoloHeard", Target = from, Turn = turn });
			end
		end
	end);
end);
-- The game core changes its lists of open talks and deals as it works, and a look from
-- here at that moment stops Civ VI (`HasPendingDeal` while a save was loading, crash of
-- 2026-12-31T00:16:49). So the checks between the rivals' turns wait until it rests, as
-- ActionPanel.lua:541 does before it ends a turn. Half a minute at most: a rival Civ VI
-- plays can wait for good for an answer nobody sees, and only these checks end that.
-- Gives the time to count, or nil. Only the look after half a minute counts what it waited.
local worked = 0;
local function rested(dt)
	if not UI.IsGameCoreBusy() and not UI.IsProcessingMessages() then worked = 0; return dt; end
	worked = worked + dt;
	if worked < 30 then return nil; end
	dt, worked = worked, 0;
	return dt;
end
-- One that never comes up is closed again after `LATE` seconds, for nobody can answer
-- what they cannot see. The others wait while a leader is on the screen.
local function unheard(dt)
	if showing ~= nil and DiplomacyManager.FindOpenSessionID(showing, hearer) ~= nil then return; end
	for seat, wait in pairs(telling) do
		telling[seat] = wait + dt;
		if wait >= LATE then
			telling[seat] = nil;
			local session = DiplomacyManager.FindOpenSessionID(seat, hearer);
			if session ~= nil then DiplomacyManager.CloseSession(session); end
		end
	end
end

-- An offer to the person can be left with no screen at all: Civ VI had a remark of its own
-- for them from the same rival, showed that one, and never came back to the offer. Its
-- seat then went unmarked, and Civ VI's AI, playing it, waited for the answer for good
-- (single-20261224T222026Z t136, where this set the game going again after two minutes).
-- Turned down for the person as above, once nothing has been on their screen for `LATE`
-- seconds. Not in the middle of an open seat's turn, which has its own way (`release`).
local unshown, looked = 0, 0;
local function unseenOffer(dt)
	looked = looked + dt;
	if looked < 0.5 then return; end
	local passed, me = looked, Game.GetLocalPlayer();
	looked = 0;
	if talking() == nil and not shows("DiplomacyActionView") and not shows("DiplomacyDealView") then
		for seat in pairs(X.CivvisSoloSeats or listed) do
			if DealManager.HasPendingDeal(seat, me) == true then
				unshown = unshown + passed;
				if unshown < LATE then return; end
				stuck = { seat = seat, other = me, wait = 0, after = 1 };
				DiplomacyManager.RequestSession(me, seat, "MAKE_DEAL");
				break;
			end
		end
	end
	unshown = 0;
end

-- A deal the person put to a seat while it was marked waits for an answer nobody gives,
-- and Civ VI does not let them end their turn while it does. Their own cancel and every
-- refusal, from either side, left it there. Asked what it thinks of the deal, unmarked
-- and in a talk opened well before the question, the seat let go of it at once
-- (single-20261224T134849Z t15, twice).
--
-- Only one that still waits after two seconds of the person's own turn. Their refusal of
-- an offer waits too, for a moment, when they end their turn as it arrives. Asked about
-- that one, the seat answered turns later, in the middle of a Firaxis rival's
-- (single-20261224T165033Z t100, where the game then stood still).
--
-- As that turn begins the core can still be at work, so they are looked up at the first
-- frame on which it rests (`rested`), and not at all if the turn is over by then. Several
-- rivals' are let go of one after the other, each once a turn.
local waiting = nil;
local function unanswered(dt)
	if waiting == nil then return; end
	waiting.wait = waiting.wait + dt;
	local me = Game.GetLocalPlayer();
	if waiting.step == nil then
		if not Players[me]:IsTurnActive() then waiting = nil; return; end
		if waiting.seats == nil then
			waiting.seats, waiting.wait = {}, dt;
			for seat in pairs(X.CivvisSoloSeats or listed) do
				if DealManager.HasPendingDeal(me, seat) == true then table.insert(waiting.seats, seat); end
			end
		end
		local seat = waiting.seats[#waiting.seats];
		if seat == nil then
			waiting = nil;
		elseif DealManager.HasPendingDeal(me, seat) ~= true then
			table.remove(waiting.seats);
		elseif waiting.wait >= 2 then
			waiting.wait, waiting.step, waiting.seat = 0, "talk", table.remove(waiting.seats);
			DiplomacyManager.RequestSession(me, seat, "MAKE_DEAL");
		end
	elseif waiting.wait < 1 then
		return;
	elseif waiting.step == "talk" then
		waiting.wait, waiting.step = 0, "asked";
		DealManager.SendWorkingDeal(DealProposalAction.INSPECT, me, waiting.seat);
	else
		waiting.step = nil;
		local session = DiplomacyManager.FindOpenSessionID(me, waiting.seat);
		if session ~= nil then DiplomacyManager.CloseSession(session); end
	end
end

-- Nothing we know of ends a turn for certain. After a minute of refusals the person is
-- told, in a line of this context's own: `Events.StatusMessage` raised from here froze
-- the game both times it was tried (single-20261224T112551Z t15, single-20261224T112914Z t15).
local told = nil;
local function warn(open)
	local ok, met = pcall(function() return Players[open.person]:GetDiplomacy():HasMet(open.seat); end);
	local who = ok and met and Locale.Lookup(PlayerConfigurations[open.seat]:GetCivilizationShortDescription()) or "an opponent";
	Controls.NoticeText:SetText("CIVVIS: the turn of " .. who .. " does not end. Load the last autosave to go on.");
	Controls.Notice:SetHide(false);
	told = open;
end

-- Once the planner has stopped (CivvisSoloEmbedded.lua, `stop`) the rivals are Civ VI's
-- until the save is loaded again, and only the Reports list shows it. The person is told
-- once, for fifteen seconds of their own turn, in the same line.
local running = { ready = true, active = true, ["missed turn"] = true };
local stopped = 0;
local function handedBack(dt)
	local state = X.CivvisRivalsEngine;
	if stopped == nil or cfg.SoloEmbedded ~= true or state == nil or running[state] then return; end
	if stopped == 0 then
		Controls.NoticeText:SetText("CIVVIS stopped, and Civ VI now plays your opponents. Load your save to bring CIVVIS back.");
		Controls.Notice:SetHide(false);
	end
	stopped = stopped + dt;
	if stopped >= 15 then
		stopped = nil;
		Controls.Notice:SetHide(true);
	end
end

-- End a rival's turn without making it the local player.
--
-- Each change of the local player sends the whole map that player knows again, and Civ VI
-- compares every one of those events with all that wait. On a Huge map that stopped the
-- game for 72 to 109 ms a rival, and for 1.5 s once both sides knew every tile.
--
-- The turn of a computer's seat ends by itself when a session it is in closes, so this one
-- opens a talk with another rival, met or not, lets go of the seat and closes the talk,
-- both in the same update. City-states do not talk. The only rival in a duel opens the talk
-- with itself, which works as well. Whatever stands in the way leaves the turn to End Turn
-- (`press`), and so does `CivvisSoloSwitch`, which only a test sets, to compare the two on
-- one build.
--
-- For that moment Civ VI's own AI has the seat. It has no plans (CivvisSolo.sql) and no
-- moves, and left cities, cards and 5,000 gold alone, but it spends a Governor title that
-- is left, places an idle Governor and moves the others round to suit: 14 of the 17 turns
-- that had one. Keep the switch whenever either action is possible. A title cannot be set
-- aside: `ChangeGovernorPoints` ignores a negative number.
--
-- Now and then it also moves a Governor who is well placed (13 of 279 turns of a Standard
-- game, 11 of 98 of a late Huge one). Ending that rival's next turns the old way hardly
-- helped: 10 moves in the same 40 rounds, and by turn 100 the switch was back for a
-- third of all turns. So the Governor stays in the new city.
--
-- The Governors of Secret Societies never have a city (GovernorSupport.lua:110).
local homeless = {};
if GameInfo and GameInfo.GovernorsCannotAssign then
	for row in GameInfo.GovernorsCannotAssign() do
		if row.CannotAssign then
			local gov = GameInfo.Governors and GameInfo.Governors[row.GovernorType];
			if gov and gov.Index ~= nil then homeless[gov.Index] = true; end
		end
	end
end
local function governed(seat)
	local player = Players[seat];
	-- Standard Rules has neither the expansion table nor its player API.
	-- In an expansion a failed read still needs the protected switch.
	if not player.GetGovernors then
		return GameConfiguration.GetValue("RULESET") == "RULESET_STANDARD" and not GameInfo.Governors;
	end
	local governors = player:GetGovernors();
	if governors == nil then return true; end
	local title = governors:GetGovernorPoints() > governors:GetGovernorPointsSpent();
	-- GovernorPanel.lua:57,67,88. A surplus title with no appointment
	-- and no promotion left cannot be spent. Require explicit refusals.
	if title and governors:CanAppoint() ~= false then return false; end
	local _, list = governors:GetGovernorList();
	if title and type(list) ~= "table" then return false; end
	for _, governor in ipairs(list or {}) do
		local kind = governor:GetType();
		local row = GameInfo and GameInfo.Governors and GameInfo.Governors[kind];
		if title and (not row or row.Hash == nil or governors:CanPromoteGovernor(row.Hash) ~= false) then return false; end
		if governor:GetAssignedCity() == nil and not (homeless[kind] or (row and homeless[row.Index])) then
			-- GovernorDetailsPanel.lua:89 disables assignment while a
			-- spy has neutralized this Governor. Check again next turn.
			if not (governor:GetNeutralizedTurns() > 0) then return false; end
		end
	end
	return true;
end
-- A rival whose turn the game kept ends its next 2 turns the old way, 4 after the second
-- time, then 8, up to 32.
local wary, strikes, doubted = {}, {}, {};
local function beware(open)
	local seat = open.seat;
	strikes[seat] = math.min((strikes[seat] or 0) + 1, 5);
	wary[seat] = open.turn + 1 + 2 ^ strikes[seat];
	doubted[seat] = open;
end
-- That was wrong if the turn then ended before End Turn was ever pressed: the game had
-- only been slow to end it. On a PC short of memory six of six were, and each cost the
-- rival its next 2 or 4 turns, at 4.1 s in place of 0.9 (three games on a 4 GB PC).
local function pardon(open)
	local seat, last = open.seat, doubted[open.seat];
	if last == nil or last == open then return; end
	doubted[seat] = nil;
	if not last.presses then strikes[seat], wary[seat] = strikes[seat] - 1, nil; end
end
local function trusted(open)
	local ok, fine = pcall(governed, open.seat);
	return ok and fine and open.turn >= (wary[open.seat] or 0);
end
local function partner(open)
	local best, rank, alone = nil, 0, true;
	local met = Players[open.seat]:GetDiplomacy();
	for _, id in ipairs(PlayerManager.GetAliveMajorIDs()) do
		if id ~= open.seat and id ~= open.person then
			alone = false;
			if DiplomacyManager.FindOpenSessionID(open.seat, id) == nil then
				-- With two rivals the only other one can be marked for the next turn.
				local free = not Players[id]:IsHuman() and PlayerConfigurations[id]:GetSlotStatus() == SlotStatus.SS_COMPUTER;
				local worth = (free or id == open.marked) and (met:HasMet(id) and 2 or 0) + (free and 2 or 1) or 0;
				if worth > rank then best, rank = id, worth; end
			end
		end
	end
	return alone and open.seat or best;
end
--
-- Civ VI has crashed in `FindOpenSessionID` and `GetSessionInfo` just after a session
-- closed (civvis-t12-20261222T123730Z t123, civvis-t12-20261229T023411Z t95). So sessions
-- are looked up only while the game core rests, and never once this one is closed.
local function quietly(open, dt)
	if open.quiet == "loud" then return false; end
	local seat = open.seat;
	-- On a PC short of memory one frame can take a second. That frame says
	-- nothing about the core, which has yet to be asked again after it.
	dt = math.min(dt, 0.1);
	if open.quiet == nil then
		pardon(open);
		if not canPair or X.CivvisSoloSwitch == true or open.presses or open.borrowed or open.words or open.close ~= "agent"
				or not Players[seat]:IsTurnActiveComplete() or open.turn < (wary[seat] or 0) then return false; end
		-- A Governor appointed with the last orders gets its city only when the
		-- core comes to it, so ask again before giving up on this seat.
		-- A message can stay pending until End Turn, but a core at work comes to rest, and
		-- End Turn has to wait for that too. After a battle on a 4 GB PC it was still busy
		-- at 0.52 s, and the switch it then got took 7.4 s in place of 0.4 (v26std t171).
		local core = UI.IsGameCoreBusy();
		local pending = not core and UI.IsProcessingMessages();
		if core or pending or not trusted(open) then
			-- Counted apart: a core that was busy first must not use up the other waits.
			local wait = core and "rest" or pending and "pending" or "placing";
			open[wait] = (open[wait] or 0) + dt;
			return open[wait] < (core and 2 or pending and 0.5 or 0.2);
		end
		open.partner = partner(open);
		if open.partner == nil then return false; end
		open.quiet, open.quietFor, open.quietIdle = "asked", 0, 0;
		UI.RequestPlayerOperation(seat, PlayerOperations.EXECUTE_SCRIPT, { OnStart = "CivvisSoloSettle" });
		DiplomacyManager.RequestSession(seat, open.partner, "MAKE_DEAL");
		return true;
	end
	open.quietFor = open.quietFor + dt;
	if not Players[seat]:IsTurnActive() then
		if open.quietFor >= LATE and not UI.IsGameCoreBusy() and not UI.IsProcessingMessages() then X.CivvisSoloRelease(open); end
		return true;
	end
	-- A core at work is still ending the turn: 1.1 s on a processor 4.5 times as slow,
	-- 0.3 at most on a fast one (nine rivals, turns 145 to 149).
	if not UI.IsGameCoreBusy() then open.quietIdle = open.quietIdle + dt; end
	local session;
	if open.quiet ~= "closed" and not UI.IsGameCoreBusy() and not UI.IsProcessingMessages() then
		session = DiplomacyManager.FindOpenSessionID(seat, open.partner);
	end
	if open.quiet == "settled" and session ~= nil then
		open.quiet, open.quietFor, open.quietIdle = "closed", 0, 0;
		X.CivvisSoloMark(seat, false);
		DiplomacyManager.CloseSession(session);
		return true;
	end
	if open.quietIdle < 1 and open.quietFor < 3 then return true; end
	-- The game kept the turn. Take the seat back before End Turn, and do not
	-- lose this second again next turn: what kept it can last.
	beware(open);
	if session ~= nil then DiplomacyManager.CloseSession(session); end
	if open.quiet == "closed" then X.CivvisSoloMark(seat, true); end
	open.quiet, open.ending = "loud", 0;
	return true;
end

-- The turn is played: the seat after it is marked, and End Turn pressed until the game
-- takes it.
--
-- The seat's own mark stays on until the next player's turn has begun (CivvisSolo.lua,
-- `CivvisSoloRelease`). While it is off and the turn still open, Civ VI's own AI plays
-- the seat a second time: given half a second it chose governments and policy cards
-- (single-20261224T091909Z), moved Governors and marched units our engine had parked
-- (single-20261224T113501Z: AI_Tactical.csv has 1,290, 1,286 and 1,502 rows for our
-- three seats, 207 and 623 for the two it really played).
--
-- The next seat is marked no sooner than this, for a deal put to a marked seat waits for
-- a person who is not there and held the turn of the rival who offered it (seat 3 to
-- seat 4, single-dev1 t38); and a moment before End Turn, for a mark set in the same
-- breath came too late (single-dev5 t1 and t2).
local function finish(open, dt)
	if leaving(open) then return; end
	-- The waits below are over once the talk is asked for.
	if open.quiet and open.quiet ~= "loud" then quietly(open, dt); return; end
	-- A player's Earth Satellite reveals every plot. Publishing two
	-- changes of visibility on a Huge map took 2.7 s, charged to the
	-- next frame. One slow draw cannot tell us the core refused our
	-- End Turn. Give it several updates before covering a retry.
	local back = returned(open);
	if back or (open.submitted and open.presses == open.pairPress) then dt = math.min(dt, 0.1); end
	open.ending = (open.ending or 0.5) + dt;
	-- After a complete return the UI can still be waiting for the next
	-- activation. A request for an inactive player would only cover and
	-- mute the person. Keep the mark until activation or the same timeout
	-- as a lost operation in pressing(), and only release an idle game.
	if back and not open.borrowed and Game.GetLocalPlayer() == open.person and not Players[open.seat]:IsTurnActive() then
		if open.ending >= LATE and not UI.IsGameCoreBusy() and not UI.IsProcessingMessages() then
			X.CivvisSoloRelease(open);
		end
		return;
	end
	if open.marked == nil then
		-- Marking the next seat looks up what it has open with the person.
		if open.ending < 0.5 then return; end
		-- The next rival's board is read first if its plan has to be made again.
		if cfg.SoloEmbedded == true and CivvisEmbedded.holds(open, dt) then return; end
		if working(open, 0.5) then
			-- `quietly` waits for the same: this is a part of its time, not more of it.
			local wait = UI.IsGameCoreBusy() and "rest" or "pending";
			open[wait] = (open[wait] or 0) + math.min(dt, 0.1);
			return;
		end
		open.ending = 0;
		if ready(open) then
			if cfg.SoloEmbedded == true and open.close == "agent" and not open.retryMark then
				open.checkingMark = open.marked;
			end
			return;
		elseif canPair and not open.presses then
			-- No next mark to confirm the core has caught up. Keep
			-- the 150 ms delay below even if the UI says idle. On
			-- Huge, a final move took eight more updates to publish.
			return;
		end
	elseif open.ending < 0.15 then
		-- The talks that `closeSessions` closed are gone: a tenth of a second from here.
		if open.shut then open.shut, open.ending = nil, math.max(open.ending, 0.05); end
		-- On the six opening turns of a Tiny save the core confirmed all
		-- twelve marks in about 25 ms each. Ask once, on a later frame.
		-- A dropped check never holds up the original 150 ms deadline.
		if not open.checkingMark then return; end
		if not open.askedMark then
			open.askedMark = true;
			pcall(function()
				UI.RequestPlayerOperation(open.seat, PlayerOperations.EXECUTE_SCRIPT,
					{ OnStart = "CivvisSoloCheckMark", Turn = open.turn, Target = open.checkingMark });
			end);
			return;
		end
		if not open.markConfirmed or UI.IsGameCoreBusy() or UI.IsProcessingMessages() then return; end
	end
	open.checkingMark = nil;
	-- Leave the human in control until playback catches up. A missing
	-- event gets the same bounded wait as a lost core operation.
	if not open.presses and (moving == open or combat == open) and (open.playback or 0) < LATE then
		open.playback = (open.playback or 0) + math.min(dt, 0.1);
		return;
	end
	-- Avoid queuing a switch in the middle of a movement update. Some
	-- games keep a message pending until End Turn, so bound the wait.
	if canPair and not open.presses and (open.drain or 0) < 0.15
			and (UI.IsGameCoreBusy() or UI.IsProcessingMessages()) then
		open.drain = (open.drain or 0) + dt;
		return;
	end
	-- A pending offer may have cleared during the handoff delay. Check
	-- once more before the first End Turn, without answering the offer
	-- or marking anyone after their turn could already have started.
	if open.retryMark then
		open.retryMark = nil;
		if not open.presses and Players[open.seat]:IsTurnActive() and not Players[open.marked]:IsTurnActive()
				and X.CivvisSoloAfter(open.seat) == open.marked and X.CivvisSoloMark(open.marked, true) then
			open.ending = 0;
			return;
		end
	end
	-- Closing a session Civ VI opened for this seat ends its turn at once, so it waits
	-- until the next seat is marked: closed before that, the seats behind it opened as
	-- computers' (solo-20261224T082256Z t25).
	-- A warning between two rivals can arrive as the game processes
	-- End Turn and reopen the turn (parity-late104-20261225T125013Z
	-- t120). Check again on refusal, before asking the core a second time.
	if (open.checked ~= (open.presses or 0) or (open.presses or 0) >= 2) and working(open, 0.15) then return; end
	if open.checked ~= (open.presses or 0) then
		open.checked = open.presses or 0;
		if closeSessions(open) then open.ending = -0.35; return; end
	end
	if (open.presses or 0) >= 2 and (open.freed or 0) < 12 and release(open) then
		open.freed, open.ending = (open.freed or 0) + 1, 0;
		return;
	end
	-- A message can finish the turn before End Turn is sent. Give the
	-- exchange time to finish after checking for sessions. Only an idle,
	-- fully active seat can retry without a screen and mixer change.
	if back and open.ending < LATE and (not Players[open.seat]:IsTurnActiveComplete()
			or UI.IsGameCoreBusy() or UI.IsProcessingMessages()) then return; end
	if quietly(open, dt) then return; end
	-- Only the switch below can interrupt a pan or zoom.
	-- The return must restore the exact target immediately, even in
	-- the middle of a glide. Let the camera arrive first if it can.
	-- A person can pan continuously, so bound this wait too.
	if canPair and not open.presses and open.close == "agent" and gaze.sliding == open
			and (open.glide or 0) < 0.7 then
		open.glide = (open.glide or 0) + math.max(dt, 1/120);
		return;
	end
	-- The next seat stays marked however often End Turn is refused: the turn can still
	-- pass a moment after (solo-20261224T081825Z t15 took its mark off just then).
	press(open);
	open.ending = -0.35;
	if open.presses == 120 then pcall(warn, open); end
end

-- A leader's screen that opens in the middle of a rival's turn (it met the person, or
-- Civ VI has something to say for it) ends that turn when it closes, and the seats
-- after it were not ready (solo-20261224T081825Z t35). A marked seat's turn goes on.
local function hold(open, dt)
	-- A slow PC can take seconds for a seat's orders. Once it ends its turn the person's
	-- talk must be seen before End Turn is pressed.
	if open.marked == nil and working(open, open.close and 0.5 or LATE) then return open.held ~= nil; end
	local session = open.marked == nil and DiplomacyManager.FindOpenSessionID(open.seat, person());
	if session then
		if open.heldSession ~= session or open.gone ~= nil then open.heldClosed = nil; end
		open.held, open.heldSession, open.gone = 0, session, nil;
	elseif open.held ~= nil then
		open.held = open.held + dt;
		if open.gone == nil and (open.heldClosed or open.held >= LATE) then open.gone = open.held; end
		if open.gone ~= nil and open.held - open.gone >= 0.2 then
			open.held, open.heldSession, open.heldClosed = nil, nil, nil;
		end
	end
	return open.held ~= nil;
end

-- The game loads a mod's contexts hidden (InGame.lua:347), and a hidden context
-- gets no frames. This one normally draws nothing. Its
-- frames are the clock an open turn needs: the core publishes almost nothing
-- while it waits, and the agent acts on what is published. With no seat to play it
-- stays hidden (`show`), and costs a game without the program nothing at all.
local since, seat, peeked, pulsed, drawn = nil, nil, 0, 0, 0;
local faced; -- with `opening` below
-- Civ VI's End Turn button names every *person* it is waiting for, and a rival CIVVIS
-- plays is marked as one for its turn: WAITING FOR JOHN CURTIN, met or not
-- (ActionPanel.lua:777, `SetEndTurnWaiting`). With no other person in the game the
-- button says PLEASE WAIT, so it says that here. A Mod can replace the panel, so its words
-- are put right and its file is left alone.
local function quietButton(open)
	if GameConfiguration.IsAnyMultiplayer() then return; end
	local me = type(open) == "table" and open.person or home();
	-- For the length of a switch the panel speaks to the rival.
	if me == nil or Game.GetLocalPlayer() ~= me then return; end
	local p = Players[me];
	if p == nil or not p:IsAlive() or p:IsTurnActive() then return; end
	local text = ContextPtr:LookUpControl("/InGame/ActionPanel/EndTurnText");
	local wait = Locale.Lookup("LOC_ACTION_PANEL_PLEASE_WAIT");
	if text == nil then return; end
	local changed = text:GetText() ~= wait;
	if changed then text:SetText(wait); end
	-- SetEndTurnWaiting can put PLEASE WAIT back without clearing
	-- TruncateStringWithTooltip's previous name on the label.
	local tip = text.GetToolTipString and text:GetToolTipString();
	if changed or (tip and tip ~= "") then text:SetToolTipString(nil); end
	local button = ContextPtr:LookUpControl("/InGame/ActionPanel/EndTurnButton");
	if button then
		local message = Locale.Lookup("LOC_ACTION_PANEL_PLEASE_WAIT_TOOLTIP");
		if changed or (button.GetToolTipString and button:GetToolTipString() ~= message) then
			button:SetToolTipString(message);
		end
	end
end
-- The panel calls this as soon as it has named somebody (ToolTipLoader_CivvisProduction.lua).
X.CivvisSoloWaiting = function()
	if X.CivvisSoloMark == thisMark then quietButton(X.CivvisSoloOpen); end
end
ContextPtr:SetUpdate(function(dt)
	-- Load Game can replace the shared turn before this context shuts down.
	if X.CivvisSoloMark ~= thisMark then return; end
	-- Never use a missed selection event for a later player click.
	X.CivvisSoloReselect = nil;
	-- No frame takes longer than five seconds but the one after the computer
	-- slept. What it slept is not this seat's waiting.
	local now = clock();
	if since ~= nil and now - drawn > 5 then since = since + now - drawn - 5; end
	drawn = now;
	local shown = dt;
	dt = hurry.draw(dt);
	local busy = released(dt);
	local open = X.CivvisSoloOpen;
	updateView(open, dt);
	pcall(faced, dt);
	if type(open) ~= "table" then pcall(pressed); end
	pcall(quietButton, open);
	-- A slow handoff can finish on the first frame of our own turn.
	if hideHUD then betweenTurns(open); end
	local panning;
	if cfg.RequireHarness == true then
		local ok, moved = pcall(gaze.watch, open, dt);
		panning = ok and moved;
	end
	if deal ~= nil and (type(open) ~= "table" or open.seat ~= deal.seat) then
		-- Its turn is over all the same.
		pcall(shut);
		deal = nil;
	end
	if told ~= nil and told ~= open then told = nil; Controls.Notice:SetHide(true); end
	if type(open) ~= "table" then
		if cfg.SoloEmbedded == true then CivvisEmbedded.advance(nil, shown); end
		since, seat = nil, nil;
		if home() == nil then return; end
		pcall(handedBack, dt);
		dt = rested(dt);
		if dt == nil then return; end
		pcall(unheard, dt);
		pcall(unanswered, dt);
		if not busy then pcall(unseenOffer, dt); end
		return;
	end
	-- Civ VI stands still behind the end of the game, in the middle of the winner's turn,
	-- until the person leaves or plays on (single-20261224T124449Z t140).
	if shows("EndGameMenu") then
		-- The person's time at that screen is not this seat's waiting.
		if since ~= nil then since = now; end
		if cfg.SoloEmbedded == true then CivvisEmbedded.finishFrame(); end
		if waitHUD then betweenTurns(open, true); end
		return;
	end
	if open.sweep and not open.close and not UI.IsGameCoreBusy() and not UI.IsProcessingMessages() then
		if not pcall(open.sweep) then open.sweep = nil; end
	end
	if cfg.SoloEmbedded == true then
		open.panning = panning and dt < 1 / 30;
		if CivvisEmbedded.advance(open, shown, panning) then since = clock(); end
	end
	-- Whatever goes wrong in a talk, the turn is still ended.
	open.work = (UI.IsGameCoreBusy() or UI.IsProcessingMessages()) and (open.work or 0) + math.min(dt, 0.1) or 0;
	busy = hold(open, dt) or busy;
	if not busy then
		local ok, trading = pcall(trade, open, dt);
		if not ok then deal = nil; end
		busy = ok and trading;
	end
	-- `waitForPerson` looks sessions up as well (`quietly`).
	local ending = open.quiet == "closed" or open.quiet and open.quiet ~= "loud"
		and (UI.IsGameCoreBusy() or UI.IsProcessingMessages());
	if open.close ~= nil and (ending or not waitForPerson(open, dt)) then
		local asked = pressing(open, dt);
		if not asked and not busy and not pcall(finish, open, dt) then press(open); end
	end
	peeked, pulsed = peeked + dt, pulsed + dt;
	-- A suspended board can use the next draw, even on a fast
	-- display. Leave ordinary order and combat polling at 20 ms.
	if open.reading or peeked >= 0.02 then
		peeked = 0;
		-- A read started inside this poll can resume on the very next
		-- poll. A publication before the poll still skips this draw.
		open.polling = true;
		pcall(function() LuaEvents.CivvisControlPeek(); end);
		if open.reading and open.readSlice and not open.close then notePlaybackActivity(open.seat); end
		open.polling, open.readSlice = nil, nil;
	end
	if pulsed >= 0.5 then
		pulsed = 0;
		pcall(function() LuaEvents.CivvisControlPulse("TopPanel"); end);
	end
	-- A board delivered by a poll above already gets a draw
	-- before the planner runs. Only a later delivery needs to wait.
	if cfg.SoloEmbedded == true then CivvisEmbedded.finishFrame(); end
	-- A seat whose controller stopped (no engine, an error) must not hold the
	-- person's game: past the limit its turn is closed for it.
	if seat ~= open.seat or not open.watchdogOpened then
		local t = clock();
		since, seat, open.watchdogOpened, open.watchdogDrawn = t, open.seat, t, t;
		return;
	end
	if now - open.watchdogDrawn > 5 then
		open.watchdogOpened = open.watchdogOpened + now - open.watchdogDrawn - 5;
	end
	open.watchdogDrawn = now;
	if open.activity and not open.close then
		open.activity, since = nil, now;
	end
	local turnLimit = tonumber(cfg.SoloTurnSeconds) or 45;
	local turnCap = tonumber(cfg.SoloTurnMaxSeconds) or math.max(300, turnLimit * 4);
	if open.close == nil and (now - since > turnLimit or now - open.watchdogOpened > turnCap) then
		X.CivvisSoloClose(open.seat, "timeout");
		if cfg.SoloEmbedded == true then CivvisEmbedded.timeout(); end
	end
end);
local function afterPerson(me)
	-- This one's turn is the very next, with nobody's in between.
	local nextSeat = X.CivvisSoloAfter(me, true);
	if nextSeat ~= nil and PlayerConfigurations[nextSeat]:GetSlotStatus() ~= SlotStatus.SS_TAKEN then
		mark(nextSeat, true);
	end
end
-- Either the core or the interface can be first. Only broadcast once.
local function endPerson(expected)
	if X.CivvisSoloMark ~= thisMark then return; end
	local me = home();
	if me == nil or (expected ~= nil and me ~= expected) then return; end
	local loading = X.CivvisSoloLoading;
	if cfg.RequireHarness == true and loading then
		-- On a fast reload the human turn can end before either load event
		-- identifies the rivals. Wait for the current lineup and a visible
		-- controller. PlayerTurnStarted cancels this if the core moves on.
		if (loading.active == nil or loading.active == me) and not GameConfiguration.IsAnyMultiplayer()
			and Players[me] and Players[me]:IsHuman() then
			loading.ended = me;
		end
		return;
	end
	afterPerson(me);
	-- Only the interface can read selection. A click can precede
	-- the first camera sample while the next rival is thinking.
	if expected == nil and cfg.RequireHarness == true then
		local ok, city, unit = pcall(gaze.selected);
		if ok then gaze.city, gaze.unit, gaze.opened, gaze.picked = city, unit, false, false; end
	end
end
X.CivvisSoloEndPerson = endPerson;
Events.LocalPlayerTurnEnd.Add(function() endPerson(); end);
-- Both load callbacks can precede a usable local ID. Only retry here
-- after one of them has requested a roster and found none.
local retryRoster;
-- The person's turn is open: from here to its end the first rival answers their deals.
local opening = false;
-- ★ A RIVAL'S OFFER HOLDS CIV VI'S NOTICES BACK while it is on the screen
-- (DiplomacyActionView.lua:2116). A turn that ends then ("Auto End Turn" does it) has the
-- first rival's open before any notice of the end, and each old notice that comes late
-- takes the mark off once more: Civ VI's own AI played turn 90 in 4 of 11 games from one
-- save (2027-01-02). So the first rival stays marked from such a talk until its screen has
-- been gone for half a second. Nobody can deal with it there: the screen shows the rival
-- that spoke, and closes after its talk (DiplomacyActionView.lua:2496).
local facing = nil; -- seconds since that screen closed, 0 while it is up
faced = function(dt)
	local me = home();
	if me == nil then facing = nil; return; end
	local spoke = showing ~= nil and me == hearer and begun[showing] == Game.GetCurrentGameTurn();
	if not spoke and facing == nil then return; end
	local up = shows("DiplomacyActionView");
	if (not up and facing == nil) or UI.IsGameCoreBusy() or UI.IsProcessingMessages()
			or Players[me]:IsTurnActive() ~= true then
		return;
	end
	local nextSeat = X.CivvisSoloAfter(me, true);
	if nextSeat == nil then facing = nil; return; end
	local talk = spoke and DiplomacyManager.FindOpenSessionID(showing, me) ~= nil;
	if facing == nil and not talk then return; end
	local taken = PlayerConfigurations[nextSeat]:GetSlotStatus() == SlotStatus.SS_TAKEN;
	-- What it has open with the person itself needs a computer player.
	if telling[nextSeat] ~= nil or unsettled(nextSeat, me) then
		if facing ~= nil and taken then X.CivvisSoloMark(nextSeat, false); end
		facing = nil;
	elseif talk or (up and facing == 0) then
		if taken or mark(nextSeat, true) then facing = 0; end
	elseif UI.HasSentTurnComplete() ~= true then
		facing = facing + dt;
		if facing < 0.5 then return; end
		facing = nil;
		-- Not open yet: then the turn's opening takes the mark off.
		if taken and not opening then X.CivvisSoloMark(nextSeat, false); end
	end
end
if Events.PlayerTurnActivated then
	Events.PlayerTurnActivated.Add(function(pid)
		if not opening or X.CivvisSoloMark ~= thisMark or pid ~= home() then return; end
		opening = false;
		if facing ~= nil then return; end
		-- Pressed already: the end is on its way, or even the rival's turn is open.
		local nextSeat = X.CivvisSoloAfter(pid, true);
		if nextSeat ~= nil and UI.HasSentTurnComplete() ~= true
				and PlayerConfigurations[nextSeat]:GetSlotStatus() == SlotStatus.SS_TAKEN then
			X.CivvisSoloMark(nextSeat, false);
		end
	end);
end
-- Civ VI can refuse, when a trade has just opened for one, and hands the person their
-- turn back. Still marked, that seat would answer none of their deals.
Events.LocalPlayerTurnBegin.Add(function()
	if X.CivvisSoloMark ~= thisMark then return; end
	local loading = X.CivvisSoloLoading;
	if cfg.RequireHarness == true and loading then
		loading.ended = nil;
		if retryRoster then retryRoster(); end
		return;
	end
	local me = home();
	if me == nil then return; end
	gaze.city, gaze.unit, gaze.opened, gaze.picked = nil, nil, nil, nil;
	if waitHUD then betweenTurns(nil); end
	opening = false;
	local nextSeat = X.CivvisSoloAfter(me);
	if nextSeat ~= nil then
		local taken = PlayerConfigurations[nextSeat]:GetSlotStatus() == SlotStatus.SS_TAKEN;
		-- One that is about to speak to the person does so as a computer player. It speaks
		-- after this and before the turn is open, and Civ VI takes a mark given back in
		-- between for a person's still: its offer then waits unseen.
		if Events.PlayerTurnActivated and telling[nextSeat] == nil and not speaks(nextSeat, me)
				and not unsettled(nextSeat, me) then
			opening = taken or mark(nextSeat, true);
		elseif taken and facing == nil then
			X.CivvisSoloMark(nextSeat, false);
		end
	end
	-- A talk from before is still brought to its end (`unanswered`).
	waiting = waiting or { wait = 0 };
	waiting.seats = nil;
end);

-- The computer players of a game a person set up, read from the game itself.
-- "Choose AI" (rivals/CivvisSetup.sql) says which of them CIVVIS plays, as it
-- does for the mod's own AI (rivals/Observe.lua, `civvisSeat`).
local function rivals()
	-- DiplomacyDealView.lua:2969 treats -1 as no local player. Before
	-- restoring a saved rival's mark, confirm which major is the person.
	-- During handoff a borrowed rival can be local while the person's
	-- taken slot still owns the view. Wait for the next load callback.
	local me, order = Game.GetLocalPlayer(), {};
	if type(me) ~= "number" or me < 0 then return; end
	local observer = Game.GetLocalObserver and Game.GetLocalObserver();
	local confirmed = false;
	for _, player in ipairs(PlayerManager.GetWasEverAliveMajors()) do
		local id = player:GetID();
		if id == me then
			confirmed = PlayerConfigurations[id]:GetSlotStatus() == SlotStatus.SS_TAKEN;
		elseif id == observer and PlayerConfigurations[id]:GetSlotStatus() == SlotStatus.SS_TAKEN then
			return;
		else
			order[#order + 1] = id;
		end
	end
	if not confirmed then return; end
	X.CivvisSoloPerson = me;
	for _, id in ipairs(order) do
		if PlayerConfigurations[id]:GetSlotStatus() == SlotStatus.SS_TAKEN then
			X.CivvisSoloMark(id, false);
		end
	end
	table.sort(order);
	local lineup = CivvisSoloLineup();
	local found, list, others = {}, {}, ",";
	for i, id in ipairs(order) do
		-- Only seats 1..SoloMaxSeat (default 11) have CivvisSoloAgent contexts
		-- (solo.py:32). Keep seat 0 in `others` when a custom scenario or TSL
		-- setup places the human player at a non-zero seat id.
		if lineup ~= "firaxis" and (lineup ~= "split" or i % 2 == 1) and id >= 1 and id <= (tonumber(cfg.SoloMaxSeat) or 11) then
			found[id] = true;
			list[#list + 1] = id;
		else
			others = others .. id .. ",";
		end
	end
	return found, list, others, lineup;
end

-- Use the same Prophet exclusions as AI fix (CivvisRivals.lua). Mvemba
-- cannot recruit one, but Nzinga Mbande can, despite both leading Kongo.
local function prophetExclusions()
	local traits, leaders, civs = {}, {}, {};
	for row in GameInfo.ExcludedGreatPersonClasses() do
		if row.GreatPersonClassType == "GREAT_PERSON_CLASS_PROPHET" then traits[row.TraitType] = true; end
	end
	for row in GameInfo.LeaderTraits() do
		if traits[row.TraitType] then leaders[row.LeaderType] = true; end
	end
	for row in GameInfo.CivilizationTraits() do
		if traits[row.TraitType] then civs[row.CivilizationType] = true; end
	end
	return leaders, civs;
end

-- The seats of `list` that can recruit no Great Prophet. Some game contexts
-- lack rule tables: use the Kongo fallback there, and for an unknown leader.
local function withoutProphet(list)
	local ok, leaders, civs = pcall(prophetExclusions);
	if not ok then leaders, civs = { LEADER_MVEMBA = true }, {}; end
	local barred = {};
	for _, id in ipairs(list) do
		local config = PlayerConfigurations[id];
		local civ = config:GetCivilizationTypeName();
		local known, leader = pcall(config.GetLeaderTypeName, config);
		local unknown = not known or not leader or leader == "";
		if civs[civ] or leaders[leader] or (unknown and civ == "CIVILIZATION_KONGO") then
			barred[#barred + 1] = id;
		end
	end
	return barred;
end

-- Keep every original rival in the lineup for the opening rotation and
-- possible liberation. Only living rivals can take a turn to confirm bonuses.
local function aliveSeats(list)
	local alive = {};
	for _, id in ipairs(list) do
		if Players[id] and Players[id]:IsAlive() then alive[#alive + 1] = id; end
	end
	return table.concat(alive, ",");
end

-- Both transports use the Workshop's original computer order and
-- current saved specialties. Only these seats may be assigned. Never
-- let another draw, or an old database reply, change this game's plans.
local function workshopGoals(list, lineup)
	local rows, saved, adaptive = {}, {}, false;
	for i, id in ipairs(list) do
		local ok, name, assigned = pcall(X.CivvisRivalsAgent, id, list);
		if not ok or not assigned or not cfg.SoloDeploymentLanes[name]
				or name == "forward" or name == "foundry" then return; end
		rows[i] = string.format('"%d":"%s"', id, name);
		if name == "jack" then adaptive = true; else saved[id] = name; end
	end
	X.CivvisSoloPlans = saved;
	local seats = "{" .. table.concat(rows, ",") .. "}";
	-- Older named apps read saved specialties, but cannot express an
	-- adaptive seat alongside them. Their explicit roster format can.
	-- Only the message to those apps needs that spelling.
	if cfg.SoloSharedDeal ~= true and adaptive and next(saved) then
		return "site", ',"selected_lineup":"' .. lineup .. '","site_agents":' .. seats;
	end
	return lineup, ',"complete_plans":true,"saved_plans":' .. seats;
end

-- One line for the CIVVIS program: which seats it is to play in this game, and what it
-- needs to share the races out between them (civ6_solo.py, `share_out`). The seed names
-- the game, so a save goes on with the goals it had. Without these the seats still play.
local function announce(list, lineup, agents)
	local races = agents or "";
	if not agents and (lineup == "mixed" or lineup == "strong" or lineup == "split") then
		pcall(function()
			local saved = {};
			for _, id in ipairs(list) do
				local player = Players[id];
				local memory = player and player.GetProperty and player:GetProperty("CivvisRivalsMemory1");
				local lane = type(memory) == "string" and memory:match("^%a+|(%a+)|%d+|%d+$");
				if lane then saved[#saved + 1] = string.format('"%d":"%s"', id, lane); end
			end
			if #saved > 0 then races = ',"saved_plans":{' .. table.concat(saved, ",") .. '}'; end
			if cfg.SoloRoster then planLoad = X.CivvisSoloLoad; end
		end);
	end
	-- In brackets: a save from before the setting has no value at all for it, not nil,
	-- and `tostring()` of that is an error (single-20261225T164154Z t64).
	local bonuses = tostring((GameConfiguration.GetValue("CIVVIS_BONUSES")));
	local extra = GameConfiguration.GetValue("CIVVIS_LIVE_RULES");
	if extra == true or extra == 1 then races = races .. ',"live_rules":true'; end;
	-- Announce the request separately. Each rival reports what the game
	-- actually gave it when it takes its turn.
	local requested = bonuses == "fair4" and 4 or tonumber((bonuses:match("^ai([1-8])$") or bonuses:match("^lv(%d+)$")));
	if requested and requested >= 1 and requested <= 10 then
		races = races .. string.format(',"requested_difficulty":%d', requested);
		if bonuses == "fair4" then races = races .. ',"fair_prince":true'; end
	end
	pcall(function()
		local open = {};
		local victories = GameInfo and GameInfo.Victories;
		for _, victory in ipairs({ "TECHNOLOGY", "CULTURE", "RELIGIOUS", "DIPLOMATIC", "CONQUEST", "SCORE" }) do
			local key = "VICTORY_" .. victory;
			local enabled = (victories == nil or victories[key] ~= nil) and Game.IsVictoryEnabled(key);
			if not enabled and victory == "CONQUEST"
					and victories ~= nil and victories.VICTORY_TRADITIONAL_DOMINATION ~= nil then
				enabled = Game.IsVictoryEnabled("VICTORY_TRADITIONAL_DOMINATION");
			end
			if enabled then open[#open + 1] = '"' .. victory:lower() .. '"'; end
		end
		races = races .. string.format(',"seed":"%s","open":[%s],"no_religion":[%s]',
			tostring(GameConfiguration.GetValue("GAME_SYNC_RANDOM_SEED")), table.concat(open, ","), table.concat(withoutProphet(list), ","));
	end);
	pcall(function()
		if X.CivvisSoloLoad then
			races = races .. ',"load_id":"' .. X.CivvisSoloLoad .. '"';
		end
		local ok, alive = pcall(aliveSeats, list);
		if not ok then alive = table.concat(list, ","); end
		-- As the seats count it: from the start of the game (CivvisSoloSeat.lua).
		local start = GameConfiguration.GetStartTurn and tonumber(GameConfiguration.GetStartTurn()) or 1;
		Automation.Log(string.format('CIVVISJSON {"ctx":"solo","kind":"solo_game","run":"%s","turn":%d,"alive_seats":[%s],"seats":[%s],'
			.. '"lineup":"%s","person":%d,"max_turns":%d%s}\n', tostring(cfg.RunTag),
			Game.GetCurrentGameTurn() - math.max(1, start) + 1,
			alive, table.concat(list, ","), tostring(lineup or ""), Game.GetLocalPlayer(), Game.GetMaxGameTurns() or 0, races));
		Automation.Log("CIVVIS_SOLO .\n");
		if #list == 0 then return; end
		-- DiplomacyRibbon.lua:938-939 rebuilds the living roster on both
		-- events. A new solo_game here would restart the decision workers.
		local function changed()
			if X.CivvisSoloMark ~= thisMark then return; end
			local read, current = pcall(aliveSeats, list);
			if not read or current == alive then return; end
			alive = current;
			Automation.Log(string.format('CIVVISJSON {"ctx":"solo","kind":"solo_alive","run":"%s","alive_seats":[%s]}\n',
				tostring(cfg.RunTag), alive));
			Automation.Log("CIVVIS_SOLO .\n");
		end
		Events.PlayerDefeat.Add(changed);
		Events.PlayerRestored.Add(changed);
	end);
end
-- Restore the spacing between different leaders as well as the waiting
-- period for the one who asked. A pre-update save has no such history.
local function loadFriendships(list)
	local me = Game.GetLocalPlayer();
	local player = Players[me];
	if not player or not player.GetProperty then return; end
	local diplo = player.GetDiplomacy and player:GetDiplomacy();
	local now, heard, allied, never = Game.GetCurrentGameTurn(), {}, {}, {};
	for _, seat in ipairs(list) do
		local told = player:GetProperty("CivvisSoloNever1_" .. seat);
		if type(told) == "string" then never[seat] = told; end
		local saved = player:GetProperty("CivvisSoloFriend1_" .. seat);
		if type(saved) == "string" then
			local turn, times = saved:match("^(%d+)|(%d+)$");
			turn, times = tonumber(turn), tonumber(times);
			if turn and turn <= now and times > 0 and times <= turn + 1 then
				heard[seat] = { turn = turn, times = times };
			end
		end
		local savedAlly = player:GetProperty("CivvisSoloAllied1_" .. seat);
		if type(savedAlly) == "string" then
			local turn, times = savedAlly:match("^(%d+)|(%d+)$");
			turn, times = tonumber(turn), tonumber(times);
			local sDiplo = Players[seat] and Players[seat].GetDiplomacy and Players[seat]:GetDiplomacy();
			local activeAlliance = (diplo and diplo.GetAllianceType and (tonumber(diplo:GetAllianceType(seat)) or -1) >= 0)
				or (sDiplo and sDiplo.GetAllianceType and (tonumber(sDiplo:GetAllianceType(me)) or -1) >= 0);
			if not activeAlliance and turn and turn <= now and times > 0 and times <= turn + 1 then
				allied[seat] = { turn = turn, times = times };
			end
		end
	end
	X.CivvisSoloWooed = heard;
	X.CivvisSoloAllied = allied;
	X.CivvisSoloNever = never;
end
local function start()
	planLoad, X.CivvisSoloPlans, X.CivvisSoloApp = nil, nil, nil;
	-- An earlier game may have been left in the middle of a rival's turn.
	X.CivvisSoloSeats, X.CivvisAiFixRest, X.CivvisSoloOpen = {}, nil, nil;
	X.CivvisSoloLoad = nil;
	X.CivvisSoloAsks, X.CivvisSoloMail, X.CivvisSoloFights = nil, {}, nil;
	X.CivvisSoloWelcome, X.CivvisSoloWooed, X.CivvisSoloAllied, X.CivvisSoloNever = nil, nil, nil, nil;
	if GameConfiguration.IsAnyMultiplayer() then return; end
	local found, list, others, lineup = rivals();
	if not found then return "waiting for player"; end
	-- Only reserve seats for a working controller. Without one, the
	-- game's own AI and the mod play them until the next load.
	if not CivvisSoloLive() then return; end
	pcall(loadFriendships, list);
	if cfg.SoloEmbedded == true then
		if #list == 0 then return; end
		local ok, barred = pcall(withoutProphet, list);
		if not CivvisEmbedded.start(list, others, ok and barred or {}) then return; end
		X.CivvisSoloSeats = found;
		return true;
	end
	-- An older app may need a Split deal announced as a Site roster.
	-- Keep the selection made by rivals() before that translation.
	local inviteSplit = lineup == "split" and cfg.SoloSplitInvite == true;
	-- Take the mod's deal, including the plans saved before a Workshop
	-- update. A partial read must leave *all* rivals with the mod.
	local agents;
	local deal;
	if lineup == "site" or (not lineup and X.CivvisRivalsSite) then
		local ok, read = pcall(X.CivvisRivalsSite);
		if not ok then return; end
		if type(read) == "string" then lineup, deal = "site", read; end
	end
	if lineup == "site" then
		if not cfg.SoloNamed or not deal then return; end
		local bySeat, rows = {}, {};
		for id, name in deal:gmatch("(%d+)=(%a+)") do bySeat[tonumber(id)] = name; end
		for i, id in ipairs(list) do
			if not bySeat[id] then return; end
			rows[i] = string.format('"%d":"%s"', id, bySeat[id]);
		end
		agents = ',"site_agents":{' .. table.concat(rows, ",") .. '}';
	elseif #list > 0 and cfg.SoloNamed == true and type(cfg.SoloDeploymentLanes) == "table"
			and (not lineup or lineup == "mixed" or lineup == "strong" or lineup == "split") then
		-- A save predating the selector and the Site deal used Mixed.
		lineup, agents = workshopGoals(list, lineup or "mixed");
		if not agents then
			X.CivvisRivalsEngine = "missing plan";
			pcall(function() Automation.Log("CIVVIS_SOLO missing Workshop assignment\n"); end);
			return;
		end
	end
	-- Identify this load without using the game's random stream. A failed
	-- read leaves the rivals with the game until the next load callback.
	if cfg.SoloLoadCheck == true and #list > 0 then
		local rows = DB.Query("SELECT hex(randomblob(16)) AS load_id");
		local id = rows and rows[1] and rows[1].load_id;
		if type(id) ~= "string" or #id ~= 32 or not id:match("^[0-9A-F]+$") then
			error("could not identify this Single Player load");
		end
		X.CivvisSoloLoad = id;
	end
	if inviteSplit and #list > 0 then
		-- Only these agents need the large body. Invite them before
		-- announcing this load, so the app hears their loaded events.
		-- No seat is reserved until all selected agents acknowledge.
		local wanted = {};
		for _, id in ipairs(list) do wanted[id] = true; end
		X.CivvisSoloSplitWanted = wanted;
		local ok = pcall(function() LuaEvents.CivvisSoloPlannerReady(); end);
		X.CivvisSoloSplitWanted = nil;
		if not ok or next(wanted) then
			X.CivvisRivalsEngine = "missing seat";
			return;
		end
	end
	X.CivvisSoloSeats, rest = found, others;
	standIn();
	announce(list, lineup, agents);
	-- Only the verified Workshop package has the deployment lanes.
	-- An app that understands the whole deal can use its turn handling
	-- too. Older apps and app-only helpers keep their existing protocol.
	if #list > 0 and cfg.SoloSharedDeal == true and cfg.SoloNamed == true
			and type(cfg.SoloDeploymentLanes) == "table" then
		X.CivvisSoloApp = { others = others, rest = others };
	end
	return #list > 0;
end
-- Our own trial games name their seats beforehand; a person's game is looked at once.
--
-- Should the look fail, the seats are nobody's: Civ VI and the mod's own AI play them,
-- and the next event looks again. Named already, they were marked with this context
-- still hidden, and the first rival's turn never ended (single-20261225T164154Z t64).
local playing = nil;
local function show()
	if X.CivvisSoloMark ~= thisMark then return; end
	if playing == nil and cfg.RequireHarness ~= true then playing = true; end
	if playing == nil then
		local ok, found = pcall(start);
		if ok and found == "waiting for player" then retryRoster = show; return; end
		retryRoster = nil;
		if ok then
			playing = found == true;
			if playing then
				local got, value = pcall(GameConfiguration.GetValue, "CIVVIS_HIDE_HUD");
				hideHUD = got and (value == true or value == 1);
				got, value = pcall(GameConfiguration.GetValue, "CIVVIS_ANIMATIONS");
				hurry.choose(got and value);
			end
			if playing and canPair then pcall(function() LuaEvents.CivvisSoloPlaying(); end); end
		else
			X.CivvisSoloSeats, X.CivvisAiFixRest, rest = {}, nil, nil;
			if cfg.SoloEmbedded == true then X.CivvisRivalsEngine = "unavailable"; end
			pcall(function() Automation.Log("CIVVIS_SOLO start failed: " .. tostring(found) .. "\n"); Automation.Log("CIVVIS_SOLO .\n"); end);
		end
	end
	if playing then ContextPtr:SetHide(false); end
	if playing == nil then return; end
	local loading = X.CivvisSoloLoading;
	X.CivvisSoloLoading = nil;
	local ended = loading and loading.ended;
	if playing and ended ~= nil and home() == ended then afterPerson(ended); end
end
Events.LoadGameViewStateDone.Add(show);
Events.LoadScreenClose.Add(show);
