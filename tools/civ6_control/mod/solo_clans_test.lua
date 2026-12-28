-- Run the actual gameplay callback at the beginning of a barbarian turn.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local events = setmetatable({}, {__index=function(t, name)
	local event = {Add = function(callback) t[name] = callback end}
	t[name] = event
	return event
end})
local X, units, held = {}, {}, {}
local mode = {UNITCOMMAND_TREAT_WITH_CLAN_DISPERSE = {}}
local camp, tribe, index, multi = 42, 1, 7, false
local tribes = {GetTribeIndexAtLocation = function(_, x, y) assert(x==4 and y==9); return index end,
	GetTribeType = function(_, i) assert(i==7); return tribe end}
local function unit(kind, x, moves)
	return {GetType=function() return kind end, GetX=function() return x end, GetY=function() return 9 end,
		GetMovesRemaining=function() return moves end}
end
units = {unit(1,4,2), unit(1,5,2), unit(2,4,3), unit(3,4,2), unit(1,4,0)}
local function player(barb)
	return {IsBarbarian=function() return barb end, IsHuman=function() return false end,
		IsMajor=function() return false end, GetUnits=function() return {Members=function() return ipairs(units) end} end}
end
local env = setmetatable({
	ExposedMembers=X, GameEvents=events, Players={[63]=player(true), [62]=player(false)},
	GameConfiguration={IsAnyMultiplayer=function() return multi end},
	Game={GetBarbarianManager=function() return tribes end},
	GameInfo={UnitCommands=mode, Improvements={IMPROVEMENT_BARBARIAN_CAMP={Index=42}},
		Units={{UnitType="UNIT_SPEARMAN",PromotionClass="PROMOTION_CLASS_ANTI_CAVALRY"},{PromotionClass="PROMOTION_CLASS_RECON"},
			{PromotionClass="PROMOTION_CLASS_MELEE"}},
		BarbarianTribes={{DefenderTag="CLASS_ANTI_CAVALRY"},{DefenderTag="CLASS_MELEE"}}},
	Map={GetPlot=function(x) return {GetImprovementType=function() return x==4 and camp or -1 end} end},
	UnitManager={FinishMoves=function(u) held[#held+1]=u end}
}, {__index=_G})
setfenv(assert(loadfile((arg[1] or here).."/CivvisSolo.lua")),env)()
local function check(expected, id)
	held = {}
	events.PlayerTurnStartComplete(id or 63)
	assert(#held==expected and (expected==0 or held[1]==units[1]), "unexpected clan unit stopped")
end
check(0)
X.CivvisSoloSeats={}; check(0)
X.CivvisSoloSeats={[1]=true}; check(1)
check(0,62)
multi=true; check(0); multi=false
tribe=2; check(0); tribe=1
index=-1; check(0); index=7
camp=-1; check(0); camp=42
env.GameInfo.UnitCommands={}; check(0); env.GameInfo.UnitCommands=mode
-- The Mac gameplay context can see the camp without UI tribe queries.
tribes={}; check(1)
tribes=nil; check(1)
env.Game.GetBarbarianManager=nil; check(1)
camp=-1; check(0); camp=42
env.GameInfo.Units[1].UnitType="UNIT_PIKE_AND_SHOT"; check(0)
print("Clan defender, raid, scout, conversion, mode and seat checks passed")
