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
ClearNotifications = function()
	-- Each pass takes out half of what is left: enough for 4,095 of one kind.
	for _ = 1, 12 do clear(); end
end
