-- Turn 1 click-through guard for Gathering Storm's ExpansionIntro popup
-- (CivvisControlAutoClose.lua).
--
-- Shipped script modelled here:
--   DLC/Expansion2/UI/Additions/ExpansionIntro.lua
--     :88-92   OnShow() -> m_PageIndex = 1; Realize(); UIManager:QueuePopup(ContextPtr, ...)
--     :102-104 OnClose() -> UIManager:DequeuePopup(ContextPtr)
--     :107-114 OnNext() -> if m_PageIndex >= NUM_PAGES then OnClose() else advance end
--     :153-157 HideIfVisible() -> if ContextPtr:IsVisible() then OnClose() end
--     :161-166 Initialize() -> Controls.Close:RegisterCallback(Mouse.eLClick, OnClose);
--                              Controls.Next:RegisterCallback(Mouse.eLClick, OnNext);
--
-- Clicking quickly through Next -> Continue (slide 12) can deliver an extra
-- MouseEvents.LButtonDoubleClick to Base/Assets/UI/WorldInput.lua:3904 ->
-- OnSelectionDoubleTap (:1474-1489) right after ExpansionIntro dequeues,
-- moving the already-selected Turn 1 Settler before the player touches the map.
-- Deselecting units as ExpansionIntro closes on a person's turn keeps
-- UI.GetHeadSelectedUnit() nil for that trailing click while preserving stock
-- behaviour everywhere else.
-- Run: lua5.1 tools/civ6_control/mod/hotseat_expansion_intro_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."

