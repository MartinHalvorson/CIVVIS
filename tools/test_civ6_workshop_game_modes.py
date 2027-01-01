#!/usr/bin/env python3
"""Lua 5.1 optional game-mode compatibility tests for `"CIVVIS AI fix"` (`Crew.lua` & `Settle.lua`).

Covers:
1. Zombie Defense (`GAMEMODE_TOWERDEFENSE`), Secret Societies (`GAMEMODE_SECRETSOCIETIES`),
   and Heroes & Legends (`GAMEMODE_HEROES`) dynamic-strength combatants (`kind.Combat == 0`,
   `unit:GetCombat() > 0` / `FORMATION_CLASS_LAND_COMBAT`) in `Crew.lua` (`enemyNear`,
   `peril`/`look`, `holds`) and `Settle.lua` (`dangerous`, `freeSoldiers`), ensuring
   non-combat support Heroes (`UNIT_HERO_HIMIKO`, `FORMATION_CLASS_SUPPORT`, `Combat == 0`)
   are not misclassified as military threats.
2. Monopolies and Corporations (`GAMEMODE_MONOPOLIES`) & Zombie Defense improvement filtering
   in `Crew.lua` (`offered`), ensuring Builders skip `IMPROVEMENT_INDUSTRY`,
   `IMPROVEMENT_CORPORATION`, `IMPROVEMENT_VAMPIRE_CASTLE` and the traps and towers of Zombie
   Defense (`IMPROVEMENT_ANCIENT_TRAP_DEFENSE` and the three like it).
3. Barbarian Clans (`GAMEMODE_BARBARIAN_CLANS`) & non-removable mode improvement rejection in
   `Settle.lua` (`canSettle`), preventing Settlers from targeting empty clan outposts
   (`IMPROVEMENT_BARBARIAN_CAMP`) or non-removable `IMPROVEMENT_CORPORATION` /
   `IMPROVEMENT_VAMPIRE_CASTLE` tiles where `IsValidFoundLocation` refuses founding.
"""

from __future__ import annotations

import os
from pathlib import Path
import shutil
import subprocess
import unittest

REPO = Path(__file__).resolve().parent.parent
RIVALS = REPO / "tools" / "civ6_control" / "rivals"


def _find_lua51() -> str | None:
    for candidate in (
        shutil.which("lua5.1"),
        str(REPO.parent / "civvis-civ6-lab" / "embed" / "bin" / "lua5.1"),
        shutil.which("lua"),
    ):
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


def _find_luac51() -> str | None:
    for candidate in (
        shutil.which("luac5.1"),
        str(REPO.parent / "civvis-civ6-lab" / "embed" / "bin" / "luac5.1"),
    ):
        if candidate and os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate
    return None


