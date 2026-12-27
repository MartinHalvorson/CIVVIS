-- The optional game modes a CIVVIS seat must know of: an Outpost of Barbarian
-- Clans is cleared by an order and not by walking onto it, and the zombies of
-- Zombie Defense grow stronger than their row says. Run with lua5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()

local DISPERSE = "UNITCOMMAND_TREAT_WITH_CLAN_DISPERSE"
local checks, failures = 0, 0
local function check(name, got, want)
    checks = checks + 1
    if got == want then print("ok " .. name) else
        failures = failures + 1
        print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
    end
end

-- What the host keeps: camps, units, and the two rules of the command
-- (`Unit_Commands_DisperseClan.cpp`: a soldier on a camp, with movement left).
local world, events, asked
local function reset(mode)
    world = { camps = { ["5,5"] = true }, units = {}, seat = 0, turn = 40, properties = {}, majors = 6 }
    events, asked = {}, {}
    world.commands = { UNITCOMMAND_CANCEL = { Hash = 11 } }
    if mode then world.commands[DISPERSE] = { Hash = 77 } end
end
local function soldier(id, x, y, moves, combat)
    local unit = { id = id, x = x, y = y, moves = moves, combat = combat or 20 }
    function unit:GetID() return self.id end
    function unit:GetX() return self.x end
    function unit:GetY() return self.y end
    function unit:GetMovesRemaining() return self.moves end
    world.units[#world.units + 1] = unit
    return unit
end

local env
env = setmetatable({
    cfg = {}, CivvisK = {}, CivvisSeat = {},
    try = function(fn, fallback)
        local ok, got = pcall(fn)
        if ok then return got end
        return fallback
    end,
    emit = function(kind, row) events[#events + 1] = { kind = kind, row = row } end,
    GameInfo = { UnitCommands = setmetatable({}, { __index = function(_, name) return world.commands[name] end }) },
    Game = {
        GetLocalPlayer = function() return world.seat end,
        GetCurrentGameTurn = function() return world.turn end,
        GetProperty = function(_, key) return world.properties[key] end,
    },
    PlayerManager = { GetWasEverAliveMajorsCount = function() return world.majors end },
    UnitManager = {
        GetUnit = function(_, id)
            for _, unit in ipairs(world.units) do
                if unit.id == id then return unit end
            end
        end,
        CanStartCommand = function(unit, hash, visible, results)
            asked[#asked + 1] = hash
            check("the strict question is asked", visible == false and results == true, true)
            return hash == 77 and unit.combat > 0 and unit.moves > 0
                and world.camps[unit.x .. "," .. unit.y] == true
        end,
        -- The host carries it out later: the camp is still there right after.
        RequestCommand = function(unit, hash)
            world.requests = world.requests or {}
            world.requests[#world.requests + 1] = { unit = unit, hash = hash }
        end,
    },
}, { __index = _G })
env.CivvisK.guard = function(fn) local ok, err = pcall(fn); if not ok then error(err) end end
local function load_piece(text)
    local chunk = assert(loadstring(text)); setfenv(chunk, env); return chunk()
end
env.cmdHash = load_piece(assert(source:match("(local function cmdHash%(name%)\n.-\nend)")) .. "\nreturn cmdHash")
env.commandUnit = load_piece(assert(source:match("(local function commandUnit%(unit, hash, loose%)\n.-\nend)"))
    .. "\nreturn commandUnit")
load_piece(assert(source:match("(CivvisK%.clans = .-\nfunction CivvisK%.disperseClan.-\nend)\n")))
load_piece(assert(source:match("(function CivvisK%.disperseOnArrival.-\nend)\n")))
load_piece(assert(source:match("(function CivvisK%.zombieGrowth.-\nend)\n")))
local K = env.CivvisK

-- A soldier walks onto an Outpost with movement left: the order goes out at once.
reset(true)
local scout = soldier(3, 5, 5, 1)
K.disperseOnArrival(0, 3)
check("the soldier that walked in clears the Outpost", #(world.requests or {}), 1)
check("with the mode's own command", world.requests[1].hash, 77)
check("the order is on record", events[1].kind .. " " .. events[1].row.unit .. " " .. events[1].row.x .. ","
    .. events[1].row.y .. " " .. events[1].row.turn, "clan_dispersed 3 5,5 40")
check("the next board counts the unit's turn as spent", K.clans.turn == 40 and K.clans.cleared[3], true)

-- It fought its way in: nothing left this turn, so the order waits for the next.
reset(true)
local swords = soldier(4, 5, 5, 0)
K.disperseOnArrival(0, 4)
check("a spent soldier is not asked in vain", #(world.requests or {}), 0)
swords.moves, world.turn = 2, 41
check("and clears the Outpost as its turn opens", K.disperseClan(swords, 41), true)
check("only this turn's orders count", K.clans.cleared[3], nil)

-- Everybody else is left alone: beside a camp, a civilian on one, another's unit.
reset(true)
check("a soldier beside the camp has nothing to clear", K.disperseClan(soldier(5, 5, 6, 2), 40), false)
check("nor has a Builder on it", K.disperseClan(soldier(6, 5, 5, 2, 0), 40), false)
soldier(7, 5, 5, 2)
K.disperseOnArrival(1, 7)
check("another player's unit gets no order of ours", #(world.requests or {}), 0)
K.disperseOnArrival(0, 99)
check("a unit that is gone raises nothing", #(world.requests or {}), 0)
env.cfg = { Play = false }
check("a seat that only watches gives no order", K.disperseClan(world.units[3], 40), false)
env.cfg = {}

-- Without the mode the command has no row, and the host is not asked at all.
reset(false)
soldier(8, 5, 5, 2)
K.disperseOnArrival(0, 8)
check("an ordinary game asks nothing", #asked, 0)
check("and gives no order", #(world.requests or {}), 0)

-- Where the calls stand. As a turn opens the stale walks are called off first,
-- and the board goes out last: it has to say that the unit's turn is spent.
local opening = assert(source:match("\nlocal function beginTurn%(player, pid, turn%)\n(.-)\nend\n"))
local cancel = assert(opening:find("CivvisBoard.cancelQueuedPaths(player, pid, turn)", 1, true))
local clear = assert(opening:find("CivvisK.disperseClan(unit, turn)", 1, true))
local tiles = assert(opening:find("exportTiles(player, pid, turn);", 1, true))
check("walks are called off, clans dispersed, then the board goes out", cancel < clear and clear < tiles, true)
local arrival = assert(source:match("\n\t\tUnitMoveComplete = function%(player, unitId%)\n(.-)\n\t\tend,"))
check("a unit that has arrived is asked before its next order",
    assert(arrival:find("CivvisK.disperseOnArrival(player, unitId)", 1, true))
        < assert(arrival:find("CivvisQueue.onUnitSettled(player, unitId)", 1, true)), true)
check("the board reads what was ordered", source:find(
    "if CivvisK.clans.turn == turn and CivvisK.clans.cleared[unitId] then unitMoves = 0; end", 1, true) ~= nil, true)

-- Zombies: half a point for each that fell, shared out among the civilizations.
reset(false)
check("no zombie has fallen", K.zombieGrowth("UNIT_MODE_ZOMBIE"), 0)
world.properties.GAME_NUMBER_OF_ZOMBIE_DEATHS = 47
check("forty-seven fell in a game of six", K.zombieGrowth("UNIT_MODE_ZOMBIE"), 3)
world.majors = 2
check("the same dead weigh more in a duel", K.zombieGrowth("UNIT_MODE_ZOMBIE"), 11)
check("a Warrior stays what its row says", K.zombieGrowth("UNIT_WARRIOR"), 0)
world.majors = 0
check("an unreadable roster adds nothing", K.zombieGrowth("UNIT_MODE_ZOMBIE"), 0)
env.PlayerManager.GetWasEverAliveMajorsCount = nil
check("nor does a missing call", K.zombieGrowth("UNIT_MODE_ZOMBIE"), 0)
local hostile = assert(source:match("\n\tlocal function addUnitsOf%(bid, isFree%)\n(.-)\n\tend\n"))
for _, field in ipairs({ "base = unitBaseType(name),", "class = unitClass(name),",
        "combat = row ~= nil and (row.Combat or 0) + CivvisK.zombieGrowth(name) or 0," }) do
    check("a hostile unit's row says " .. field, hostile:find(field, 1, true) ~= nil, true)
end

-- `YieldTypes` names its members without the prefix of the database, so the
-- old spelling read nil and every city site looked barren.
check("no yield is asked for by its database name", source:find("YieldTypes.YIELD_", 1, true), nil)

print(checks .. " checks, " .. failures .. " failures")
os.exit(failures == 0 and 0 or 1)
