-- NotificationPanel_Civvis.lua: nothing is left in the panel's list after a clear.
-- Run from the repository root: lua5.1 tools/civ6_control/mod/solo_notifications_test.lua
local released;
local lists;
-- The shipped loop (NotificationPanel.lua:1751) and what it calls, as they are.
local function release(kinds, name, id)
	local ids = kinds[name];
	for i, other in ipairs(ids) do
		if other == id then table.remove(ids, i); break; end
	end
	if #ids == 0 then released[name] = (released[name] or 0) + 1; kinds[name] = nil; end
end
local function shipped()
	for _, kinds in pairs(lists) do
		for name, ids in pairs(kinds) do
			for _, id in ipairs(ids) do release(kinds, name, id); end
		end
	end
end
local function fill()
	released, lists = {}, { [0] = {}, [3] = {} };
	for name, count in pairs({ one = 1, two = 2, three = 3, many = 400 }) do
		lists[0][name], lists[3][name] = {}, {};
		for id = 1, count do lists[0][name][id] = id; lists[3][name][id] = id; end
	end
end

fill();
shipped();
assert(lists[0].two ~= nil and #lists[0].two == 1, "the shipped loop leaves one of two: the reason for this file");

ClearNotifications = shipped;
dofile("tools/civ6_control/mod/NotificationPanel_Civvis.lua");
assert(ClearNotifications ~= shipped);
fill();
ClearNotifications();
for seat, kinds in pairs(lists) do
	assert(next(kinds) == nil, "seat " .. seat .. " keeps " .. tostring(next(kinds)));
end
for name, times in pairs(released) do
	assert(times == 2, name .. ": each seat's button is given back once, not " .. times);
end
print("solo_notifications_test: ok");
