-- Round 3 Workshop, UTF-8, Hotseat, Solo, Team & Mod Compatibility regression tests.
-- Run from the repository root under Lua 5.1.
local function readFile(path)
	local f = assert(io.open(path, "r"), "cannot open " .. path)
	local text = f:read("*a")
	f:close()
	return text
end

local passed = 0
local function check(name, cond, detail)
	assert(cond, name .. (detail and (": " .. tostring(detail)) or ""))
	passed = passed + 1
end

-- 1. UTF-8 preservation (no %c corrupting multibyte bytes on macOS UTF-8 CTYPE),
--    valid JSON floats (0.0004 -> "0", not "0."), and % -> \u0025 escaping.
do
	local files = {
		"tools/civ6_control/mod/CivvisPersonBoard.lua",
		"tools/civ6_control/mod/CivvisWatch.lua",
		"tools/civ6_control/mod/CivvisControlHeartbeat.lua",
		"tools/civ6_control/mod/CivvisHotseatCover.lua",
		"tools/civ6_control/mod/CivvisControlAutoClose.lua",
	}
	for _, path in ipairs(files) do
		local src = readFile(path)
		check("no_percent_c_" .. path, not src:find("%%c", 1, true), "found %c in " .. path)
		check("escapes_percent_" .. path, src:find("\\u0025", 1, true) ~= nil, "missing \\u0025 escape in " .. path)
	end

	-- Exercise CivvisPersonBoard.encode & emit live with CJK, Cyrillic, %, and near-zero float.
	local logged = {}
	local env = setmetatable({
		Automation = { Log = function(s) logged[#logged + 1] = s end },
		CivvisConfig = { HotseatPersonBoard = true, RunTag = "r3" },
		ContextPtr = { GetID = function() return "CivvisPersonBoard" end, SetHide = function() end },
		Events = setmetatable({}, { __index = function(t, k)
			local e = { Add = function() end, Remove = function() end }
			rawset(t, k, e)
			return e
		end }),
		LuaEvents = setmetatable({}, { __index = function(t, k)
			local e = { Add = function() end, Remove = function() end }
			rawset(t, k, e)
			return e
		end }),
		ExposedMembers = {},
		Game = { GetCurrentGameTurn = function() return 1 end, GetLocalPlayer = function() return 0 end },
		UI = { GetElapsedTime = function() return 1.0 end },
	}, { __index = _G })
	local fn = assert(loadstring(readFile("tools/civ6_control/mod/CivvisPersonBoard.lua"), "=CivvisPersonBoard.lua"))
	setfenv(fn, env)
	fn()
	local pb = env.CivvisPersonBoard
	check("pb_near_zero_float", pb.encode(0.0004) == "0", pb.encode(0.0004))
	check("pb_neg_zero_float", pb.encode(-0.0004) == "0", pb.encode(-0.0004))
	check("pb_whole_float", pb.encode(15.0001) == "15", pb.encode(15.0001))
	check("pb_normal_float", pb.encode(1.25) == "1.25", pb.encode(1.25))
	local utf8City = "京都-Москва-50%\"test"
	local encoded = pb.encode(utf8City)
	check("pb_utf8_preserved", encoded:find("京都", 1, true) ~= nil and encoded:find("Москва", 1, true) ~= nil, encoded)
	pb.emit("r3", "test", { city = utf8City, ["k\"1"] = 0.0002 })
	check("pb_logged_escaped_percent", #logged == 1 and not logged[1]:find("%", 1, true) and logged[1]:find("\\u0025", 1, true) ~= nil, logged[1])
	check("pb_logged_escaped_key", logged[1]:find('"k\\"1":0', 1, true) ~= nil, logged[1])
end

-- 2. HeroChoice modal dismissability in CivvisControlAutoClose.lua (CivvisDialogDismissable).
do
	local src = readFile("tools/civ6_control/mod/CivvisControlAutoClose.lua")
	local body = assert(src:match("(CivvisDialogDismissable = function%(options, id%).-\nend)\n"),
		"expected CivvisDialogDismissable(options, id)")
	local env = setmetatable({ CANCEL_COMMAND = "CANCEL" }, { __index = _G })
	local fn = assert(loadstring(body .. "\nreturn CivvisDialogDismissable", "=dialog"))
	setfenv(fn, env)
	local dismissable = fn()
	local twoChoice = {
		{ Type = "Button", CommandString = "CHOICE_A" },
		{ Type = "Button", CommandString = "CHOICE_B" },
	}
	local okStock = dismissable(twoChoice)
	check("stock_forced_choice_kept", okStock == false)
	local okHero, btns = dismissable(twoChoice, "HeroChoice_SelectHero")
	check("hero_choice_dismissable_on_ai_turn", okHero == true and btns == "CHOICE_A+CHOICE_B", tostring(okHero) .. "/" .. tostring(btns))
	local dirtyBtns = { { Type = "Button", CommandString = 'BAD"BTN\n1' } }
	local okDirty, cleanBtns = dismissable(dirtyBtns)
	check("dialog_buttons_sanitized", okDirty == true and cleanBtns == "BADBTN1", cleanBtns)
end

-- 3. Multi-human Hotseat glass isolation in CivvisHotseatCover.lua.
do
	local src = readFile("tools/civ6_control/mod/CivvisHotseatCover.lua")
	check("hotseat_cover_teardown_other_person_glass",
		src:find('CivvisHotseatCover.glassDown("other_person")', 1, true) ~= nil)
	check("hotseat_cover_handover_checks_glass_seat",
		src:find("g ~= nil and g.seat == pid and CivvisHotseatCover.glassView()", 1, true) ~= nil)
end

-- 4. CivvisSolo.lua: non-0 human seat on direct save load + modulo-63 following() wrap.
do
	local soloSrc = readFile("tools/civ6_control/mod/CivvisSolo.lua")
	local markSrc = readFile("tools/civ6_control/mod/CivvisSoloMark.lua")
	check("solomark_publishes_person", markSrc:find("X.CivvisSoloPerson = me;", 1, true) ~= nil)
	-- Live test following() with seat 0 eliminated, seat 1 CIVVIS AI, seat 2 Human, seat 3 CIVVIS AI.
	local gameEvents = {}
	local events = {}
	local function mkEv(tbl)
		return setmetatable(tbl, { __index = function(t, k)
			local e = { handlers = {}, Add = function(f) t[k].handlers[#t[k].handlers + 1] = f end, Remove = function() end }
			rawset(t, k, e)
			return e
		end })
	end
	local alive = {
		[1] = { GetID = function() return 1 end, IsMajor = function() return true end, IsAlive = function() return true end, IsHuman = function() return false end },
		[2] = { GetID = function() return 2 end, IsMajor = function() return true end, IsAlive = function() return true end, IsHuman = function() return true end },
		[3] = { GetID = function() return 3 end, IsMajor = function() return true end, IsAlive = function() return true end, IsHuman = function() return false end },
	}
	local X = {}
	local env = setmetatable({
		CivvisControlConfig = { Solo = true, SoloSeats = { 1, 3 } },
		ExposedMembers = X,
		Players = alive,
		PlayerManager = { GetWasEverAliveMajors = function() return { alive[1], alive[2], alive[3] } end },
		PlayerConfigurations = setmetatable({}, { __index = function() return { GetSlotStatus = function() return 1 end } end }),
		SlotStatus = { SS_TAKEN = 1 },
		Game = { GetCurrentGameTurn = function() return 10 end },
		GameConfiguration = { IsAnyMultiplayer = function() return false end },
		Events = mkEv(events),
		GameEvents = mkEv(gameEvents),
		LuaEvents = mkEv({}),
		Automation = { Log = function() end },
		WarTypes = {},
	}, { __index = _G })
	local fn = assert(loadstring(soloSrc, "=CivvisSolo.lua"))
	setfenv(fn, env)
	fn()
	-- CivvisSoloMark.rivals() publishes CivvisSoloSeats and CivvisSoloPerson after load.
	X.CivvisSoloSeats = { [1] = true, [3] = true }
	X.CivvisSoloPerson = 2
	-- After seat 3 finishes, wrapping modulo 63 finds seat 1 (even though seat 0 is dead/absent!).
	check("solo_following_wraps_past_dead_seat_0", X.CivvisSoloAfter(3) == 1, X.CivvisSoloAfter(3))
	-- After seat 1 finishes, next alive major is human seat 2 -> returns nil.
	check("solo_following_stops_at_human_seat_2", X.CivvisSoloAfter(1) == nil, X.CivvisSoloAfter(1))
	-- After human seat 2 finishes, next alive major is CIVVIS seat 3.
	check("solo_following_marks_after_human_seat_2", X.CivvisSoloAfter(2) == 3, X.CivvisSoloAfter(2))
end

-- 5. Deals.lua: Human+AI teammates unmanaged; QuickDeals.lua: nil-safe restore & closed cleanup.
do
	local dealsSrc = readFile("tools/civ6_control/rivals/Deals.lua")
	check("deals_skips_same_team", dealsSrc:find("myTeam ~= nil and myTeam == theirTeam", 1, true) ~= nil)
	local qdSrc = readFile("tools/civ6_control/rivals/QuickDeals.lua")
	check("qd_clears_drafts_for_unmanaged_view", qdSrc:find("clearOurDrafts(pid, managedOther and other or nil)", 1, true) ~= nil)
	check("qd_checks_current_turn_on_request", qdSrc:find("was.turn ~= Game.GetCurrentGameTurn()", 1, true) ~= nil)
	check("qd_nil_guards_restore_offer", qdSrc:find("local restored = restore(job)", 1, true) ~= nil)
end

-- 6. Observe.lua: flat-map border ring-2 diagonals.
do
	local obsSrc = readFile("tools/civ6_control/rivals/Observe.lua")
	check("observe_flat_border_diag", obsSrc:find("local fx, fy = adjacent(x, y, (dir+1)%6)", 1, true) ~= nil)
end

-- 7. Governors.lua: 0 city-states skips Amani + YAGM fallback pass.
do
	local govSrc = readFile("tools/civ6_control/rivals/Governors.lua")
	check("gov_skips_amani_when_no_cs", govSrc:find("hasCityStates or step.gov ~= \"GOVERNOR_THE_AMBASSADOR\"", 1, true) ~= nil)
	check("gov_yagm_fallback_loop", govSrc:find("for promoType in pairs(allowed)", 1, true) ~= nil)
end

print("r3_workshop_compat_test: " .. passed .. " checks passed")
