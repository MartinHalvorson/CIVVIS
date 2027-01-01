-- Optional game modes tactical execution: Barbarian Clans diplomatic operations,
-- Secret Societies units (Vampire Castles, Cultist Spread Dissent), Zombie Defense
-- (conversion projects + traps/barricades), Apocalypse (Soothsayer disaster &
-- Appease the Gods sacrifice), and Dramatic Ages Golden Age policy fallback.
-- Run with lua5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()

local checks, failures = 0, 0
local function check(name, got, want)
    checks = checks + 1
    if got == want then print("ok " .. name) else
        failures = failures + 1
        print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
    end
end

local PID = 2
local world, events

local function hexDist(x1, y1, x2, y2)
    return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
end

local function makePlot(idx, x, y, opts)
    opts = opts or {}
    return {
        index = idx, x = x, y = y,
        GetIndex = function() return idx end,
        GetX = function() return x end,
        GetY = function() return y end,
        GetOwner = function() return opts.owner ~= nil and opts.owner or -1 end,
        GetImprovementType = function() return opts.imp ~= nil and opts.imp or -1 end,
        GetDistrictType = function() return opts.dist ~= nil and opts.dist or -1 end,
        IsWater = function() return opts.water == true end,
        IsImpassable = function() return opts.impassable == true end,
        GetYield = function(_, yType) return (opts.yields and opts.yields[yType]) or 0 end,
    }
end

local function makeUnit(spec)
    return {
        id = spec.id, kind = spec.kind, owner = spec.owner or PID,
        x = spec.x, y = spec.y, moves = spec.moves or 2,
        combat = spec.combat or 0, ranged = spec.ranged or 0,
        damage = spec.damage or 0, charges = spec.charges or 0,
        formation = spec.formation or 0, gp = spec.gp == true,
        GetID = function(self) return self.id end,
        GetOwner = function(self) return self.owner end,
        GetX = function(self) return self.x end,
        GetY = function(self) return self.y end,
        GetMovesRemaining = function(self) return self.moves end,
        GetCombat = function(self) return self.combat end,
        GetRangedCombat = function(self) return self.ranged end,
        GetDamage = function(self) return self.damage end,
        GetBuildCharges = function(self) return self.charges end,
        GetMilitaryFormation = function(self) return self.formation end,
        GetGreatPerson = function(self)
            return self.gp and { IsGreatPerson = function() return true end } or nil
        end,
    }
end

local function reset()
    world = {
        turn = 60, gold = 500, wars = {},
        plots = {}, byXY = {}, revealed = {}, visible = {},
        units = { [PID] = {}, [63] = {} },
        cities = {}, tribes = {},
        canPlayerOp = {}, playerOps = {},
        canOp = {}, ops = {}, canCmd = {}, cmds = {},
        opTargets = {}, cityOps = {},
        policies = {}, policySlots = {}, policyUnlocked = {},
        policyObsolete = {}, policyAvailable = {}, policyChanges = {},
        dramatic = false, clans = true,
    }
    events = {}
end

local function addPlot(x, y, opts)
    local idx = #world.plots
    local p = makePlot(idx, x, y, opts)
    world.plots[idx + 1] = p
    world.byXY[x .. "," .. y] = p
    if opts and opts.revealed ~= false then world.revealed[x .. "," .. y] = true end
    if opts and opts.visible ~= false then world.visible[x .. "," .. y] = true end
    return p
end

local function makeCity(spec)
    local queue = {
        GetCurrentProductionTypeHash = function() return spec.now or 0 end,
        GetTurnsLeft = function(_, kind)
            if kind ~= nil then return spec.projectTurns or 3 end
            return spec.turnsLeft or 5
        end,
        CanProduce = function(_, hash) return spec.canProduce and spec.canProduce[hash] == true end,
    }
    return {
        id = spec.id, x = spec.x, y = spec.y, damage = spec.damage or 0, walls = spec.walls or 100,
        GetID = function(self) return self.id end,
        GetX = function(self) return self.x end,
        GetY = function(self) return self.y end,
        -- Damage belongs to the City Center district. The city has no GetDamage.
        GetBuildQueue = function() return queue end,
    }
end

