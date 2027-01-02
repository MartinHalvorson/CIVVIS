-- Four rare faults of a Single Player game with CIVVIS rivals, each in the fake game of
-- solo_seat_test.lua: "Stop asking" on a rival's offer, a person's proposals that nobody
-- answers, a look at them while the game core works, and what a stopped engine leaves.
--
-- Run: lua5.1 tools/civ6_control/mod/solo_leftovers_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/solo_seat_test.lua"))
local source = file:read("*a"); file:close()
local stop = assert(source:find("\nlocal function privacy(", 1, true), "the fake game of solo_seat_test.lua has moved")
local game, fire = assert(loadstring(source:sub(1, stop) .. "return game, fire", "solo_seat_test.lua"))()
local function stored(value) if value ~= nil then return value end end
local function frames(g, n) for _ = 1, n do g.frame(0.1) end end
local function count(list) local n = 0; for _ in pairs(list) do n = n + 1 end; return n end

-- What a game saves with its players. Only the game core may write it.
local function saving(g, save)
	for id, player in pairs(g.shared.Players) do
		function player:GetProperty(key) return stored(save[id .. "/" .. key]) end
		function player:SetProperty(key, value)
			assert(g.core or g.starting, "no game writes on the UI thread")
			save[id .. "/" .. key] = value
		end
	end
end

