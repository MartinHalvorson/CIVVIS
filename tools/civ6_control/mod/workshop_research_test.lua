-- The research orders of the built subscriber Lua, with the players and game
-- events of workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()

-- Mining, Flight, Rocketry, Satellites and Nanotechnology lead to Mars. Astrology
-- and Lasers do not. Satellites opens early, but only the Moon needs it.
-- The static tree says nothing about the Future Era: in this game Smart Materials
-- needs Lasers and Seasteads, Seasteads needs Stealth, and each shows once one of
-- its own is done. By default, Robotics and Cybernetics lead nowhere.
local names = {"MINING", "ASTROLOGY", "FLIGHT", "ROCKETRY", "LASERS", "NANOTECHNOLOGY", "SATELLITES",
    "ROBOTICS", "STEALTH_TECHNOLOGY", "NUCLEAR_FUSION", "SEASTEADS", "SMART_MATERIALS", "CYBERNETICS", "OFFWORLD_MISSION"}
local costs = {50, 50, 1200, 1480, 1850, 1900, 1850, 1875, 1900, 1900, 2300, 2200, 2200, 2500}
local MINING, ASTROLOGY, FLIGHT, ROCKETRY, LASERS, NANO, SATELLITES = 1, 2, 3, 4, 5, 6, 7
local ROBOTICS, STEALTH, FUSION, SEASTEADS, SMART, CYBER, OFFWORLD = 8, 9, 10, 11, 12, 13, 14
local before = {[FLIGHT]={MINING}, [ROCKETRY]={FLIGHT}, [LASERS]={MINING}, [NANO]={ROCKETRY}, [SATELLITES]={MINING},
    [ROBOTICS]={MINING}, [STEALTH]={MINING}, [FUSION]={LASERS},
    [SEASTEADS]={STEALTH}, [SMART]={SEASTEADS, LASERS}, [CYBER]={NANO}, [OFFWORLD]={SMART}}
-- The live tree names a technology by hash (Civilopedia, TechTree.lua), so a
-- hash taken for an index finds nothing here either.
local function hash(index) return -1000003 * index end
local function hashes(list)
    local out = {}
    for i, index in ipairs(list or {}) do out[i] = hash(index) end
    return out
