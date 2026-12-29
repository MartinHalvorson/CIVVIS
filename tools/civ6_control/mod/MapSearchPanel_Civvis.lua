-- MapSearchPanel.lua:1289 includes this before registering its handlers.
-- MinimapPanel.lua:85,517 closes all four menus on every local player
-- change. Keep the person's search in its own context during a paired
-- End Turn, including the current result and the field being edited.
local change = OnLocalPlayerChanged;
local opened = OnMapSearchPanelOpened;
local closed = OnMapSearchPanelClosed;
if type(change) ~= "function" or type(opened) ~= "function" or type(closed) ~= "function"
		or not Events.GameCoreEventPublishComplete or not Game.GetLocalObserver then return; end

local mark, held;
local root = "/InGame/MinimapPanel/";
local menus = { "MapSearch", "MapOptions", "MapPinList", "Lens" };
local function menu()
	for _, name in ipairs(menus) do
		local panel = ContextPtr:LookUpControl(root .. name .. "Panel");
		if panel and not panel:IsHidden() then return name, panel; end
	end
end
local function remember(open)
	local name, panel = menu();
	if not name then return; end
	local button = ContextPtr:LookUpControl(root .. name .. "Button");
	if not button or not button:IsSelected() then return; end
	local search, focus = name == "MapSearch", nil;
	if search then
		if Controls.MapSearchBox:HasFocus() then focus = Controls.MapSearchBox;
		elseif Controls.MapSearchFilterBox:HasFocus() then focus = Controls.MapSearchFilterBox; end
	end
	held = { open=open, panel=panel, button=button, search=search, focus=focus };
end
function OnLocalPlayerChanged(id, previous, ...)
	local open = ExposedMembers and ExposedMembers.CivvisSoloHandoff;
	if mark and mark == ExposedMembers.CivvisSoloMark and id == Game.GetLocalPlayer() and id == Game.GetLocalObserver() then
		if open and open.paired and id == open.seat and open.person ~= nil and id ~= open.person
				and ExposedMembers.CivvisSoloViewer == open.person then
			held = nil;
			pcall(remember, open);
		elseif not (held and held.open.paired and id == held.open.person
				and (held.open == open or held.open.returned == mark)) then
			held = nil;
		end
	else
		held = nil;
	end
	if held and held.search then
		held.id, held.previous = id, previous;
		return;
	end
	return change(id, previous, ...);
end
function OnMapSearchPanelClosed(...)
	if held and held.search then return; end
	return closed(...);
end
function OnMapSearchPanelOpened(...)
	if held and held.search and held.restoring then return; end
	return opened(...);
end

-- Restore only before the next draw and only after the controller has
-- confirmed the return. Leave another menu or a new conversation alone.
local function restore(old)
	local open = old.open;
	if not open.paired or mark ~= ExposedMembers.CivvisSoloMark or open.returned ~= mark
			or Game.GetLocalPlayer() ~= open.person or Game.GetLocalObserver() ~= open.person
			or old.button:IsHidden() or menu() then return false; end
	local popups = UIManager and UIManager.GetPopupStack and UIManager:GetPopupStack();
	if popups and #popups > 0 then return false; end
	for _, name in ipairs({ "TopOptionsMenu", "DiplomacyActionView", "DiplomacyDealView", "EndGameMenu" }) do
		local screen = ContextPtr:LookUpControl("/InGame/" .. name);
		if screen and not screen:IsHidden() then return false; end
	end
	old.restoring = true;
	old.panel:SetHide(false);
	old.button:SetSelected(true);
	if old.focus and not old.focus:HasFocus() then old.focus:TakeFocus(); end
	return true;
end
LuaEvents.CivvisSoloPlaying.Add(function()
	if mark then return; end
	mark = ExposedMembers.CivvisSoloMark;
	if not mark then return; end
	Events.GameCoreEventPublishComplete.Add(function()
		if not held then return; end
		local old = held;
		local ok, shown = pcall(restore, old);
		held = nil;
		if old.search and not (ok and shown) then change(old.id, old.previous); end
	end);
end);
