-- Secret Societies: a society is a Governor without a city. The agent joins one
-- with the first free title and leads it on. Run with lua5.1.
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

-- The host: titles, what the seat has met, and what each phase waits for.
local NAMES = { "OWLS_OF_MINERVA", "HERMETIC_ORDER", "VOIDSINGERS", "SANGUINE_PACT" }
local ERA_OF_PHASE = { 0, 2, 4, 6 }
local world, events
local function reset(mode)
    world = { titles = 0, spent = 0, met = {}, joined = nil, phase = 0, era = 0, techs = {}, sent = {}, asked = 0,
        governors = { [0] = { Index = 0, Hash = 900 } }, promotions = {}, silent = false }
    events = {}
    world.governors.GOVERNOR_THE_EDUCATOR = world.governors[0]
    if not mode then return end
    for i, name in ipairs(NAMES) do
        world.governors["GOVERNOR_" .. name] = { Index = 10 + i, Hash = 1000 + i, name = name }
        for phase = 1, 4 do
            world.promotions["GOVERNOR_PROMOTION_" .. name .. "_" .. phase] =
                { Index = 100 * i + phase, Hash = 5000 + 100 * i + phase, name = name, phase = phase }
        end
    end
end
local function by(rows, field, value)
    for _, row in pairs(rows) do if row[field] == value then return row end end
