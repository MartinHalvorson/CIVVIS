-- Stacked same-layer units refuse SKIP_TURN / FORTIFY / ALERT / SLEEP,
-- jamming ENDTURN_BLOCKING_UNITS and forcing Shift+Enter turns (e.g.
-- rhai5-ffa-20261227T211101Z-p1 turns 141..170 with 3 Great People stacked on
-- the capital). `parkReadyUnits` steps one stacked unit off onto a safe
-- adjacent tile in the same pass without touching unstacked units or walking
-- civilians into visible enemy capture reach.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local first = assert(source:find("local function parkReadyUnits(player,", 1, true));
local last = assert(source:find("-- --------------------------------------------------------- city production", first, true));

local UNITS = {
	[1] = { UnitType = "UNIT_GREAT_ARTIST", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 0, Combat = 0 },
	[2] = { UnitType = "UNIT_GREAT_MUSICIAN", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 0, Combat = 0 },
	[3] = { UnitType = "UNIT_GREAT_WRITER", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 0, Combat = 0 },
	[4] = { UnitType = "UNIT_SETTLER", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 0, Combat = 0 },
	[5] = { UnitType = "UNIT_MAN_AT_ARMS", FormationClass = "FORMATION_CLASS_LAND_COMBAT", ReligiousStrength = 0, Combat = 45 },
	[6] = { UnitType = "UNIT_KNIGHT", FormationClass = "FORMATION_CLASS_LAND_COMBAT", ReligiousStrength = 0, Combat = 50 },
	[7] = { UnitType = "UNIT_TRADER", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 0, Combat = 0 },
	[8] = { UnitType = "UNIT_MISSIONARY", FormationClass = "FORMATION_CLASS_CIVILIAN", ReligiousStrength = 100, Combat = 0 },
	[9] = { UnitType = "UNIT_SCOUT", FormationClass = "FORMATION_CLASS_LAND_COMBAT", ReligiousStrength = 0, Combat = 10 },
	[10] = { UnitType = "UNIT_GALLEY", FormationClass = "FORMATION_CLASS_NAVAL", ReligiousStrength = 0, Combat = 30 },
	[11] = { UnitType = "UNIT_BOMBER", FormationClass = "FORMATION_CLASS_AIR", ReligiousStrength = 0, Combat = 0 },
	UNIT_TRADER = { Index = 7 },
	UNIT_SPY = { Index = 99 },
};

local function makeUnit(spec)
	return {
		id = spec.id,
		utype = spec.utype,
		x = spec.x,
		y = spec.y,
		moves = spec.moves or 0,
		ready = spec.ready,
		parkable = spec.parkable,
		visible = spec.visible ~= false,
		GetID = function(self) return self.id; end,
		GetUnitType = function(self) return self.utype; end,
		GetX = function(self) return self.x; end,
		GetY = function(self) return self.y; end,
		GetMovesRemaining = function(self) return self.moves; end,
		GetCombat = function(self) return UNITS[self.utype].Combat or 0; end,
		IsReadyToMove = function(self) return self.ready ~= false; end,
	};
end

local function makePlot(x, y, opts)
	opts = opts or {};
	return {
		GetX = function() return x; end,
		GetY = function() return y; end,
		IsImpassable = function() return opts.impassable == true; end,
		IsWater = function() return opts.water == true; end,
		IsCity = function() return opts.city == true; end,
		GetOwner = function() return opts.owner ~= nil and opts.owner or 1; end,
	};
end

