-- TechFilterFunctions.lua:21 loads before either screen registers its
-- callbacks. TechTree.lua:1971,2064 rebuilds the entire tree even when
-- closed. CivicsTree.lua:1491,2439 resets the scroll position. Leave
-- both as the player had them through a paired End Turn.
local screen = ContextPtr:GetID();
if screen ~= "TechTree" and screen ~= "CivicsTree" then return; end
local installed = false;
LuaEvents.CivvisSoloPlaying.Add(function()
	if installed or type(HasCapability) ~= "function" then return; end
	local refresh;
	if screen == "TechTree" then
		if type(BuildTree) ~= "function" or not HasCapability("CAPABILITY_TECH_TREE") then return; end
		refresh = BuildTree;
	else
		if type(OnLocalPlayerChanged) ~= "function" or not HasCapability("CAPABILITY_CIVICS_TREE") then return; end
		refresh = OnLocalPlayerChanged;
	end
	local held = nil;
	local function changed(id, ...)
		local open = ExposedMembers.CivvisSoloHandoff or ExposedMembers.CivvisSoloOpen;
		local previous = held;
		held = nil;
		-- The controller may already have returned the view and cleared
		-- the handoff, with a different rival now playing in gameplay.
		if previous and previous.paired and id == previous.person and (previous == open
				or (previous.returned and previous.returned == ExposedMembers.CivvisSoloMark)) then return; end
		if open and open.paired and id == open.seat and ExposedMembers.CivvisSoloViewer == open.person then
			held = open;
			return;
		end
		return refresh(id, ...);
	end
	Events.LocalPlayerChanged.Remove(refresh);
	Events.LocalPlayerChanged.Add(changed);
	-- OnShutdown removes the registered callback by name (CivicsTree.lua:2199).
	if screen == "CivicsTree" then OnLocalPlayerChanged = changed; end
	installed = true;
end);