end
local governors = {
    GetGovernorPoints = function() return world.titles end,
    GetGovernorPointsSpent = function() return world.spent end,
    CanAppoint = function()
        world.asked = world.asked + 1
        return world.titles > world.spent and not world.closed
    end,
    HasGovernor = function(_, hash) return world.joined ~= nil and by(world.governors, "Hash", hash).name == world.joined end,
    CanEverAppointGovernor = function(_, hash)
        world.asked = world.asked + 1
        local name = by(world.governors, "Hash", hash).name
        return world.joined == nil and world.met[name] == true
    end,
    CanEarnPromotion = function(_, governor, promotion)
        local row = by(world.promotions, "Hash", promotion)
        return by(world.governors, "Hash", governor).name == row.name and world.joined == row.name
            and row.phase == world.phase + 1 and world.era >= ERA_OF_PHASE[row.phase] and world.titles > world.spent
    end,
}
local player = {
    GetGovernors = function() return governors end,
    GetTechs = function() return { HasTech = function(_, index) return world.techs[index] == true end } end,
}
local env
env = setmetatable({
    cfg = {}, CivvisK = {},
    try = function(fn, fallback)
        local ok, got = pcall(fn)
        if ok then return got end
        return fallback
    end,
    emit = function(kind, row) events[#events + 1] = { kind = kind, row = row } end,
    GameInfo = {
        Governors = setmetatable({}, { __index = function(_, name) return world.governors[name] end }),
        GovernorPromotions = setmetatable({}, { __index = function(_, name) return world.promotions[name] end }),
        Technologies = { TECH_BANKING = { Index = 31 }, TECH_EDUCATION = { Index = 27 } },
    },
    Game = { GetEras = function() return { GetCurrentEra = function() return world.era end } end },
    PlayerOperations = { PARAM_GOVERNOR_TYPE = "governor", PARAM_GOVERNOR_PROMOTION_TYPE = "promotion",
        APPOINT_GOVERNOR = "appoint", PROMOTE_GOVERNOR = "promote" },
    UI = { RequestPlayerOperation = function(pid, operation, params)
        if world.silent then error("the host refuses") end
        world.sent[#world.sent + 1] = { pid = pid, operation = operation, params = params }
    end },
}, { __index = _G })
env.CivvisK.attempt = function(fn) return (pcall(fn)) end
local function load_piece(text)
    local chunk = assert(loadstring(text)); setfenv(chunk, env); return chunk()
end
load_piece(assert(source:match("(function CivvisK%.readEra.-\nend)\n")))
load_piece(assert(source:match("(CivvisK%.SOCIETY_PHASES = .-\nfunction CivvisK%.titlesSpent.-\nend)\n")))
local K = env.CivvisK

-- The host carries out what was asked for, later in the turn.
local function carried_out()
    local last = world.sent[#world.sent]
    if last == nil or last.done then return end
    last.done = true
    world.spent = world.spent + 1
    if last.operation == "appoint" then
        world.joined, world.phase = by(world.governors, "Index", last.params.governor).name, 1
    else
        world.phase = by(world.promotions, "Index", last.params.promotion).phase
    end
end
local function lead(turn)
    local name = K.leadSociety(player, 3, turn)
    carried_out()
    return name
end

-- Without the mode there is no such row, and nothing is asked.
reset(false)
world.titles = 1
check("an ordinary game joins nothing", lead(20), nil)
check("and asks for nothing", #world.sent, 0)

-- A title and a society: joined at once, by the row's Index, without a city.
reset(true)
world.met = { VOIDSINGERS = true }
check("no title, no society", lead(18), nil)
check("and the game is not asked", world.asked, 0)
world.titles, world.closed = 1, true
check("nor one while the game appoints nobody", lead(19), nil)
world.closed = false
world.titles = 1
check("the first title joins the one it has met", lead(23), "VOIDSINGERS")
check("as a Governor is appointed", world.sent[1].operation, "appoint")
check("for its own seat", world.sent[1].pid, 3)
check("by the row's Index", world.sent[1].params.governor, 13)
check("on record", events[1].kind .. " " .. events[1].row.society .. " " .. events[1].row.phase .. " "
    .. events[1].row.titles_left, "secret_society VOIDSINGERS 1 0")
check("the board of this turn counts the title as spent", K.society.turn == 23 and K.society.spent == 0, true)

-- Its second phase comes with the Medieval Era, and phase 3 brings Cultists in Industrial.
world.titles = 2
check("the second phase waits for its era", lead(40), nil)
world.era = 2
check("and is taken with it", lead(53), "VOIDSINGERS")
check("as a promotion of that Governor", world.sent[2].operation .. " " .. world.sent[2].params.governor .. " "
    .. world.sent[2].params.promotion, "promote 13 302")
world.era, world.titles = 4, 3
check("phase 3 brings Cultists in Industrial Era", lead(93), "VOIDSINGERS")
check("with the third phase promotion", world.sent[3].params.promotion, 303)
world.era, world.titles = 6, 9
check("no title for phase 4 dark summoning", lead(130), nil)
check("so three in all", #world.sent, 3)

-- What a lane has most use for goes first among those it has met.
for lane, want in pairs({ religious = "VOIDSINGERS", culture = "VOIDSINGERS", science = "OWLS_OF_MINERVA",
        domination = "SANGUINE_PACT", diplomatic = "OWLS_OF_MINERVA", civvis = "OWLS_OF_MINERVA",
        production = "OWLS_OF_MINERVA" }) do
    reset(true)
    env.cfg = { VictoryLane = lane }
    world.titles, world.met = 1, { VOIDSINGERS = true, OWLS_OF_MINERVA = true, SANGUINE_PACT = true }
    check("a " .. lane .. " seat joins the " .. want, lead(23), want)
    for era = 1, 2 do
        reset(true)
        world.era, world.titles = era, 1
        world.met = { OWLS_OF_MINERVA = true, VOIDSINGERS = true, HERMETIC_ORDER = true }
        local nonPactWant = lane == "domination" and "OWLS_OF_MINERVA" or want
        local preferred = lane == "science" and era == 2 and "HERMETIC_ORDER" or nonPactWant
        check(lane .. " with all three invitations in era " .. era, lead(43), preferred)
        check("only one title spent", #world.sent, 1)
    end
end
-- Without an invitation the Science seat still wants the policy slot.
reset(true)
env.cfg = { VictoryLane = "science" }
world.era, world.titles, world.met = 2, 2, { OWLS_OF_MINERVA = true, VOIDSINGERS = true }
check("Order unseen", lead(53), "OWLS_OF_MINERVA")
world.met.HERMETIC_ORDER = true
check("an invitation cannot replace a society", lead(54), nil)
check("no second appointment", #world.sent, 1)
env.cfg = {}

-- The Owls: a card slot at once, the Vault with Banking, the second slot in its era.
reset(true)
world.met, world.titles = { OWLS_OF_MINERVA = true }, 4
check("the Owls are joined", lead(23), "OWLS_OF_MINERVA")
world.era = 2
check("the Vault waits for Banking", lead(54), nil)
world.era = 3
check("also in the Renaissance", lead(62), nil)
world.techs[31] = true
check("and follows it", lead(66), "OWLS_OF_MINERVA")
check("with the second phase", world.sent[2].params.promotion, 102)
check("the third waits for the Industrial Era", lead(80), nil)
world.era = 4
check("and brings the wildcard slot", lead(93), "OWLS_OF_MINERVA")
check("with the third phase", world.sent[3].params.promotion, 103)
world.era = 6
check("the last phase is not paid for", lead(130), nil)

-- A seat without Banking in the Industrial Era still goes on to that slot.
reset(true)
world.met, world.titles, world.era = { OWLS_OF_MINERVA = true }, 3, 4
lead(93); lead(94); lead(95)
check("the later phase asks for the one before", world.phase, 3)

-- The Hermetic Order's first phase only shows the Ley Lines.
reset(true)
world.met, world.titles, world.era = { HERMETIC_ORDER = true }, 3, 1
check("the Order alone is not joined early", lead(30), nil)
world.era = 2
check("but with the era of its second phase", lead(53), "HERMETIC_ORDER")
check("which waits for Education", lead(54), nil)
world.techs[27] = true
check("and is then taken", lead(58), "HERMETIC_ORDER")
world.era, world.titles = 6, 9
check("the Ley Lines get no third title", lead(130), nil)

-- The Pact is joined and promoted through phases 2, 3, and 4 (Vampire Castles).
reset(true)
world.met, world.titles, world.era = { SANGUINE_PACT = true }, 5, 6
check("the Pact is joined when met", lead(95), "SANGUINE_PACT")
check("phase 2 unlocked", lead(96), "SANGUINE_PACT")
check("phase 3 unlocked", lead(97), "SANGUINE_PACT")
check("phase 4 unlocked", lead(98), "SANGUINE_PACT")
check("all four phases taken", world.phase, 4)
check("no fifth phase", lead(99), nil)

-- A watching seat gives no order, and a request that fails is not on record.
reset(true)
world.met, world.titles = { OWLS_OF_MINERVA = true }, 1
env.cfg = { Play = false }
check("a seat that only watches joins nothing", lead(23), nil)
env.cfg, world.silent = {}, true
check("a request that fails has joined nothing", lead(24), nil)
check("and nothing is on record", #events, 0)
check("nor counted as spent", K.society.turn ~= 24, true)

-- The board of the turn that paid: one title fewer, until the host says so itself.
K.society = { turn = 23, spent = 4 }
check("the title that is on its way is counted", K.titlesSpent(23, 4), 5)
check("once the host has it, the host's count stands", K.titlesSpent(23, 5), 5)
check("another turn is left alone", K.titlesSpent(24, 4), 4)
check("a host without an answer stays without one", K.titlesSpent(23, nil), nil)
check("and the board says so", source:find("governor_points_spent = CivvisK.titlesSpent(turn, governor_points_spent),",
    1, true) ~= nil, true)

-- It is paid as the turn opens, before the board goes out.
local opening = assert(source:match("\nlocal function beginTurn%(player, pid, turn%)\n(.-)\nend\n"))
local paid = assert(opening:find("CivvisK.leadSociety(player, pid, turn)", 1, true))
check("the society is paid before the board", paid < opening:find("CivvisTiles.publish(player, pid, turn)", 1, true), true)

print(checks .. " checks, " .. failures .. " failures")
os.exit(failures == 0 and 0 or 1)
