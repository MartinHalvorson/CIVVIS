-- Civ VI's list of notifications, emptied whole.
--
-- The shipped panel loads every file named like this one (NotificationPanel.lua:1896).
-- Its ClearNotifications (:1751) takes each entry out of the list it is walking:
--     for _, id in ipairs( notification.m_IDs ) do ReleaseNotificationEntry( playerID, id, true ); end
-- so of two or more notifications of one kind every second one stays, with its button.
-- OnNotificationRefreshRequested then destroys the buttons (:1656), and the next
-- notification of that kind gives a destroyed one a click handler (:1028): a write into
-- freed memory, which stopped the game with "memory corruption of free block" at t134
-- of single-20261224T140811Z. A refresh comes with every change of the local player, so
-- with every turn a CIVVIS rival ends (CivvisSolo.lua, `CivvisSoloPress`).
local clear = ClearNotifications;
function ClearNotifications()
	-- Each pass takes out half of what is left: enough for 4,095 of one kind.
	for _ = 1, 12 do clear(); end
end

-- OnLocalPlayerChanged restores every notification for the temporary
-- player. OnNotificationAdded can sound even with a transparent HUD
-- (NotificationPanel.lua:1498-1503,1588-1604,1794-1799). Leave the
-- person's notifications to the normal handlers, including on return.
local function borrowed(id)
	local viewer = ExposedMembers and ExposedMembers.CivvisSoloViewer;
	return viewer ~= nil and id ~= viewer;
end
local changed = OnLocalPlayerChanged;
local added = OnNotificationAdded;
if changed then
	function OnLocalPlayerChanged(...)
		if not borrowed(Game.GetLocalPlayer()) then return changed(...); end
	end
end
if added then
	function OnNotificationAdded(id, ...)
		if not borrowed(id) then return added(id, ...); end
	end
end