-- 1. "STOP ASKING" ----------------------------------------------------------------------
local WORK, OTHER, CITY, PACT = { "work", 12, 34 }, { "work", 12, 35 }, { "city", 1, 7 }, { "agreement", 3, 0 }
local PEACE, HORSES = { "agreement", 4, 0 }, { "resource", 0, 5 }
-- `marked(item)`: whether Civ VI calls a thing unacceptable as soon as it is on the table.
local function trading(save, marked)
	local g = game(0, { age = 1, lineup = "mixed" })
	g.shared.DealItemTypes.GREATWORK = "work"
	local get = g.shared.DealManager.GetWorkingDeal
	g.shared.DealManager.GetWorkingDeal = function(...)
		local deal = get(...)
		local add = deal.AddItemOfType
		function deal:AddItemOfType(...)
			local item = add(self, ...)
			if marked ~= "silent" then
				function item:IsUnacceptable()
					if self.bad == nil and marked then return marked(self) end
					return self.bad == true
				end
			end
			return item
		end
		return deal
	end
	saving(g, save)
	fire(g.hooks.loaded); g.toFirst(); g.frame(0.01); g.close(1)
	-- Rival `seat` wants this thing of the person's for 50 Gold. Whether the offer is made.
	function g.asks(turn, seat, ...)
		local items = { { from = seat, kind = "gold", amount = 50, duration = 0 } }
		for _, thing in ipairs({ ... }) do
			items[#items + 1] = { from = 0, kind = thing[1], sub = thing[2], value = thing[3], amount = 0, duration = 0 }
		end
		g.X.CivvisSoloAsks = g.X.CivvisSoloAsks or {}
		g.X.CivvisSoloAsks[seat] = { { to = 0, kind = "MAKE_DEAL", turn = turn - 1, items = items } }
		g.sessions, g.deals, g.unheard, g.turn = {}, {}, nil, turn
		g.active = nil; g.open(0)
		for _, deal in ipairs(g.deals) do
			if deal:find("^" .. seat .. ">0 proposed") then
				-- The screen copies the offer to the person's own side (DiplomacyDealView.lua:3043).
				g.tables["0>" .. seat] = g.tables[seat .. ">0"]
				fire(g.hooks.said, seat, 0, { Initiator = seat, StatementType = "MAKE_DEAL", DealAction = "proposed", RespondingToDealAction = "none" })
				return true
			end
		end
		return false
	end
	-- The person presses the button on it, and the rival's side answers. Civ VI names nobody as
	-- the one who began (-1). With `initiator` it does, which a talk of the person's own may.
	function g.press(seat, thing, act, initiator)
		for _, item in ipairs(g.table(0, seat)) do
			if item.from == 0 and item.kind == thing[1] and item.sub == thing[2] and item.value == thing[3] then item.bad = true end
		end
		fire(g.hooks.said, seat, 0, { Initiator = initiator or -1, StatementType = "MAKE_DEAL", RespondingToDealAction = act or "inspect" })
	end
	return g
end
for _, thing in ipairs({ WORK, CITY, PACT }) do
	-- A plain no: it may ask again, as before.
	local save = {}
	local g = trading(save)
	assert(g.asks(10, 1, thing) and g.asks(20, 1, thing))
	fire(g.hooks.said, 1, 0, { Initiator = -1, StatementType = "MAKE_DEAL", RespondingToDealAction = "rejected" })
	assert(g.asks(30, 1, thing) and next(save) == nil, "a refusal without the button changes nothing")
	-- The button: never again in this game, but that rival and that thing only.
	g.press(1, thing)
	assert(not g.asks(40, 1, thing), thing[1] .. " asked for again after Stop asking")
	assert(#g.table(1, 0) == 0, "nothing of it stays on the table")
	assert(g.asks(41, 1, OTHER) and g.asks(50, 3, thing) and not g.asks(60, 1, OTHER, thing))
	-- It takes nobody else's turn to ask.
	g.X.CivvisSoloAsks[3] = { { to = 0, kind = "MAKE_DEAL", turn = 69, items = { { from = 3, kind = "gold", amount = 5, duration = 0 } } } }
	assert(not g.asks(70, 1, thing) and #g.deals == 1 and g.deals[1]:find("^3>0 proposed"))
	-- A second thing joins the first, and both are in the save.
	assert(g.asks(80, 1, OTHER)); g.press(1, OTHER)
	g = trading(save)
	assert(not g.asks(90, 1, thing) and not g.asks(91, 1, OTHER) and g.asks(92, 1, { "work", 1, 2 }), "forgotten after a load")
	assert(g.asks(98, 3, thing))
	g = trading({}); assert(g.asks(10, 1, thing), "another game")
end
do
	-- Refused for good without a second look at the offer in between.
	local g = trading({}); assert(g.asks(10, 1, WORK)); g.press(1, WORK, "never"); assert(not g.asks(20, 1, WORK))
	-- Civ VI's AI marks things as well: not what the person added to the offer, nor in a talk of theirs.
	local save = {}
	g = trading(save); assert(g.asks(10, 1, WORK))
	local copy = g.table(0, 1); copy[#copy + 1] = { bad = true, kind = "agreement", sub = 3, value = 0, from = 0,
		IsUnacceptable = function() return true end, GetFromPlayerID = function() return 0 end, GetType = function() return "agreement" end,
		GetSubType = function() return 3 end, GetValueType = function() return 0 end }
	fire(g.hooks.said, 1, 0, { Initiator = -1, StatementType = "MAKE_DEAL", RespondingToDealAction = "inspect" })
	assert(g.asks(20, 1, PACT) and next(save) == nil)
	g.press(1, PACT, "inspect", 0); assert(g.asks(30, 1, PACT) and next(save) == nil)
	-- A game that is closing takes no more orders. This session still knows.
	g.shared.UI.RequestPlayerOperation = function() error("game shutting down") end
	g.press(1, PACT); assert(not g.asks(40, 1, PACT))
end
do
	-- Civ VI's own word on a thing it has just put on the table.
	local g = trading({}, function(item) return item.value == 34 or item.from == 1 or item.kind == "resource" or item.sub == 4 end)
	assert(not g.asks(10, 1, WORK) and g.asks(11, 1, OTHER))
	assert(g.asks(20, 1, HORSES), "the button is on Great Works, cities and pacts only")
	assert(g.asks(30, 1, PEACE), "an offer of peace always comes through")
	-- Where it has none, or cannot say, everything is asked for as before.
	for _, how in ipairs({ "silent", function() error("no such call") end, function() end }) do
		g = trading({}, how); assert(g.asks(10, 1, WORK) and g.asks(20, 1, CITY) and g.asks(30, 1, PACT))
	end
end

-- 2 and 3. PROPOSALS OF THE PERSON'S THAT NOBODY ANSWERS --------------------------------
local function proposing(why)
	local h = game(0, { age = 1, lineup = "mixed" })
	h.left, h.looks = {}, 0
	local deals, core = h.shared.DealManager, h.shared.UI
	local send = deals.SendWorkingDeal
	deals.HasPendingDeal = function(a, b)
		-- Seat 1 is next: whether to mark it (`unsettled`) is asked apart from this.
		if a == 0 and b ~= 1 then
			h.looks = h.looks + 1
			assert(h.atWork == nil or h.allowed, "looked a proposal up while the core works")
		end
		return h.left[a .. ">" .. b] == true
	end
	-- As in Civ VI: asked well after the talk was opened, the rival lets go of it.
	deals.SendWorkingDeal = function(action, a, b)
		if action == "inspect" and h.talked == a .. ">" .. b then h.left[a .. ">" .. b] = nil end
		send(action, a, b)
	end
	core[why == "processing" and "IsProcessingMessages" or "IsGameCoreBusy"] = function() return h.atWork == true end
	fire(h.hooks.loaded); h.open(0); frames(h, 40)
	assert(#h.talks == 0)
	return h
end
for _, why in ipairs({ "busy", "processing" }) do
	-- Two and three at once: all gone in this turn, one talk after the other.
	for most = 1, 3 do
		local h = proposing(why)
		for seat = 1, most do h.left["0>" .. seat] = true end
		fire(h.hooks.begin)
		for _ = 1, 60 * most do
			h.frame(0.1)
			assert(count(h.sessions) <= 1, "two talks at a time")
		end
		assert(next(h.left) == nil, count(h.left) .. " of " .. most .. " proposals left")
		assert(#h.talks == most and #h.deals == most and next(h.sessions) == nil)
		h.looks = 0; frames(h, 50); assert(h.looks == 0, "and then it rests")
	end
	-- One that stays is tried once a turn. It does not keep the other waiting.
	local h = proposing(why)
	h.left["0>1"], h.left["0>3"] = true, true
	local send = h.shared.DealManager.SendWorkingDeal
	h.shared.DealManager.SendWorkingDeal = function(action, a, b) if b ~= 3 then send(action, a, b) end end
	fire(h.hooks.begin); frames(h, 200)
	assert(#h.talks == 2 and h.left["0>3"] and not h.left["0>1"])
	fire(h.hooks.begin); frames(h, 200); assert(#h.talks == 3, "once more in the next turn")

	-- The core works as the turn begins: no look then, but one as soon as it rests.
	h = proposing(why); h.atWork = true; h.left["0>3"] = true
	fire(h.hooks.begin); frames(h, 50)
	assert(#h.talks == 0); h.atWork = nil
	frames(h, 15); assert(h.looks > 0 and #h.talks == 0, "theirs may still be answered")
	frames(h, 100); assert(next(h.left) == nil and #h.talks == 1, "left for good after a busy start")
	-- The turn is over by then: dropped, and looked up no more.
	h = proposing(why); h.atWork = true; h.left["0>3"] = true
	fire(h.hooks.begin); frames(h, 50); h.active, h.atWork = 9, nil
	h.looks = 0; frames(h, 100); assert(h.looks == 0 and #h.talks == 0)
	h.active = 0; frames(h, 100); assert(h.looks == 0, "until their next turn")
	fire(h.hooks.begin); frames(h, 60); assert(next(h.left) == nil and #h.talks == 1)
	-- It never rests: after half a minute it is done all the same (`rested`), for
	-- such a proposal can be what keeps the game at work.
	h = proposing(why); h.atWork = true; h.left["0>3"] = true
	fire(h.hooks.begin); frames(h, 290); assert(#h.talks == 0)
	h.allowed = true; frames(h, 20); assert(#h.talks == 1 and h.talks[1] == "0>3 MAKE_DEAL")
	h.allowed = nil; frames(h, 280); h.allowed = true; frames(h, 330)
	assert(next(h.left) == nil and #h.talks == 1)
end

-- 4. AN ENGINE THAT HAS STOPPED ----------------------------------------------------------
local save, spies, made = {}, {}, 0
local function spy(owner, id)
	spies[owner] = spies[owner] or {}
	local unit = { GetID = function() return id end, GetType = function() return 7 end, GetX = function() return 8 end, GetY = function() return 9 end,
		GetExperience = function() return { GetExperiencePoints = function() return 0 end, HasPromotion = function() return false end,
			ChangeExperience = function() end } end, owner = owner }
	spies[owner][id] = unit
	return unit
end
local images, engines = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
local function session()
	local set = { embedded = true, lineup = "site", response = "7\t0\t0\n" }
	local h = game(0, set)
	local shared = h.shared
	shared.GameConfiguration.GetStartTurn = function() return 1 end
	shared.GameInfo.Units = { [7] = { UnitType = "UNIT_SPY" } }
	shared.GameInfo.UnitPromotions = function() return function() end end
	shared.UnitManager.Kill = function(unit) spies[unit.owner][unit.GetID()] = nil end
	shared.UnitManager.InitUnit = function(owner) made = made + 1; return spy(owner, 900 + made) end
	saving(h, save)
	for id, player in pairs(shared.Players) do
		function player:GetUnits() return { Members = function() return pairs(spies[id] or {}) end } end
	end
	-- What is really gone is the collector's to say.
	images[shared.CivvisPlanner] = true
	local new = shared.CivvisPlanner.new
	shared.CivvisPlanner.new = function(...) local engine = new(...); engines[engine] = true; return engine end
	shared.CivvisPlanner = nil
	local pretend = shared.collectgarbage
	shared.collectgarbage = function(what, size)
		if what == "collect" then collectgarbage("collect"); collectgarbage("collect") end
		return pretend(what, size)
	end
	local open = h.open
	h.open = function(id) h.starting = true; open(id); h.starting = nil end
	h.spares, h.plays = h.hooks.spares[1], h.hooks.plays[1]
	fire(h.hooks.loaded); h.toFirst()
	return h
end
local function round(h, from)
	for id = from, 5 do h.open(id); h.close(id) end
end
do
	for seat = 1, 5 do spy(seat, 10 + seat) end
	local h = session()
	h.ports[1].emit("state", { turn = 7 }, "{}"); frames(h, 3)
	assert(count(engines) == 1 and count(images) == 1, "the first rival has thought")
	for seat = 1, 5 do assert(not h.spares(seat) and h.plays(seat)) end
	-- It stops in the middle of that rival's turn.
	h.cleared = 0
	h.ports[1].emit("seat", { local_player = 2 }, "{}")
	assert(h.X.CivvisRivalsEngine == "wrong seat")
	frames(h, 80); assert(h.over)
	assert(h.cleared == 0 and not h.spares(1), "that turn first comes to its end")
	h.close(1); h.open(2)
	assert(h.cleared == 1 and count(engines) == 0 and count(images) == 0,
		count(engines) .. " engines and " .. count(images) .. " planners stay in memory")
	-- Each rival's Spies from its own next turn on, and never before the record of them is gone.
	assert(h.spares(2) and save["2/CivvisSoloSpies1"] == "" and not h.plays(2), "nobody moves this rival's Spies")
	assert(not h.spares(3) and save["3/CivvisSoloSpies1"] ~= "" and not h.spares(1))
	h.close(2); round(h, 3)
	local before = made
	for turn = 8, 10 do
		h.turn = turn; h.open(0); frames(h, 5); h.close(0); round(h, 1)
		for seat = 1, 5 do assert(h.spares(seat) and not h.plays(seat) and save[seat .. "/CivvisSoloSpies1"] == "") end
	end
	assert(made == before and h.cleared == 1, "once, and no Spy is replaced while Civ VI has them")
	-- After a load the engine is back. What Civ VI began with them is ended before it gives an order.
	h.turn = 11
	local after = session()
	assert(after.X.CivvisSoloPlanner and not after.spares(1) and after.plays(1))
	assert(made == before + 1 and spies[1][900 + made] and save["1/CivvisSoloSpies1"] ~= "", "each Spy is replaced once")
	after.close(1); round(after, 2); assert(made == before + 5)
	after.turn = 8; after.open(1); assert(made == before + 5)
end
-- An engine that only rests, or a rival whose turn was missed, keeps its Spies and its memory.
do
	save = {}
	local h = session()
	h.ports[1].emit("state", { turn = 7 }, "{}"); frames(h, 3)
	h.cleared = 0
	h.scheduler.timeout(); frames(h, 80); h.close(1)
	assert(h.X.CivvisRivalsEngine == "missed turn")
	round(h, 2); h.turn = 8; h.open(0); h.close(0); round(h, 1)
	assert(count(images) == 1 and h.X.CivvisSoloPlanner.turn)
	for seat = 1, 5 do assert(not h.spares(seat)) end
end
print("solo_leftovers_test: ok")