local env
local function makePlayer(pid)
    return {
        GetTreasury = function() return { GetGoldBalance = function() return world.gold end } end,
        GetDiplomacy = function()
            return { IsAtWarWith = function(_, other) return world.wars[other] == true end }
        end,
        GetCulture = function()
            return {
                GetNumPolicySlotsOpen = function()
                    local open = 0
                    for _, s in ipairs(world.policySlots) do
                        if (s.held or -1) < 0 then open = open + 1 end
                    end
                    return open
                end,
                GetNumPolicySlots = function() return #world.policySlots end,
                GetSlotPolicy = function(_, i) return (world.policySlots[i + 1] and world.policySlots[i + 1].held) or -1 end,
                GetSlotType = function(_, i) return world.policySlots[i + 1] and world.policySlots[i + 1].slotId end,
                IsPolicyUnlocked = function(_, hash) return world.policyUnlocked[hash] == true end,
                IsPolicyObsolete = function(_, hash) return world.policyObsolete[hash] == true end,
                RequestPolicyChanges = function(_, clearList, addList)
                    world.policyChanges[#world.policyChanges + 1] = { clear = clearList, add = addList }
                end,
            }
        end,
    }
end

local DIRS = { {1,0}, {1,-1}, {0,-1}, {-1,0}, {-1,1}, {0,1} }

local function buildEnv()
    local govSlots = {
        [0] = { GovernmentSlotType = "SLOT_MILITARY" },
        [1] = { GovernmentSlotType = "SLOT_ECONOMIC" },
        [2] = { GovernmentSlotType = "SLOT_WILDCARD" },
    }
    local policies = {
        { Index = 1, Hash = 101, PolicyType = "POLICY_DISCIPLINE", GovernmentSlotType = "SLOT_MILITARY" },
        { Index = 2, Hash = 102, PolicyType = "POLICY_URBAN_PLANNING", GovernmentSlotType = "SLOT_ECONOMIC" },
        { Index = 3, Hash = 103, PolicyType = "POLICY_ISOLATIONISM", GovernmentSlotType = "SLOT_WILDCARD" },
        { Index = 4, Hash = 104, PolicyType = "POLICY_FREE_ENQUIRY", GovernmentSlotType = "SLOT_WILDCARD" },
        { Index = 5, Hash = 105, PolicyType = "POLICY_TO_ARMS", GovernmentSlotType = "SLOT_WILDCARD" },
        { Index = 6, Hash = 106, PolicyType = "POLICY_WISH_YOU_WERE_HERE", GovernmentSlotType = "SLOT_WILDCARD" },
        { Index = 7, Hash = 107, PolicyType = "POLICY_SKY_AND_STARS", GovernmentSlotType = "SLOT_WILDCARD" },
    }
    local policyByKey = {}
    for _, r in ipairs(policies) do policyByKey[r.PolicyType] = r; policyByKey[r.Index] = r end
    local policyTable = setmetatable({}, {
        __index = function(_, k) return policyByKey[k] end,
        __call = function()
            local i = 0
            return function() i = i + 1; return policies[i] end
        end,
    })

    env = setmetatable({
        cfg = { Play = true, VictoryLane = "science" },
        CivvisK = {
            attempt = function(fn) return (pcall(fn)) end,
            guard = function(fn) return pcall(fn) end,
            heroName = function(kind) return kind:match("^UNIT_HERO_(.+)$") end,
            heroes = { next = {} },
        },
        CivvisPolicy = {
            waiting = nil,
            changeWindow = function() return true end,
            isAvailable = function(_, hash)
                if world.policyAvailable[hash] ~= nil then return world.policyAvailable[hash] end
                return true
            end,
        },
        CivvisClock = { now = function() return 10 end },
        OP = { UNITOPERATION_BUILD_IMPROVEMENT = 500 },
        try = function(fn, fallback)
            local ok, got = pcall(fn)
            if ok then return got end
            return fallback
        end,
        emit = function(kind, row) events[#events + 1] = { kind = kind, row = row } end,
        unitTypeName = function(u) return u.kind end,
        eachCity = function(_, fn) for _, c in ipairs(world.cities) do fn(c) end end,
        eachUnit = function(p, fn)
            local pid = p._pid or PID
            for _, u in ipairs(world.units[pid] or {}) do fn(u) end
        end,
        opHash = function(name)
            local map = {
                UNITOPERATION_BUILD_IMPROVEMENT = 500,
                UNITOPERATION_CAUSE_DISASTER = 501,
                UNITOPERATION_SOOTHSAYER_SACRIFICE = 502,
            }
            return map[name]
        end,
        cmdHash = function(name)
            if name == "UNITCOMMAND_SPREAD_DISSENT" then return 601 end
            if name == "UNITCOMMAND_TREAT_WITH_CLAN_DISPERSE" and world.clans then return 602 end
            return nil
        end,
        operate = function(unit, hash, params)
            local key = unit.id .. ":" .. hash
            if params and params.imp then key = key .. ":" .. params.imp end
            if world.canOp[key] == false or world.canOp[hash] == false then return false end
            world.ops[#world.ops + 1] = { unit = unit.id, hash = hash, params = params }
            return true
        end,
        commandUnit = function(unit, hash)
            if world.canCmd[unit.id .. ":" .. hash] == false or world.canCmd[hash] == false then return false end
            world.cmds[#world.cmds + 1] = { unit = unit.id, hash = hash }
            return true
        end,
        cityDefence = function(x, y)
            for _, c in ipairs(world.cities) do
                if c.x == x and c.y == y then return 30, c.damage, 200, 0, c.walls end
            end
        end,
        buildParams = function(row) return { project = row.Hash } end,
        YieldTypes = { FOOD = 0, PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5 },
        UnitOperationTypes = { PARAM_IMPROVEMENT_TYPE = "imp", PARAM_X = "x", PARAM_Y = "y" },
        UnitOperationResults = { PLOTS = "PLOTS" },
        CityOperationTypes = { BUILD = "BUILD" },
        PlayerOperations = {
            RANSOM_CLAN = "RANSOM_CLAN", INCITE_CLAN = "INCITE_CLAN",
            HIRE_CLAN = "HIRE_CLAN", BRIBE_CLAN = "BRIBE_CLAN",
            PARAM_PLOT_ONE = "plot", PARAM_OTHER_PLAYER = "other",
        },
        MapLayers = { ANY = 0 },
        GameConfiguration = {
            GetGameSpeedType = function() return 1 end,
            GetValue = function(k) if k == "GAMEMODE_DRAMATICAGES" then return world.dramatic end end,
        },
        GameInfo = {
            GameSpeeds = { [1] = { CostMultiplier = 100 } },
            Improvements = {
                IMPROVEMENT_BARBARIAN_CAMP = { Index = 1, Hash = 11 },
                IMPROVEMENT_VAMPIRE_CASTLE = { Index = 2, Hash = 12 },
                IMPROVEMENT_ANCIENT_TOWER_DEFENSE = { Index = 3, Hash = 13 },
                IMPROVEMENT_ANCIENT_TRAP_DEFENSE = { Index = 4, Hash = 14 },
                IMPROVEMENT_MODERN_TOWER_DEFENSE = { Index = 5, Hash = 15 },
                IMPROVEMENT_MODERN_TRAP_DEFENSE = { Index = 6, Hash = 16 },
            },
            Units = {
                UNIT_MODE_ZOMBIE = { Index = 1 },
                UNIT_SOOTHSAYER = { Index = 2 },
            },
            Projects = {
                PROJECT_CONVERT_ZOMBIES_SCIENCE = { Index = 1, Hash = 901, ProjectType = "PROJECT_CONVERT_ZOMBIES_SCIENCE" },
                PROJECT_CONVERT_ZOMBIES_RELIGIOUS = { Index = 2, Hash = 902, ProjectType = "PROJECT_CONVERT_ZOMBIES_RELIGIOUS" },
                [901] = { ProjectType = "PROJECT_CONVERT_ZOMBIES_SCIENCE" },
                [902] = { ProjectType = "PROJECT_CONVERT_ZOMBIES_RELIGIOUS" },
                [903] = { ProjectType = "PROJECT_CARNIVAL" },
            },
            Types = {
                PROJECT_CONVERT_ZOMBIES_SCIENCE = { Hash = 901 },
                PROJECT_CONVERT_ZOMBIES_RELIGIOUS = { Hash = 902 },
            },
            Policies = policyTable,
            GovernmentSlots = govSlots,
        },
        Map = {
            GetPlotCount = function() return #world.plots end,
            GetPlotByIndex = function(i) return world.plots[i + 1] end,
            GetPlot = function(x, y) return world.byXY[x .. "," .. y] end,
            GetPlotDistance = hexDist,
            GetAdjacentPlot = function(x, y, dir)
                local d = DIRS[dir + 1]
                return d and world.byXY[(x + d[1]) .. "," .. (y + d[2])] or nil
            end,
        },
        Units = {
            GetUnitsInPlotLayerID = function(x, y)
                local out = {}
                for _, list in pairs(world.units) do
                    for _, u in ipairs(list) do
                        if u.x == x and u.y == y then out[#out + 1] = u end
                    end
                end
                return out
            end,
        },
        UnitManager = {
            GetUnit = function(pid, uid)
                for _, u in ipairs(world.units[pid] or {}) do
                    if u.id == uid then return u end
                end
            end,
            GetOperationTargets = function(u, op) return world.opTargets[u.id .. ":" .. op] end,
        },
        CityManager = {
            RequestOperation = function(city, op, params)
                world.cityOps[#world.cityOps + 1] = { city = city.id, op = op, params = params }
            end,
        },
        PlayersVisibility = {
            [PID] = {
                IsRevealed = function(_, x, y) return world.revealed[x .. "," .. y] == true end,
                IsVisible = function(_, x, y) return world.visible[x .. "," .. y] == true end,
                IsUnitVisible = function() return true end,
            },
        },
        PlayerManager = {
            GetAliveMajorIDs = function() return { 0, 1, PID, 3 } end,
        },
        Players = setmetatable({}, {
            __index = function(_, id)
                local p = makePlayer(id)
                p._pid = id
                return p
            end,
        }),
        Game = {
            GetLocalPlayer = function() return PID end,
            GetCurrentGameTurn = function() return world.turn end,
            GetBarbarianManager = function()
                return {
                    GetTribeIndexAtLocation = function(_, x, y)
                        local t = world.tribes[x .. "," .. y]
                        return t and t.index or -1
                    end,
                    GetTribeInciteTargets = function(_, idx)
                        for _, t in pairs(world.tribes) do
                            if t.index == idx then return t.targets end
                        end
                    end,
                    GetTribeInciteSourcePlayer = function(_, idx)
                        for _, t in pairs(world.tribes) do
                            if t.index == idx then return t.lastSrc or -1 end
                        end
                        return -1
                    end,
                    GetTribeInciteTargetPlayer = function(_, idx)
                        for _, t in pairs(world.tribes) do
                            if t.index == idx then return t.lastTgt or -1 end
                        end
                        return -1
                    end,
                    GetTribeInciteCost = function(_, idx, _, target)
                        for _, t in pairs(world.tribes) do
                            if t.index == idx then return (t.costs and t.costs[target]) or 0 end
                        end
                        return 0
                    end,
                }
            end,
        },
        UI = {
            CanStartPlayerOperation = function(_, op, params)
                return world.canPlayerOp[op .. ":" .. tostring(params.plot)] == true
            end,
            RequestPlayerOperation = function(pid, op, params)
                world.playerOps[#world.playerOps + 1] = { pid = pid, op = op, params = params }
            end,
        },
    }, { __index = _G })

    local function load_piece(text)
        local chunk = assert(loadstring(text)); setfenv(chunk, env); return chunk()
    end
    load_piece(assert(source:match("(function CivvisK%.treatWithClans.-\nend)\n")))
    load_piece(assert(source:match("(function CivvisK%.leadSocietyUnit.-\nfunction CivvisK%.modeOnArrival.-\nend)\n")))
    load_piece(assert(source:match("(CivvisPolicy%.goldenOrder = function%(%).-\nend;)\n")))
    local fillSrc = assert(source:match("(local function fillPolicies%(player%).-\nend)\n"))
    load_piece(fillSrc .. "\nCivvisK._fillPolicies = fillPolicies\n")
end

buildEnv()
local K = env.CivvisK
local me = env.Players[PID]

-- 1. Barbarian Clans: Fog safety, Ransom priority, Incite at war, Hire, Bribe
reset()
world.cities = { makeCity({ id = 1, x = 5, y = 5 }) }
local fogCamp = addPlot(8, 5, { imp = 1, revealed = false })
world.tribes["8,5"] = { index = 0 }
world.canPlayerOp["RANSOM_CLAN:" .. fogCamp.index] = true
check("fogged clan outpost is ignored", K.treatWithClans(me, PID, 60), nil)

local camp = addPlot(9, 5, { imp = 1, revealed = true })
world.tribes["9,5"] = { index = 1, targets = { 1, 3 }, costs = { [1] = 100, [3] = 120 } }
world.canPlayerOp["RANSOM_CLAN:" .. camp.index] = true
world.canPlayerOp["HIRE_CLAN:" .. camp.index] = true
check("ransom takes top priority", K.treatWithClans(me, PID, 60), "ransom")
check("ransom sends plot index", world.playerOps[1].op .. ":" .. world.playerOps[1].params.plot, "RANSOM_CLAN:" .. camp.index)

world.canPlayerOp["RANSOM_CLAN:" .. camp.index] = false
world.canPlayerOp["INCITE_CLAN:" .. camp.index] = true
world.wars[3] = true
world.gold = 300
check("incite targets active war enemy", K.treatWithClans(me, PID, 61), "incite")
check("incite passes PARAM_OTHER_PLAYER", world.playerOps[2].params.other, 3)

world.tribes["9,5"].lastSrc, world.tribes["9,5"].lastTgt = PID, 3
world.gold = 220
check("already-incited enemy falls through to hire", K.treatWithClans(me, PID, 62), "hire")

world.canPlayerOp["HIRE_CLAN:" .. camp.index] = false
world.canPlayerOp["BRIBE_CLAN:" .. camp.index] = true
world.wars = {}
world.gold = 250
check("bribes nearby clan when undefended", K.treatWithClans(me, PID, 63), "bribe")

-- Without the mode the same camp is left alone, and nobody looks for camps.
world.clans = false
local looked, asked, sent = 0, 0, #world.playerOps
local plotAt, canStart = env.Map.GetPlotByIndex, env.UI.CanStartPlayerOperation
env.Map.GetPlotByIndex = function(...) looked = looked + 1; return plotAt(...) end
env.UI.CanStartPlayerOperation = function(...) asked = asked + 1; return canStart(...) end
check("no treaty in a game without the mode", K.treatWithClans(me, PID, 64), nil)
check("no walk over the map without the mode", looked, 0)
check("the host is not asked without the mode", asked, 0)
check("nothing is sent without the mode", #world.playerOps, sent)
world.clans = true
check("the same camp is treated with in the mode", K.treatWithClans(me, PID, 65), "bribe")
check("which walks over the map", looked > 0 and asked > 0, true)
env.Map.GetPlotByIndex, env.UI.CanStartPlayerOperation = plotAt, canStart

-- 2. Secret Societies units: Vampire Castle & Cultist Spread Dissent
reset()
addPlot(10, 10, { owner = PID })
for _, d in ipairs(DIRS) do
    addPlot(10 + d[1], 10 + d[2], { owner = PID, yields = { [0] = 2, [1] = 1 } }) -- 6 * 3 = 18 yields
end
local vamp = makeUnit({ id = 10, kind = "UNIT_VAMPIRE", x = 10, y = 10, combat = 45 })
local cult = makeUnit({ id = 11, kind = "UNIT_CULTIST", x = 12, y = 12 })
world.units[PID] = { vamp, cult }
check("vampire builds castle on 18-yield tile and cultist spreads dissent", K.leadSocietyUnits(me, PID, 70), 2)
check("vampire castle op sent with IMPROVEMENT_VAMPIRE_CASTLE hash", world.ops[1].params.imp, 12)
check("and with the plot, as Civ VI's panel sends it", world.ops[1].params.x .. "," .. world.ops[1].params.y, "10,10")
check("cultist dissent command sent", world.cmds[1].hash, 601)

-- Vampire refuses adjacent hostile combat unit
reset()
addPlot(10, 10, { owner = PID })
for _, d in ipairs(DIRS) do
    addPlot(10 + d[1], 10 + d[2], { owner = PID, yields = { [0] = 3 } })
end
world.units[PID] = { makeUnit({ id = 10, kind = "UNIT_VAMPIRE", x = 10, y = 10, combat = 45 }) }
world.units[63] = { makeUnit({ id = 99, kind = "UNIT_SWORDSMAN", owner = 63, x = 11, y = 10, combat = 36 }) }
check("vampire skips castle when adjacent to enemy combat unit", K.leadSocietyUnits(me, PID, 71), 0)

-- Vampire refuses barren tile (< 12 yields)
reset()
addPlot(10, 10, { owner = PID })
for _, d in ipairs(DIRS) do
    addPlot(10 + d[1], 10 + d[2], { owner = PID, yields = { [0] = 1 } }) -- 6 total < 12
end
world.units[PID] = { makeUnit({ id = 10, kind = "UNIT_VAMPIRE", x = 10, y = 10, combat = 45 }) }
check("vampire skips barren plot under 12 adjacent yields", K.leadSocietyUnits(me, PID, 72), 0)

-- 3. Zombie Defense: conversion projects + traps/barricades + fog safety
reset()
world.cities = { makeCity({ id = 1, x = 5, y = 5, canProduce = { [901] = true, [902] = true } }) }
addPlot(7, 5, { visible = false })
world.units[63] = { makeUnit({ id = 50, kind = "UNIT_MODE_ZOMBIE", owner = 63, x = 7, y = 5, combat = 30 }) }
check("fogged zombies trigger nothing", K.defendZombies(me, PID, 80), 0)

addPlot(6, 5, { visible = true })
addPlot(7, 6, { visible = true })
addPlot(7, 5, { visible = true })
addPlot(8, 5, { visible = true })
world.units[63] = {
    makeUnit({ id = 50, kind = "UNIT_MODE_ZOMBIE", owner = 63, x = 6, y = 5, combat = 30 }),
    makeUnit({ id = 51, kind = "UNIT_MODE_ZOMBIE", owner = 63, x = 7, y = 6, combat = 30 }),
}
local bld = makeUnit({ id = 20, kind = "UNIT_BUILDER", x = 7, y = 5, charges = 2 })
local eng = makeUnit({ id = 21, kind = "UNIT_MILITARY_ENGINEER", x = 8, y = 5, charges = 2 })
world.units[PID] = { bld, eng }
check("zombies trigger science project + builder barricade + engineer barricade", K.defendZombies(me, PID, 81), 3)
check("city picks science zombie conversion project first", world.cityOps[1].params.project, 901)
check("builder builds ancient barricade", world.ops[1].params.imp, 13)
check("engineer builds modern barricade", world.ops[2].params.imp, 15)
check("each on their own plot", world.ops[1].params.x .. "," .. world.ops[1].params.y .. " " .. world.ops[2].params.x .. "," .. world.ops[2].params.y, "7,5 8,5")

-- Fallback to religious project and traps when science/barricades unavailable
reset()
world.cities = { makeCity({ id = 1, x = 5, y = 5, damage = 20, canProduce = { [902] = true } }) }
addPlot(6, 5, { visible = true })
addPlot(7, 5, { visible = true })
world.units[63] = { makeUnit({ id = 50, kind = "UNIT_MODE_ZOMBIE", owner = 63, x = 6, y = 5, combat = 30 }) }
world.units[PID] = { makeUnit({ id = 20, kind = "UNIT_BUILDER", x = 7, y = 5, charges = 1 }) }
world.canOp["20:500:13"] = false
check("damaged city falls back to religious project and builder falls back to trap", K.defendZombies(me, PID, 82), 2)
check("religious project chosen", world.cityOps[1].params.project, 902)
check("ancient trap chosen", world.ops[1].params.imp, 14)

-- The project puts off what the city is at, so it is for a city that is soon done
-- with it. What was put off is kept: the planner's order waits behind the project
-- (`heldProject`), or the two would swap places every turn.
local function besieged(spec, single)
    reset()
    K.heroes.next = {}
    spec.id, spec.x, spec.y, spec.canProduce = 1, 5, 5, { [901] = true }
    world.cities = { makeCity(spec) }
    addPlot(6, 5, { visible = true })
    addPlot(6, 6, { visible = true })
    world.units[63] = {
        makeUnit({ id = 50, kind = "UNIT_MODE_ZOMBIE", owner = 63, x = 6, y = 5, combat = 30 }),
        makeUnit({ id = 51, kind = "UNIT_MODE_ZOMBIE", owner = 63, x = 6, y = 6, combat = 30 }),
    }
    if single then world.units[63][2] = nil end
    K.defendZombies(me, PID, 83)
    return #world.cityOps
end
check("one zombie leaves a healthy city's build alone", besieged({ now = 77 }, true), 0)
check("one point of garrison damage calls for conversion", besieged({ now = 77, damage = 1 }, true), 1)
check("a damaged city still needs walls", besieged({ now = 77, damage = 1, walls = 0 }, true), 0)
check("a build is put off for a short project", besieged({ now = 77, projectTurns = 5 }), 1)
check("and remembered", K.heroes.next[1], 77)
check("an idle city has nothing to come back to", besieged({ projectTurns = 5 }) .. tostring(K.heroes.next[1]), "1nil")
check("not for a long one", besieged({ now = 77, projectTurns = 6 }), 0)
check("nor for one that never ends", besieged({ now = 77, projectTurns = -1 }), 0)
check("not on the last turn of a build", besieged({ now = 77, turnsLeft = 1 }), 0)
check("a city without walls builds what the planner orders", besieged({ now = 77, walls = 0 }), 0)
env.GameInfo.GameSpeeds[1].CostMultiplier = 300
check("a longer game gives it more turns", besieged({ now = 77, projectTurns = 15 }), 1)
env.GameInfo.GameSpeeds[1].CostMultiplier = 100
check("both projects hold the planner's order", tostring(K.zombieProject(901)) .. " " .. tostring(K.zombieProject(902)),
    "PROJECT_CONVERT_ZOMBIES_SCIENCE PROJECT_CONVERT_ZOMBIES_RELIGIOUS")
check("no other project does", tostring(K.zombieProject(903)) .. tostring(K.zombieProject(0)) .. tostring(K.zombieProject(nil)), "nilnilnil")

-- 4. Apocalypse: Soothsayer disaster on war enemy only & Appease the Gods sacrifice
reset()
addPlot(4, 4, { owner = PID })
addPlot(5, 5, { owner = 3 })
local sooth = makeUnit({ id = 30, kind = "UNIT_SOOTHSAYER", x = 4, y = 4 })
world.units[PID] = { sooth }
check("soothsayer never causes disaster on own land", K.leadSoothsayer(me, PID, 90), 0)
sooth.x, sooth.y = 5, 5
check("soothsayer never causes disaster on peaceful rival", K.leadSoothsayer(me, PID, 91), 0)
world.wars[3] = true
check("soothsayer causes disaster on active war enemy", K.leadSoothsayer(me, PID, 92), 1)
check("disaster op hash sent", world.ops[1].hash, 501)

-- Appease the Gods sacrifice: spares Heroes/Settlers/Corps, sacrifices Scout
reset()
local volHero = addPlot(6, 6, { owner = PID })
local volScout = addPlot(6, 7, { owner = PID })
local sooth2 = makeUnit({ id = 31, kind = "UNIT_SOOTHSAYER", x = 5, y = 6 })
local hero = makeUnit({ id = 32, kind = "UNIT_HERO_ARTHUR", x = 6, y = 6, combat = 40 })
local settler = makeUnit({ id = 33, kind = "UNIT_SETTLER", x = 6, y = 6 })
local scout = makeUnit({ id = 34, kind = "UNIT_SCOUT", x = 6, y = 7, combat = 10 })
world.units[PID] = { sooth2, hero, settler, scout }
world.opTargets["31:502"] = { PLOTS = { volHero.index, volScout.index } }
check("soothsayer sacrifices cheap scout and spares hero/settler", K.leadSoothsayer(me, PID, 93), 1)
check("sacrifice targets scout plot", world.ops[1].hash .. ":" .. world.ops[1].params.x .. "," .. world.ops[1].params.y, "502:6,7")

-- 5. Dramatic Ages: Golden Age Wildcard priority & CivvisPolicy.isAvailable guard
reset()
world.dramatic = true
env.cfg.VictoryLane = "domination"
world.policySlots = {
    { slotId = 0, held = 1 }, -- military filled
    { slotId = 2, held = -1 }, -- wildcard open
}
world.policyUnlocked = { [101] = true, [103] = true, [104] = true, [105] = true }
world.policyAvailable = { [103] = false, [104] = true, [105] = true } -- Dark age unavailable, Golden age available
check("dramatic ages domination fills wildcard with To Arms", K._fillPolicies(me), "policies+1")
check("slotted POLICY_TO_ARMS hash 105", world.policyChanges[1].add[1], 105)

-- Non-dramatic mode still skips unavailable/banned cards
reset()
world.dramatic = false
world.policySlots = { { slotId = 2, held = -1 } }
world.policyUnlocked = { [103] = true, [104] = true }
world.policyAvailable = { [103] = false, [104] = true }
check("fillPolicies skips unavailable/banned policy card", K._fillPolicies(me), "policies+1")
check("slotted available hash 104", world.policyChanges[1].add[0], 104)

print(checks .. " checks, " .. failures .. " failures")
os.exit(failures == 0 and 0 or 1)
