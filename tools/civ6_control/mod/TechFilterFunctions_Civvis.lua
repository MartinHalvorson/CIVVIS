-- TechFilterFunctions.lua:21 also runs in the civics tree. In TechTree
-- alone, Initialize registers a full layout and control allocation on
-- every LocalPlayerChanged, even when closed (TechTree.lua:1971,2064).
-- The two changes for End Turn leave the same player's tree in place.
if ContextPtr:GetID() ~= "TechTree" then return; end
local installed = false;
LuaEvents.CivvisSoloPlaying.Add(function()
	if installed or type(BuildTree) ~= "function" or type(HasCapability) ~= "function"
			or not HasCapability("CAPABILITY_TECH_TREE") then return; end
	local build = BuildTree;
	local function changed(id, ...)
		local open = ExposedMembers.CivvisSoloOpen;
		if open and open.paired and (id == open.seat or id == open.person) then return; end
		return build(id, ...);
	end
	Events.LocalPlayerChanged.Remove(build);
	Events.LocalPlayerChanged.Add(changed);
	installed = true;
end);