local MODEL = [[
	local NUM_PAGES = 12
	local m_PageIndex = 1
	function Realize()
		h.realizes = h.realizes + 1
		h.page = m_PageIndex
	end
	function OnShow()
		h.shows = h.shows + 1
		m_PageIndex = 1
		Realize()
		UIManager:QueuePopup(ContextPtr, 40)
	end
	function OnClose()
		h.events[#h.events + 1] = "dequeue"
		UIManager:DequeuePopup(ContextPtr)
	end
	function OnNext()
		if m_PageIndex >= NUM_PAGES then
			OnClose()
		else
			m_PageIndex = m_PageIndex + 1
			Realize()
		end
	end
	function HideIfVisible()
		if ContextPtr:IsVisible() then OnClose() end
	end
	function Initialize()
		Controls.Close:RegisterCallback(Mouse.eLClick, OnClose)
		Controls.Next:RegisterCallback(Mouse.eLClick, OnNext)
	end
	Initialize()
]]

local function intro(config, opts)
	opts = opts or {}
	local h = { pid = opts.pid or 0, hidden = true, inQueue = false, shows = 0, realizes = 0,
		page = 0, deselects = 0, events = {}, callbacks = {}, logs = {} }
	local env = setmetatable({ CivvisControlConfig = config, ExposedMembers = {} }, { __index = _G })
	local manager = {}
	function manager:QueuePopup()
		h.inQueue, h.hidden = true, false
		if h.showHandler then h.showHandler() end
	end
	function manager:DequeuePopup()
		h.inQueue, h.hidden = false, true
	end
	function manager:IsInPopupQueue() return h.inQueue end
	env.UIManager = manager
	env.Mouse = { eLClick = 1 }
	local function button(name)
		return { RegisterCallback = function(_, kind, fn)
			if kind == env.Mouse.eLClick then h.callbacks[name] = fn end
		end }
	end
	env.Controls = { Close = button("Close"), Next = button("Next") }
	env.UI = {
		DeselectAllUnits = function()
			h.deselects = h.deselects + 1
			h.events[#h.events + 1] = "deselect"
		end,
		PlaySound = function() end,
	}
	env.Game = { GetLocalPlayer = function() return h.pid end, GetCurrentGameTurn = function() return 1 end }
	env.GameConfiguration = { IsHotseat = function() return opts.hotseat ~= false end }
	env.ContextPtr = {
		GetID = function() return "ExpansionIntro" end,
		IsHidden = function() return h.hidden end,
		IsVisible = function() return not h.hidden end,
		SetUpdate = function(_, f) h.tick = f end,
		SetShowHandler = function(_, f) h.showHandler = f end,
		ChangeParent = function() end,
		LookUpControl = function() return nil end,
	}
	env.Events = setmetatable({}, { __index = function(events, key)
		local event = { Add = function() end }
		rawset(events, key, event)
		return event
	end })
	env.LuaEvents = setmetatable({}, { __index = function(events, key)
		local event = setmetatable({ Add = function() end }, { __call = function() end })
		rawset(events, key, event)
		return event
	end })
	env.Automation = { Log = function(line) h.logs[#h.logs + 1] = line end, GetTime = function() return 10 end }
	env.DB = { Query = function(sql)
		if sql:find("civvis.harness", 1, true) then return opts.beat and { { age = 1 } } or {} end
		return {}
	end }
	env.h = h
	env.include = function(script)
		if script ~= "ExpansionIntro" then return end
		local model = assert(loadstring(MODEL, "ExpansionIntro"))
		setfenv(model, env)
		model()
	end
	local chunk = assert(loadfile(here .. "/CivvisControlAutoClose.lua"))
	setfenv(chunk, env)
	chunk()
	h.env = env
	return h
end

local HOTSEAT = { Hotseat = true, HotseatSeats = { 1, 2, 3, 4, 5 }, HotseatHumanSeats = { 0 },
	HotseatStubSeats = {}, RunTag = "hs" }
local PERSON = { RequireHarness = true, HarnessRun = "hs", OrdersDb = "/r/orders.sqlite",
	Hotseat = true, HotseatSeats = { 1, 2, 3, 4, 5 }, HotseatHumanSeats = { 0 },
	HotseatStubSeats = {}, RunTag = "hs" }

-- 1. Showing ExpansionIntro does NOT re-invoke OnShow via SetShowHandler, and
-- clicking Next 12 times (Continue on slide 12) deselects units BEFORE dequeue.
do
	local h = intro(PERSON, { pid = 0, hotseat = true, beat = true })
	h.env.OnShow()
	assert(h.shows == 1, "ShowHandler must not re-enter ExpansionIntro's OnShow: " .. h.shows)
	assert(h.inQueue and h.page == 1, "popup opened on slide 1")
	for _ = 1, 11 do h.callbacks.Next() end
	assert(h.inQueue and h.page == 12 and h.deselects == 0, "slides 1..12 stay up without deselecting")
	h.callbacks.Next()
	assert(not h.inQueue and h.deselects == 1, "Continue on slide 12 closes and deselects units")
	assert(h.events[1] == "deselect" and h.events[2] == "dequeue",
		"units are deselected before DequeuePopup hands clicks back to the world map")
end

-- 2. Clicking the X close button and pressing Escape (HideIfVisible) also guard.
do
	local h = intro(HOTSEAT, { pid = 0, hotseat = true })
	h.env.OnShow()
	h.callbacks.Close()
	assert(not h.inQueue and h.deselects == 1, "Controls.Close uses the wrapped OnClose")
	h.env.OnShow()
	h.env.HideIfVisible()
	assert(not h.inQueue and h.deselects == 2, "HideIfVisible calls the wrapped OnClose")
end

-- 3. On a CIVVIS seat's turn (not a person's), units are not touched.
do
	local h = intro(HOTSEAT, { pid = 1, hotseat = true })
	h.env.OnShow()
	h.callbacks.Close()
	assert(not h.inQueue and h.deselects == 0, "CIVVIS seat's close does not deselect")
end

-- 4. Person-facing install with no live harness, or outside hotseat: completely stock.
do
	local stale = intro(PERSON, { pid = 0, hotseat = true, beat = false })
	stale.env.OnShow()
	stale.callbacks.Close()
	assert(not stale.inQueue and stale.deselects == 0, "no live harness: stock close")

	local solo = intro(PERSON, { pid = 0, hotseat = false, beat = true })
	solo.env.OnShow()
	solo.callbacks.Close()
	assert(not solo.inQueue and solo.deselects == 0, "single-player game: dormant, stock close")
end

print("hotseat_expansion_intro_test: ok")
