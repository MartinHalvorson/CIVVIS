-- A board asks Civ VI each question about a met civilization once.
--
-- The game puts a deal column together anew for every question and checks every
-- kind of war afresh. Each rival used to read the same resource column twice
-- and the war checks up to twice, for every civilization it had met, on every
-- look. This runs the exporter's own lines against a host that counts.
--
-- Run: lua5.1 tools/civ6_control/mod/rival_questions_once_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function() return stub() end })
CivvisControlConfig = { Play = false }
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local war = rawget(_G, "CivvisWarDeclarations")

local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local from = assert(source:find("local theirGoods = ", 1, true), "the column is read for the board")
local upto = assert(source:find("local completeLuxuryMenu;", from, true))
local record = source:sub(upto, assert(source:find("CivvisExportClock.mark(\"rivals\")", upto, true)))
local function field(name)
	return assert(record:match("\n\t\t\t\t" .. name .. " = (try%b())") or record:match("\n\t\t\t\t" .. name .. " = ([^\n]+),\n"),
		name .. " is missing from the record of a rival")
end
local lines = source:sub(from, upto - 1) .. "\nreturn { can_declare = " .. field("can_declare")
	.. ", war_declarations = " .. field("war_declarations") .. ", luxuries = theirLuxuries, strategics = "
	.. field("tradeable_strategics") .. " }"
local try = function(fn, fallback)
	local ok, value = pcall(fn)
	if ok then return value end
	return fallback
end

local kinds = 0
for _ in pairs(war.statements) do kinds = kinds + 1 end
DealDirection = { OUTGOING = 1 }
DealItemTypes = { RESOURCES = "resources", AGREEMENTS = "agreements" }
GameInfo = { Resources = {
	[1] = { ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY" },
	[2] = { ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC" },
	[3] = { ResourceType = "RESOURCE_WINE", ResourceClassType = "RESOURCECLASS_LUXURY" },
} }
Players = { [3] = { IsMajor = function() return true end } }

-- One look at one rival. `host` says what the game answers; the counts come back.
local function look(host)
	local asked = { wars = 0, goods = 0, other = 0 }
	local diplomacy = {
		HasMet = function() return true end,
		IsAtWarWith = function() return host.atWar == true end,
		IsDiplomaticActionValid = function(_, action)
			asked.wars = asked.wars + 1
			return host.wars[action]
		end,
	}
	DealManager = {
		GetWorkingDeal = function() return not host.noDeal and { GetItemCount = function() return 0 end } or nil end,
		GetPossibleDealItems = function(giver, taker, kind, deal)
			if kind ~= DealItemTypes.RESOURCES then asked.other = asked.other + 1; return {} end
			assert(giver == 3 and taker == 7 and deal ~= nil)
			asked.goods = asked.goods + 1
			if host.broken then error("API unavailable") end
			return host.goods
		end,
	}
	local player = {
		GetDiplomacy = function() return diplomacy end,
		GetResources = function() return { GetResourceAmount = function(_, kind) return kind == 3 and 1 or 0 end } end,
	}
	local chunk = assert(loadstring(lines))
	-- `CivvisK` is the agent's own table, so its functions come along.
	setfenv(chunk, setmetatable({ player = player, pid = 7, otherId = 3, diplomacy = diplomacy, try = try }, { __index = _G }))
	return chunk(), asked, player, diplomacy
end

local silk = { ForType = 1, MaxAmount = 2, IsValid = true }
local iron = { ForType = 2, MaxAmount = 20, IsValid = true }
local wine = { ForType = 3, MaxAmount = 1, IsValid = true }
local all = { silk, iron, wine }
local FORMAL, SURPRISE = "DIPLOACTION_DECLARE_FORMAL_WAR", "DIPLOACTION_DECLARE_SURPRISE_WAR"
local function every(answer)
	local out = {}
	for statement in pairs(war.statements) do out["DIPLOACTION_" .. statement] = answer end
	return out
end

-- Friends: no war is open, so the old read asked about every kind twice.
local seen, asked = look({ wars = every(false), goods = all })
assert(asked.wars == kinds, "every kind of war once, not " .. asked.wars .. " questions for " .. kinds .. " kinds")
assert(asked.goods == 1, "one look reads the column once, not " .. asked.goods .. " times")
assert(asked.other == 0, "and no other column: the border needs no question")
assert(seen.can_declare == false and #seen.war_declarations == kinds)
assert(#seen.luxuries == 1 and seen.luxuries[1] == "RESOURCE_SILK", "the luxury we lack")
assert(seen.strategics.RESOURCE_IRON == 20 and seen.strategics.RESOURCE_SILK == nil)

-- The answers are those of two separate questions, whatever the game says.
local hosts = {
	{ wars = { [SURPRISE] = true, [FORMAL] = false }, goods = all },
	{ wars = { [FORMAL] = false }, goods = { wine } },
	{ wars = every(true), goods = {} },
	{ wars = {}, goods = all, noDeal = true },
	{ wars = every(false), goods = all, atWar = true },
	{ wars = every(false), goods = nil },
	{ wars = every(false), goods = all, broken = true },
}
for index, host in ipairs(hosts) do
	local got, count, player, diplomacy = look(host)
	local name = "host " .. index
	assert(count.wars == kinds, name .. ": war questions " .. count.wars)
	assert(got.can_declare == war.canDeclareAny(diplomacy, 3), name .. ": may we declare")
	local lux = try(function() return CivvisTradeableLuxuries(player, 7, 3) end)
	local strat = try(function() return CivvisTradeableStrategics(player, 7, 3) end)
	assert(type(got.luxuries) == type(lux) and #(got.luxuries or {}) == #(lux or {}), name .. ": luxuries")
	assert(type(got.strategics) == type(strat), name .. ": strategics, known or not")
	assert((got.strategics or {}).RESOURCE_IRON == (strat or {}).RESOURCE_IRON, name .. ": Iron")
end
assert(look(hosts[1]).can_declare == true and look(hosts[2]).can_declare == nil)
assert(look(hosts[5]).strategics == nil, "no stock is known of a civilization we are at war with")

-- A rival's civics are not ours to read, and its border needs no question: the
-- mirror takes a rival without the key for one whose border is shut.
assert(not record:find("enforces_borders =", 1, true), "the border of a rival is not asked")
print("rival questions: every war check and the resource column once a look, same answers, no border question")