local function fixture(roster, queue, adjMap, enemySpecs, opts)
	opts = opts or {};
	local idleCalls, moves, events, attempts = {}, {}, {}, 0;
	local player = {
		GetID = function() return 1; end,
		IsTurnActive = function() return true; end,
		GetDiplomacy = function()
			return { IsAtWarWith = function(_, otherId) return otherId == 2; end };
		end,
		GetUnits = function()
			return {
				GetFirstReadyUnit = function()
					attempts = attempts + 1;
					return queue[attempts];
				end,
			};
		end,
	};
	local enemyUnits = {};
	for _, spec in ipairs(enemySpecs or {}) do
		enemyUnits[#enemyUnits + 1] = makeUnit(spec);
	end
	local enemyPlayer = {
		GetID = function() return opts.enemyId or 63; end,
		IsBarbarian = function() return (opts.enemyId or 63) == 63; end,
		IsFreeCities = function() return false; end,
	};
	local env = {
		cfg = { CivvisDecides = true },
		GameInfo = { Units = UNITS },
		CivvisQueue = {},
		Game = { GetCurrentGameTurn = function() return 150; end },
		OP = { UNITOPERATION_MOVE_TO = 101 },
		UnitOperationTypes = { PARAM_X = "X", PARAM_Y = "Y" },
		Players = { [1] = player, [opts.enemyId or 63] = enemyPlayer },
		PlayerManager = { GetAliveIDs = function()
			opts.scans = (opts.scans or 0) + 1;
			return { 1, opts.enemyId or 63 };
		end },
		PlayersVisibility = {
			[1] = {
				IsVisible = function(_, x, y)
					if opts.terrainVisible then return true; end
					for _, eu in ipairs(enemyUnits) do
						if eu.x == x and eu.y == y then return eu.visible; end
					end
					return true;
				end,
			},
		},
		CivvisUnitVisible = function(_, u) return u.visible == true; end,
		Map = {
			GetAdjacentPlot = function(ux, uy, dir)
				local byOrigin = adjMap[ux .. ":" .. uy];
				return byOrigin and byOrigin[dir + 1] or nil;
			end,
			GetPlotDistance = function(x1, y1, x2, y2)
				return math.max(math.abs(x1 - x2), math.abs(y1 - y2));
			end,
		},
		plotDistance = function(x1, y1, x2, y2)
			return math.max(math.abs(x1 - x2), math.abs(y1 - y2));
		end,
		unitTypeName = function(u) return UNITS[u.utype].UnitType; end,
		try = function(fn, fallback)
			local ok, v = pcall(fn);
			if ok and v ~= nil then return v; end
			return fallback;
		end,
		eachUnit = function(p, fn)
			local list = (p == player) and roster or enemyUnits;
			for _, u in ipairs(list) do fn(u); end
		end,
		eachCity = function() end,
		orderIdle = function(u)
			idleCalls[u.id] = (idleCalls[u.id] or 0) + 1;
			if u.parkable then return "UNITOPERATION_SKIP_TURN"; end
			return nil;
		end,
		operate = function(u, hash, params)
			assert(hash == 101, "expected MOVE_TO operation");
			if opts.refuseAt and opts.refuseAt[params.X .. ":" .. params.Y] then return false; end
			moves[#moves + 1] = { id = u.id, x = params.X, y = params.Y };
			return true;
		end,
		emit = function(k, v) events[#events + 1] = { kind = k, row = v }; end,
		ipairs = ipairs, type = type, tonumber = tonumber, pcall = pcall,
	};
	local chunk = assert(loadstring(source:sub(first, last - 1) .. "\nreturn parkReadyUnits"));
	setfenv(chunk, env);
	return function(mayDefer) return chunk()(player, mayDefer); end, idleCalls, moves, events;
end

-- 1. Three Great People stacked on the capital (rhai5-ffa-20261227T211101Z-p1 T150):
-- two step onto two distinct safe adjacent owned tiles; the third stays on the capital.
-- Async GetFirstReadyUnit still returns the first unit, which defers cleanly instead of
-- firing a fallback sweep over already-settled units.
local ga = makeUnit({ id = 10, utype = 1, x = 15, y = 11, moves = 4, parkable = false });
local gm = makeUnit({ id = 11, utype = 2, x = 15, y = 11, moves = 4, parkable = false });
local gw = makeUnit({ id = 12, utype = 3, x = 15, y = 11, moves = 4, parkable = false });
local settled = makeUnit({ id = 99, utype = 5, x = 10, y = 10, moves = 0, ready = false, parkable = false });
local adj = {
	["15:11"] = {
		makePlot(15, 12, { owner = 1 }),
		makePlot(16, 11, { owner = 1 }),
		makePlot(14, 11, { water = true, owner = 1 }),
		makePlot(14, 12, { owner = 2 }), -- foreign border: forbidden
	},
};
local park, idleCalls, moves, events = fixture({ ga, gm, gw, settled }, { ga, ga, ga, ga }, adj);
local parked, defer = park(true);
assert(parked == 2, "two of three stacked Great People unstacked, got " .. tostring(parked));
assert(defer == true, "submitted unstack move suppresses fallback storm on settled units");
assert(#moves == 2, "expected 2 distinct unstack moves");
assert(moves[1].id == 10 and moves[2].id == 11, "third Great Person stays on the capital");
assert(moves[1].x .. ":" .. moves[1].y ~= moves[2].x .. ":" .. moves[2].y,
	"unstacked Great People must pick distinct adjacent plots");
assert(idleCalls[99] == nil, "settled unit must not be probed by fallback");

-- 2. Two combat units stacked on a city center: one steps off; mixed combat + civilian does NOT move.
local maa = makeUnit({ id = 20, utype = 5, x = 15, y = 11, moves = 2, parkable = false });
local knt = makeUnit({ id = 21, utype = 6, x = 15, y = 11, moves = 5, parkable = false });
park, idleCalls, moves, events = fixture({ maa, knt }, { maa }, adj);
parked = park(false);
assert(parked == 1 and #moves == 1 and moves[1].id == 20, "one stacked combat unit steps off");

-- Mixed-layer stack (combat + civilian + religious + trader) is legal in Civ VI: never unstack!
local soloCombat = makeUnit({ id = 30, utype = 5, x = 15, y = 11, moves = 2, parkable = false });
local soloArtist = makeUnit({ id = 31, utype = 1, x = 15, y = 11, moves = 4, parkable = false });
local soloRelig = makeUnit({ id = 32, utype = 8, x = 15, y = 11, moves = 4, parkable = false });
local soloTrader = makeUnit({ id = 33, utype = 7, x = 15, y = 11, moves = 2, parkable = false });
park, idleCalls, moves = fixture({ soloCombat, soloArtist, soloRelig, soloTrader }, { soloArtist }, adj);
parked = park(false);
assert(parked == 0 and #moves == 0, "legal mixed-layer stack must never be moved");

-- 3. Civilian safety: never step a stacked civilian into barbarian capture reach (<= 3 tiles),
-- and when a Settler shares a plot with a movable Great Artist, move the Great Artist instead.
local settler = makeUnit({ id = 40, utype = 4, x = 15, y = 11, moves = 2, parkable = false });
local artist = makeUnit({ id = 41, utype = 1, x = 15, y = 11, moves = 4, parkable = false });
local barb = { id = 900, utype = 9, x = 17, y = 12, moves = 3, visible = true }; -- dist 2 to (15,12) and (16,11)
local adjDanger = {
	["15:11"] = {
		makePlot(15, 12, { owner = 1 }), -- dist 2 to barb (unsafe!)
		makePlot(16, 11, { owner = 1 }), -- dist 1 to barb (unsafe!)
		makePlot(14, 10, { owner = 1 }), -- dist 3 to barb (unsafe for civilian!)
		makePlot(13, 10, { owner = 1 }), -- dist 4 to barb (safe!)
	},
};
park, idleCalls, moves = fixture({ settler, artist }, { settler }, adjDanger, { barb });
parked = park(false);
assert(parked == 1 and #moves == 1, "exactly one civilian unstacks");
assert(moves[1].id == 41, "Great Artist steps off instead of the Settler");
assert(moves[1].x == 13 and moves[1].y == 10, "civilian picks only the plot outside barbarian reach");

-- If every adjacent plot is within barbarian capture reach, do not walk the civilian into danger.
local allUnsafe = {
	["15:11"] = {
		makePlot(15, 12, { owner = 1 }),
		makePlot(16, 11, { owner = 1 }),
	},
};
park, idleCalls, moves = fixture({ settler, artist }, { artist }, allUnsafe, { barb });
parked = park(false);
assert(parked == 0 and #moves == 0, "civilian stays put when every adjacent tile is threatened");

-- Visible terrain alone says nothing about a concealed unit on it.
local hidden = { id = 901, utype = 9, x = 17, y = 12, moves = 3, visible = false };
local terrain = { terrainVisible = true };
park, idleCalls, moves = fixture({ settler, artist }, { artist }, allUnsafe, { hidden }, terrain);
parked = park(false);
assert(parked == 1 and #moves == 1 and moves[1].id == 41,
	"a unit the seat cannot detect must not change the safe exits");
assert(terrain.scans == 1, "all exits in one pass share one threat observation");

-- A refused hold may have nothing to do with stacking. Avoid a scan of
-- every hostile army on legal stacks and when there is no usable exit.
local mixed = {};
park = fixture({ soloCombat, soloArtist, soloRelig }, { soloArtist }, adj, { barb }, mixed);
assert(park(false) == 0 and mixed.scans == nil, "legal stack never inspects rivals");
local sealed = {};
park = fixture({ settler, artist }, { artist }, {}, { barb }, sealed);
assert(park(false) == 0 and sealed.scans == nil, "no exit requires no threat scan");

-- 4. Naval stack unstacks onto water only; air units never unstack via MOVE_TO.
local g1 = makeUnit({ id = 50, utype = 10, x = 20, y = 5, moves = 3, parkable = false });
local g2 = makeUnit({ id = 51, utype = 10, x = 20, y = 5, moves = 3, parkable = false });
local adjSea = {
	["20:5"] = {
		makePlot(21, 5, { water = false, owner = 1 }),
		makePlot(19, 5, { water = true, owner = -1 }),
	},
};
park, idleCalls, moves = fixture({ g1, g2 }, { g1 }, adjSea);
parked = park(false);
assert(parked == 1 and #moves == 1 and moves[1].x == 19 and moves[1].y == 5,
	"stacked naval unit moves onto water, not land");

local b1 = makeUnit({ id = 60, utype = 11, x = 15, y = 11, moves = 10, parkable = false });
local b2 = makeUnit({ id = 61, utype = 11, x = 15, y = 11, moves = 10, parkable = false });
park, idleCalls, moves = fixture({ b1, b2 }, { b1 }, adj);
parked = park(false);
assert(parked == 0 and #moves == 0, "air units never unstack via MOVE_TO");

print("stacked_unit_parking_test: ok");