LUA_HARNESS = r"""
local repo = arg[1]
local crew_src = assert(io.open(repo .. "/tools/civ6_control/rivals/Crew.lua")):read("*a")
local settle_src = assert(io.open(repo .. "/tools/civ6_control/rivals/Settle.lua")):read("*a")

local function constant(v) return function() return v end end
local function rows(key, list)
    local out = setmetatable({}, {__call = function()
        local i = 0
        return function() i = i + 1 return list[i] end
    end})
    for i, row in ipairs(list) do
        row.Index, row.Hash = i - 1, -13 * i
        out[i - 1], out[row[key]], out[row.Hash] = row, row, row
    end
    return out
end

GameInfo = {
    Units = rows("UnitType", {
        {UnitType = "UNIT_BUILDER", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND"},
        {UnitType = "UNIT_SETTLER", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND", FoundCity = true},
        {UnitType = "UNIT_WARRIOR", Combat = 20, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND"},
        {UnitType = "UNIT_ZOMBIE", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND"},
        {UnitType = "UNIT_VAMPIRE", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND"},
        {UnitType = "UNIT_HERO_HIMIKO", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_SUPPORT", Domain = "DOMAIN_LAND"},
    }),
    Improvements = rows("ImprovementType", {
        {ImprovementType = "IMPROVEMENT_FARM", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_MINE", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_LUMBER_MILL", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_PLANTATION", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_INDUSTRY", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_CORPORATION", Buildable = true, Removable = false},
        {ImprovementType = "IMPROVEMENT_ANCIENT_TRAP_DEFENSE", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_ANCIENT_TOWER_DEFENSE", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_MODERN_TRAP_DEFENSE", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_MODERN_TOWER_DEFENSE", Buildable = true, Removable = true},
        {ImprovementType = "IMPROVEMENT_VAMPIRE_CASTLE", Buildable = true, Removable = false},
        {ImprovementType = "IMPROVEMENT_BARBARIAN_CAMP", Buildable = false, Removable = true},
    }),
    Improvements_MODE = rows("ImprovementType", {
        {ImprovementType = "IMPROVEMENT_INDUSTRY", Industry = true, Corporation = false},
        {ImprovementType = "IMPROVEMENT_CORPORATION", Industry = false, Corporation = true},
    }),
    Improvement_ValidBuildUnits = rows("Row", {
        {Row = 1, ImprovementType = "IMPROVEMENT_FARM", UnitType = "UNIT_BUILDER"},
        {Row = 2, ImprovementType = "IMPROVEMENT_PLANTATION", UnitType = "UNIT_BUILDER"},
        {Row = 3, ImprovementType = "IMPROVEMENT_INDUSTRY", UnitType = "UNIT_BUILDER"},
        {Row = 4, ImprovementType = "IMPROVEMENT_ANCIENT_TRAP_DEFENSE", UnitType = "UNIT_BUILDER"},
    }),
    Improvement_ValidTerrains = rows("Row", {
        {Row = 1, ImprovementType = "IMPROVEMENT_FARM", TerrainType = "TERRAIN_PLAINS"},
    }),
    Improvement_ValidFeatures = rows("Row", {}),
    Improvement_ValidResources = rows("Row", {
        {Row = 1, ImprovementType = "IMPROVEMENT_PLANTATION", ResourceType = "RESOURCE_SILK", MustRemoveFeature = false},
        {Row = 2, ImprovementType = "IMPROVEMENT_INDUSTRY", ResourceType = "RESOURCE_SILK", MustRemoveFeature = false},
    }),
    Resources = rows("ResourceType", {
        {ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY"},
    }),
    Terrains = rows("TerrainType", {
        {TerrainType = "TERRAIN_PLAINS"},
        {TerrainType = "TERRAIN_DESERT"},
    }),
    Features = rows("FeatureType", {}),
    Technologies = rows("TechnologyType", {
        {TechnologyType = "TECH_SHIPBUILDING"},
    }),
    Civics = {},
    Yields = rows("YieldType", {
        {YieldType = "YIELD_FOOD"},
        {YieldType = "YIELD_PRODUCTION"},
        {YieldType = "YIELD_GOLD"},
        {YieldType = "YIELD_SCIENCE"},
        {YieldType = "YIELD_CULTURE"},
    }),
}

UnitOperationTypes = {BUILD_IMPROVEMENT = 1, PARAM_X = 2, PARAM_Y = 3, PARAM_IMPROVEMENT_TYPE = 4}
UnitOperationResults = {IMPROVEMENTS = "imps", BEST_IMPROVEMENT = "best"}
MapLayers = {ANY = 0}
Game = {GetCurrentGameTurn = constant(40)}
GameConfiguration = {GetRuleSet = constant("RULESET_EXPANSION_2"), GetStartTurn = constant(1)}

local plots = {}
local unit_at = {}
local current_offers = {}
local current_best = -1
local turn_behind = true

for idx = 1, 20 do
    local p = {
        idx = idx, x = idx, y = 0, owner = 1, water = false, impassable = false,
        district = -1, improvement = -1, resource = -1, terrain = 0, feature = -1,
        worker = 1, city = false, fresh = true, coastal = false, area = 1,
    }
    p.GetIndex = function() return p.idx end
    p.GetX = function() return p.x end
    p.GetY = function() return p.y end
    p.GetOwner = function() return p.owner end
    p.IsWater = function() return p.water end
    p.IsImpassable = function() return p.impassable end
    p.GetDistrictType = function() return p.district end
    p.GetImprovementType = function() return p.improvement end
    p.GetResourceType = function() return p.resource end
    p.GetTerrainType = function() return p.terrain end
    p.GetFeatureType = function() return p.feature end
    p.GetWorkerCount = function() return p.worker end
    p.IsCity = function() return p.city end
    p.IsFreshWater = function() return p.fresh end
    p.IsCoastalLand = function() return p.coastal end
    p.GetAreaID = function() return p.area end
    p.GetYield = function(_, y) return y == 0 and 2 or y == 1 and 2 or 0 end
    plots[idx] = p
end

Map = {
    GetPlot = function(x, y) return y == 0 and plots[x] or nil end,
    GetPlotByIndex = function(i) return plots[i] end,
    GetPlotDistance = function(x1, y1, x2, y2) return math.abs(x1 - x2) + math.abs(y1 - y2) end,
    GetPlotXYWithRangeCheck = function(x, y, dx, dy, r)
        if dy ~= 0 or math.abs(dx) > r then return nil end
        return plots[x + dx]
    end,
    GetAdjacentPlot = function(x, y, dir)
        if dir == 0 then return plots[x + 1] elseif dir == 3 then return plots[x - 1] end
        return nil
    end,
    GetCityPlots = constant({GetPurchasedPlots = constant({})}),
}

Units = {
    GetUnitsInPlotLayerID = function(x, y) return y == 0 and (unit_at[x] or {}) or {} end,
}

local player_units = {[1] = {}, [2] = {}, [63] = {}}
local at_war = {[2] = true}

local function make_player(id, barb)
    return {
        GetID = constant(id),
        IsBarbarian = constant(barb or false),
        IsMajor = constant(not barb),
        IsHuman = constant(false),
        GetTechs = constant({HasTech = constant(true)}),
        GetCulture = constant({HasCivic = constant(true)}),
        GetResources = constant({IsResourceVisible = constant(true), GetResourceAmount = constant(0)}),
        GetDiplomacy = constant({
            IsAtWarWith = function(_, other) return at_war[other] == true end,
            CanDeclareWarOn = constant(false),
        }),
        GetUnits = constant({Members = function()
            local i, list = 0, player_units[id] or {}
            return function()
                i = i + 1
                if list[i] then return i, list[i] end
            end
        end}),
        GetCities = constant({
            GetCount = constant(1),
            Members = function()
                local done = false
                return function()
                    if done or id ~= 1 then return nil end
                    done = true
                    return 1, {GetX = constant(1), GetY = constant(0), GetPopulation = constant(5)}
                end
            end,
        }),
    }
end

Players = {[1] = make_player(1, false), [2] = make_player(2, false), [63] = make_player(63, true)}
PlayerManager = {GetAlive = constant({Players[1], Players[2]})}
PlayersVisibility = {
    [1] = {IsVisible = constant(true), IsUnitVisible = constant(true), IsRevealed = constant(true)},
}

local reach_map = {}
UnitManager = {
    GetReachableMovement = function(u) return reach_map[u:GetID()] or {u:GetX()} end,
    GetMoveToPathEx = function(u, goal)
        local step = goal > u:GetX() and (u:GetX() + 1) or (u:GetX() - 1)
        return {plots = {u:GetX(), goal}, turns = {1, math.max(1, math.abs(goal - u:GetX()))}}
    end,
    CanStartOperation = function(_, _, _, ask, results)
        if results then
            return true, {[UnitOperationResults.IMPROVEMENTS] = current_offers, [UnitOperationResults.BEST_IMPROVEMENT] = current_best}
        end
        return ask[UnitOperationTypes.PARAM_IMPROVEMENT_TYPE] ~= nil
    end,
}

function eligible() return true end
function behind() return turn_behind end
function civvisSeat() return false end
function read(obj, method, fallback, a)
    if obj and obj[method] then return obj[method](obj, a) end
    return fallback
end

local function make_unit(uid, owner, utype, x, dyn_combat, dmg)
    return {
        GetID = constant(uid),
        GetOwner = constant(owner),
        GetType = constant(GameInfo.Units[utype].Index),
        GetX = constant(x),
        GetY = constant(0),
        GetCombat = constant(dyn_combat or 0),
        GetRangedCombat = constant(0),
        GetDamage = constant(dmg or 0),
    }
end

local chunk = assert(loadstring(
    crew_src .. "\n" .. settle_src ..
    "\nreturn {crewOrders = crewOrders, settleOrders = settleOrders, openPlaces = openPlaces, peril = peril, holds = holds, enemyNear = enemyNear}"
))()

-- 1. Zombie Defense (`UNIT_ZOMBIE`: static Combat == 0, dynamic GetCombat() == 24)
--    triggers Builder flee (`peril >= 0.12`) and `enemyNear`, whereas support Hero Himiko (`FORMATION_CLASS_SUPPORT`, 0 combat) does not!
local builder = make_unit(101, 1, "UNIT_BUILDER", 5, 0, 0)
local zombie = make_unit(201, 63, "UNIT_ZOMBIE", 6, 24, 0)
player_units[1] = {builder}
unit_at = {[5] = {builder}, [6] = {zombie}}
reach_map[101] = {4, 5}
assert(chunk.enemyNear(Players[1], plots[5]) == true, "Zombie must trigger enemyNear")
local z_peril = chunk.peril(Players[1], plots[5], false, false)
assert(z_peril >= 0.50, "adjacent Zombie must register >= 0.50 peril, got " .. tostring(z_peril))
local z_orders = chunk.crewOrders(1, {[101] = true}, {})
assert(#z_orders == 1 and z_orders[1].steps and z_orders[1].steps[1] == 4 and not z_orders[1].build,
    "Builder adjacent to Zombie must flee to tile 4 instead of standing to build")

-- Non-combat support Hero Himiko (enemy at war, Combat == 0, FORMATION_CLASS_SUPPORT) is NOT a military capture threat.
Game = {GetCurrentGameTurn = constant(45)}
local himiko = make_unit(202, 2, "UNIT_HERO_HIMIKO", 6, 0, 0)
unit_at = {[5] = {builder}, [6] = {himiko}}
assert(chunk.enemyNear(Players[1], plots[5]) == false, "Support Hero Himiko has 0 combat and cannot capture")
assert(chunk.peril(Players[1], plots[5], false, false) == 0, "Support Hero Himiko must register 0 peril")

-- Friendly Vampire (`UNIT_VAMPIRE`: static Combat == 0, dynamic GetCombat() == 36) counts as `holds` escort!
local friendly_vamp = make_unit(102, 1, "UNIT_VAMPIRE", 5, 36, 0)
unit_at = {[5] = {builder, friendly_vamp}}
assert(chunk.holds(Players[1], plots[5]) == true, "Fit friendly Vampire must hold tile as escort")

-- 2. Monopolies (`IMPROVEMENT_INDUSTRY`) & Zombie Defense traps and towers skipped in `offered`!
Game = {GetCurrentGameTurn = constant(50)}
unit_at = {[5] = {builder}}
plots[5].worker = 1
-- The unit panel offers only traps and towers, and the game advises one. On desert nothing is left to build,
-- and on worked plains the Builder makes a Farm.
for name, farm in pairs({TERRAIN_DESERT = false, TERRAIN_PLAINS = true}) do
    plots[5].terrain = GameInfo.Terrains[name].Index
    for _, age in ipairs({"ANCIENT", "MODERN"}) do
        local trap = GameInfo.Improvements["IMPROVEMENT_" .. age .. "_TRAP_DEFENSE"]
        local tower = GameInfo.Improvements["IMPROVEMENT_" .. age .. "_TOWER_DEFENSE"]
        for _, advised in ipairs({trap, tower}) do
            current_offers, current_best = {trap.Hash, tower.Hash}, advised.Index
            local orders = chunk.crewOrders(1, {[101] = true}, {})
            assert(#orders == (farm and 1 or 0), name .. ": " .. #orders .. " orders with " .. advised.ImprovementType)
            assert(not farm or orders[1].build == GameInfo.Improvements.IMPROVEMENT_FARM.Index,
                "Builder must make a Farm, not " .. advised.ImprovementType)
        end
    end
end

-- On a Silk luxury where UnitPanel lists IMPROVEMENT_INDUSTRY before IMPROVEMENT_PLANTATION, Builder picks Plantation!
plots[5].terrain = GameInfo.Terrains.TERRAIN_PLAINS.Index
plots[5].resource = GameInfo.Resources.RESOURCE_SILK.Index
current_offers = {GameInfo.Improvements.IMPROVEMENT_INDUSTRY.Hash, GameInfo.Improvements.IMPROVEMENT_PLANTATION.Hash}
current_best = GameInfo.Improvements.IMPROVEMENT_INDUSTRY.Index
local silk_orders = chunk.crewOrders(1, {[101] = true}, {})
assert(#silk_orders == 1 and silk_orders[1].build == GameInfo.Improvements.IMPROVEMENT_PLANTATION.Index,
    "Builder must skip IMPROVEMENT_INDUSTRY and build IMPROVEMENT_PLANTATION")
plots[5].resource = -1

-- 3. Barbarian Clans (`IMPROVEMENT_BARBARIAN_CAMP`) & non-removable improvements (`IMPROVEMENT_CORPORATION`,
--    `IMPROVEMENT_VAMPIRE_CASTLE`) are rejected by `Settle.lua` (`canSettle`), and enemy Vampires deter Settlers!
Game = {GetCurrentGameTurn = constant(60)}
for idx = 5, 15 do plots[idx].owner = -1 end
-- Put city at 1; tiles 1..4 are within distance 3 of city 1.
-- Mark tiles 5 (Barbarian Clan camp), 6 (Corporation), 7 (Vampire Castle), leaving tile 8 clean!
plots[5].improvement = GameInfo.Improvements.IMPROVEMENT_BARBARIAN_CAMP.Index
plots[6].improvement = GameInfo.Improvements.IMPROVEMENT_CORPORATION.Index
plots[7].improvement = GameInfo.Improvements.IMPROVEMENT_VAMPIRE_CASTLE.Index
plots[8].improvement = -1
for idx = 9, 20 do plots[idx].water = true end

local settler = make_unit(301, 1, "UNIT_SETTLER", 4, 0, 0)
local vamp_escort = make_unit(103, 1, "UNIT_VAMPIRE", 4, 36, 0)
player_units[1] = {settler, vamp_escort}
unit_at = {[4] = {settler, vamp_escort}}
reach_map[301] = {4, 5, 6, 7, 8}
reach_map[103] = {4, 5, 6, 7, 8}
local s_orders = chunk.settleOrders(1, {})
assert(#s_orders == 1 and s_orders[1].goal == 8,
    "Settler must skip Barbarian Clan camp (5), Corporation (6), and Vampire Castle (7) and pick clean tile 8, got "
    .. tostring(s_orders[1] and s_orders[1].goal))
assert(s_orders[1].guard == 103, "Friendly Vampire must be assigned as Settler escort")

-- Now put an enemy Vampire on tile 8 with no friendly escort (`turn_behind = false` -> `dangerous` path):
turn_behind = false
Game = {GetCurrentGameTurn = constant(75)}
local lone_settler = make_unit(302, 1, "UNIT_SETTLER", 4, 0, 0)
local enemy_vamp = make_unit(401, 2, "UNIT_VAMPIRE", 8, 40, 0)
player_units[1] = {lone_settler}
unit_at = {[4] = {lone_settler}, [8] = {enemy_vamp}}
reach_map[302] = {4, 5, 6, 7, 8}
local s_blocked = chunk.settleOrders(1, {})
assert(#s_blocked == 0, "Unescorted Settler must not target tile 8 guarded by an enemy Secret Societies Vampire")

print("ALL_GAME_MODE_LUA_TESTS_OK")
"""


class WorkshopGameModesLuaTests(unittest.TestCase):
    def test_crew_and_settle_lua51_syntax_clean(self) -> None:
        luac = _find_luac51()
        if not luac:
            self.skipTest("luac5.1 not installed")
        for name in ("Crew.lua", "Settle.lua"):
            completed = subprocess.run(
                [luac, "-p", str(RIVALS / name)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(completed.returncode, 0, f"{name}: {completed.stderr}")

    def test_zombies_vampires_heroes_monopolies_and_barbarian_clans_in_lua51(self) -> None:
        lua = _find_lua51()
        if not lua:
            self.skipTest("lua5.1 not installed")
        completed = subprocess.run(
            [lua, "-", str(REPO)],
            input=LUA_HARNESS,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(
            completed.returncode,
            0,
            f"Lua game-mode harness failed:\nSTDOUT:\n{completed.stdout}\nSTDERR:\n{completed.stderr}",
        )
        self.assertIn("ALL_GAME_MODE_LUA_TESTS_OK", completed.stdout)


if __name__ == "__main__":
    unittest.main()
