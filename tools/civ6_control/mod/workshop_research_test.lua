-- The research orders of the built subscriber Lua, with the players and game
-- events of workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()

-- Mining, Flight, Rocketry, Satellites and Nanotechnology lead to Mars. Astrology
-- and Lasers do not. Flight and Satellites open together, and Flight is cheaper. The static tree says nothing about the Future Era: in this game
-- Seasteads leads to Smart Materials, and Cybernetics to nothing.
local names = {"MINING", "ASTROLOGY", "FLIGHT", "ROCKETRY", "LASERS", "NANOTECHNOLOGY", "SEASTEADS",
    "SMART_MATERIALS", "CYBERNETICS", "OFFWORLD_MISSION", "SATELLITES"}
local costs = {50, 50, 1200, 1480, 1850, 1900, 2200, 2200, 2200, 2500, 1850}
local MINING, ASTROLOGY, FLIGHT, ROCKETRY, LASERS, NANO, SEASTEADS, SMART, CYBER, OFFWORLD, SATELLITES = 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11
local before = {[FLIGHT]=MINING, [ROCKETRY]=FLIGHT, [LASERS]=MINING, [NANO]=ROCKETRY, [SEASTEADS]=NANO,
    [SMART]=SEASTEADS, [CYBER]=NANO, [OFFWORLD]=SMART, [SATELLITES]=MINING}
local function tree(info)
    local rows, prereqs, nodes = {}, {}, {}
    for index, name in ipairs(names) do
        local row = {Index=index, TechnologyType="TECH_" .. name, Cost=costs[index]}
        rows[index], rows[row.TechnologyType] = row, row
        nodes[index] = {TechType=index, PrereqTechTypes={before[index]}}
        if before[index] and (index < SEASTEADS or index == SATELLITES) then
            prereqs[#prereqs+1] = {Technology=row.TechnologyType, PrereqTech="TECH_" .. names[before[index]]}
        end
    end
    info.Technologies = rows
    info.TechnologyPrereqs = function() local i = 0 return function() i = i + 1 return prereqs[i] end end
    return nodes
end
local function upTo(last)
    local has = {}
    for i = 1, last do has[i] = i ~= LASERS end
    has[SATELLITES] = last >= NANO
    return has
end

-- One rival (seat 1) on `now`, holding `has`. Returns the seat's technologies
-- after its turn has started and the number of orders given.
local function turn(now, has, options)
    options = options or {}
    local h = world(options.mode or "moonshot")
    if options.off then h.off[options.off] = true end
    local nodes = tree(h.info)
    local techs = {now=now, has=has, orders=0}
    function techs:HasTech(i) return self.has[i] == true end
    function techs:GetResearchingTech() return self.now end
    function techs:CanResearch(i) return not self.has[i] and (not before[i] or self.has[before[i]] == true) end
    function techs:SetResearchingTech(i)
        assert(self:CanResearch(i), "an order the game would not allow: " .. names[i])
        self.now, self.orders = i, self.orders + 1
    end
    if options.missing then techs[options.missing] = nil end
    local seat = options.seat or 1
    h.players[seat].tech = techs
    if options.interface then
        -- The report's own context: the same player with the interface's calls.
        local seen = setmetatable({IsTechRevealed=function(_, i) return i < SEASTEADS or i == SATELLITES or not options.hidden end}, {__index=techs})
        local env = setmetatable({Players={[seat]={GetTechs=constant(seen)}},
            Game={GetTechs=constant({GetActiveTechNodes=constant(nodes)})}}, {__index=h.env})
        local text = assert(report:match("(local function beyond%(id%).-\nend\n)"))
        local run = assert(loadstring(text .. "return beyond"))
        setfenv(run, env)
        h.env.ExposedMembers.CivvisRivalsBeyond = run()
    end
    h:load()
    h:start(seat)
    return techs, h
end

local techs, h = turn(LASERS, {true})
assert(techs.now == FLIGHT, "off Lasers, onto the cheapest that a launch needs")
h.turn = h.turn + 1
h:start(1)
assert(techs.orders == 1, "an order that stands is not given twice")
techs.has[FLIGHT], techs.now, h.turn = true, -1, h.turn + 1
h:start(1)
assert(techs.now == ROCKETRY, "an idle rival gets the next one")
assert(turn(ASTROLOGY, {true}).now == ASTROLOGY, "a cheap technology stays the AI's own choice")
assert(turn(-1, {}).now == -1, "and so does a cheap next step")
assert(turn(ROCKETRY, upTo(FLIGHT)).orders == 0, "one a launch needs is left alone")
for _, mode in ipairs({"holy", "tourist", "swing", "mixed", "strong"}) do
    assert(turn(LASERS, {true}, {mode=mode}).now == FLIGHT, mode .. ": any rival can win the space race")
end
assert(turn(LASERS, {true}, {mode="siege"}).orders == 0, "a conqueror keeps its weapons research")
assert(turn(LASERS, {true}, {off="VICTORY_TECHNOLOGY", mode="tourist"}).orders == 0, "no Science Victory, no space race")
assert(turn(LASERS, {true}, {seat=0}).orders == 0, "never for a person")
for _, call in ipairs({"CanResearch", "GetResearchingTech", "SetResearchingTech"}) do
    assert(turn(LASERS, {true}, {missing=call}).orders == 0, "without " .. call .. " nothing is ordered")
end

-- Past Mars.
assert(turn(CYBER, upTo(NANO), {interface=true}).now == SEASTEADS, "this game's own tree, one it can research")
assert(turn(CYBER, upTo(NANO), {interface=true, hidden=true}).orders == 0, "what is hidden from the rival is not used")
assert(turn(CYBER, upTo(NANO)).orders == 0, "without the interface it waits for the game's offer")
assert(turn(CYBER, upTo(SEASTEADS)).now == SMART, "and takes it")
assert(turn(CYBER, upTo(SMART), {interface=true}).now == OFFWORLD, "then the laser stations")
local all = upTo(SMART)
all[OFFWORLD] = true
assert(turn(CYBER, all, {interface=true}).orders == 0, "past the last launch it is left alone")
print("AI fix research orders passed")