end
local function tree(info)
    local rows, prereqs, nodes = {}, {}, {}
    for index, name in ipairs(names) do
        local row = {Index=index, TechnologyType="TECH_" .. name, Cost=costs[index],
            EraType=index >= SEASTEADS and "ERA_FUTURE" or index >= LASERS and "ERA_INFORMATION" or "ERA_ATOMIC"}
        rows[index], rows[row.TechnologyType], rows[hash(index)] = row, row, row
        nodes[index] = {TechType=hash(index), PrereqTechTypes=hashes(before[index])}
        for _, prereq in ipairs(index < SEASTEADS and before[index] or {}) do
            prereqs[#prereqs+1] = {Technology=row.TechnologyType, PrereqTech="TECH_" .. names[prereq]}
        end
    end
    local function each(list) return function() local i = 0 return function() i = i + 1 return list[i] end end end
    info.Technologies = setmetatable({}, {__index=rows, __call=each(rows)})
    info.TechnologyPrereqs = each(prereqs)
    return nodes
end
local function upTo(last, lasers)
    local has = {}
    for i = 1, last do has[i] = i ~= LASERS or lasers == true end
    has[SATELLITES] = last >= NANO
    return has
end

-- One rival (seat 1) on `now`, holding `has`. Returns the seat's technologies
-- after its turn has started and the number of orders given.
local function turn(now, has, options)
    options = options or {}
    local h = world(options.mode or "moonshot")
    if options.off then h.off[options.off] = true end
    if options.shuffled ~= nil then
        local get = h.env.GameConfiguration.GetValue
        h.env.GameConfiguration.GetValue = function(key)
            if key == "GAMEMODE_TREE_RANDOMIZER" then return options.shuffled end
            return get(key)
        end
    end
    for key, tech in pairs(options.modules or {}) do
        h.info.Projects[key] = {PrereqTech=tech}
    end
    local nodes = tree(h.info)
    local techs = {now=now, has=has, orders=0}
    function techs:HasTech(i) return self.has[i] == true end
    function techs:GetResearchingTech() return self.now end
    function techs:CanResearch(i)
        for _, prereq in ipairs(before[i] or {}) do if not self.has[prereq] then return false end end
        return not self.has[i]
    end
    function techs:SetResearchingTech(i)
        assert(self:CanResearch(i), "an order the game would not allow: " .. names[i])
        self.now, self.orders = i, self.orders + 1
    end
    if options.missing then techs[options.missing] = nil end
    local seat = options.seat or 1
    h.players[seat].tech = techs
    if options.interface then
        -- The report's own context: the same player with the interface's calls.
        local seen = setmetatable({IsTechRevealed=function(_, i)
            for _, prereq in ipairs(before[i]) do if techs.has[prereq] then return true end end
            return i < SEASTEADS
        end}, {__index=techs})
        local env = setmetatable({Players={[seat]={GetTechs=constant(seen)}},
            GameInfo=h.info, Game={GetTechs=constant({GetActiveTechNodes=constant(nodes)})}}, {__index=h.env})
        local text = assert(report:match("(local function beyond%(id%).-\nend\n)"))
        local run = assert(loadstring(text .. "return beyond"))
        setfenv(run, env)
        h.env.ExposedMembers.CivvisRivalsBeyond = options.interface == true and run() or options.interface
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
assert(turn(ROCKETRY, upTo(FLIGHT)).orders == 0, "one the next launch needs is left alone")
assert(turn(SATELLITES, upTo(FLIGHT)).now == ROCKETRY, "Rocketry first: the spaceport takes longest")
assert(turn(NANO, upTo(ROCKETRY)).now == SATELLITES, "then the Moon, then Mars")
assert(turn(LASERS, {}).now == MINING, "off an expensive one even when the next step is cheap")
for _, mode in ipairs({"holy", "tourist", "swing", "mixed", "strong"}) do
    assert(turn(LASERS, {true}, {mode=mode}).now == FLIGHT, mode .. ": any rival can win the space race")
end
assert(turn(LASERS, {true}, {mode="siege"}).orders == 0, "a conqueror keeps its weapons research")
assert(turn(LASERS, {true}, {off="VICTORY_TECHNOLOGY", mode="tourist"}).orders == 0, "no Science Victory, no space race")
assert(turn(LASERS, {true}, {seat=0}).orders == 0, "never for a person")
for _, call in ipairs({"CanResearch", "GetResearchingTech", "SetResearchingTech"}) do
    assert(turn(LASERS, {true}, {missing=call}).orders == 0, "without " .. call .. " nothing is ordered")
end

for _, on in ipairs({true, 1, "1", "true"}) do
    assert(turn(LASERS, {true}, {shuffled=on}).orders == 0, "a shuffled tree is left to the AI")
end
for _, off in ipairs({false, 0, "0"}) do assert(turn(LASERS, {true}, {shuffled=off}).orders == 1, "the ordinary tree") end

-- In the base game and Rise and Fall, all three modules follow the Moon.
local earlier = {modules={
    PROJECT_LAUNCH_MARS_HABITATION="TECH_ROBOTICS",
    PROJECT_LAUNCH_MARS_REACTOR="TECH_NUCLEAR_FUSION",
    PROJECT_LAUNCH_MARS_HYDROPONICS="TECH_NANOTECHNOLOGY",
}}
local moon = upTo(ROCKETRY)
moon[SATELLITES] = true
assert(turn(ROBOTICS, moon).now == NANO, "Gathering Storm only needs Nanotechnology for Mars")
assert(turn(ROBOTICS, moon, earlier).orders == 0, "keep researching the habitation module")
assert(turn(LASERS, moon, earlier).orders == 0, "keep the prerequisite for the reactor")
local modules = upTo(NANO)
assert(turn(-1, modules, earlier).now == LASERS, "the reactor needs Lasers before Nuclear Fusion")
modules[LASERS] = true
assert(turn(-1, modules, earlier).now == ROBOTICS, "the cheaper module comes first")
modules[ROBOTICS] = true
assert(turn(-1, modules, earlier).now == FUSION, "finish the last missing module")
modules[FUSION] = true
assert(turn(-1, modules, earlier).orders == 0, "do not order research after all three modules")

-- Past Mars.
techs, h = turn(CYBER, upTo(NANO), {interface=true})
assert(techs.now == LASERS, "Smart Materials is hidden: finish what can uncover it")
techs.has[LASERS], techs.now, h.turn = true, CYBER, h.turn + 1
h:start(1)
assert(techs.now == ROBOTICS, "uncovered, but Seasteads is still hidden: that it leads through Stealth is not known")
techs.has[ROBOTICS], techs.now, h.turn = true, CYBER, h.turn + 1
h:start(1)
assert(techs.now == STEALTH, "the last that can uncover it")
techs.has[STEALTH], techs.now, h.turn = true, CYBER, h.turn + 1
h:start(1)
assert(techs.now == SEASTEADS, "this game's own way there, not the cheaper one that is not open yet")
techs.has[SEASTEADS], techs.now, h.turn = true, CYBER, h.turn + 1
h:start(1)
assert(techs.now == SMART, "the exoplanet expedition")
techs.has[SMART], techs.now, h.turn = true, CYBER, h.turn + 1
h:start(1)
assert(techs.now == OFFWORLD, "then the laser stations")
techs.has[OFFWORLD], techs.now, h.turn = true, CYBER, h.turn + 1
h:start(1)
assert(techs.now == CYBER, "past the last launch it is left alone")
assert(turn(CYBER, upTo(SEASTEADS, true)).orders == 0, "without the interface nothing past Mars is ordered")
assert(turn(CYBER, upTo(SEASTEADS, true), {interface=function() return {} end}).orders == 0, "nor when it has no answer")
-- Before the launches: the ships that carry Settlers, the University, Crossbowmen
-- and the Research Lab. Castles, Rocketry's neighbour in cost, leads to none of them.
names = {"MINING", "SAILING", "WRITING", "SHIPBUILDING", "MACHINERY", "EDUCATION", "CHEMISTRY", "ROCKETRY", "CASTLES"}
costs = {50, 50, 50, 200, 300, 390, 1370, 1480, 390}
local SAILING, WRITING, SHIPS, MACHINERY, SCHOOL, LAB, SPACE, CASTLES = 2, 3, 4, 5, 6, 7, 8, 9
before = {[SHIPS]={SAILING}, [MACHINERY]={MINING}, [SCHOOL]={WRITING}, [LAB]={SCHOOL}, [SPACE]={MINING}, [CASTLES]={MINING}}
techs, h = turn(CASTLES, {true})
for _, goal in ipairs({SAILING, SHIPS, WRITING, SCHOOL, MACHINERY, LAB, SPACE}) do
    assert(techs.now == goal, names[goal] .. " comes next, not " .. names[techs.now])
    techs.has[goal], techs.now, h.turn = true, CASTLES, h.turn + 1
    h:start(1)
end
assert(techs.now == CASTLES and techs.orders == 7, "nothing left that a launch needs")
assert(turn(WRITING, {true}).orders == 0, "the first technologies stay the AI's own choice")
assert(turn(-1, {true}).orders == 0, "an idle rival picks its own first ones")
assert(turn(-1, {true, true}).now == SHIPS, "from Shipbuilding on it is told")
assert(turn(MACHINERY, {true, true}).now == SHIPS, "Machinery waits for Shipbuilding and the University")
assert(turn(CASTLES, {true}, {mode="siege"}).orders == 0, "a conqueror keeps its weapons research")
print("AI fix research orders passed")
