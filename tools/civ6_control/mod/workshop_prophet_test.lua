-- Exercise the built subscriber Lua with the same players and game events
-- as workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant = assert(loadstring(setup .. "\nreturn world, constant"))()

local prophet = "GREAT_PERSON_CLASS_PROPHET"
local function match(mode, timeline)
    local row = world(mode)
    row.info.GreatPersonIndividuals = {
        {GreatPersonClassType="GREAT_PERSON_CLASS_SCIENTIST"},
        {GreatPersonClassType=prophet},
    }
    local people = {GetTimeline=constant(timeline), CanRecruitPerson=constant(false)}
    row.env.Game.GetGreatPeople = constant(people)
    return row, people
end

-- A Prophet has entered the timeline. Nobody has the points to recruit
-- this turn. In Game_GreatPeople.csv the recipient on an offer is -1.
local function offer(claimant)
    return {{Individual=1}, {Individual=2, Claimant=claimant}}
end
assert(match("holy", offer(nil)):active(1, "FOUND"))
assert(match("holy", offer(-1)):active(1, "FOUND"), "an unclaimed Prophet is worth pursuing")
-- Zero is an actual player. A reserved Prophet can still be recruitable.
for _, owner in ipairs({0,1,4}) do
    local row, people = match("holy", offer(owner))
    assert(not row:active(1, "FOUND"), "claimed Prophet")
    people.CanRecruitPerson = function(_, id, individual) return id == 1 and individual == 2 end
    row:next()
    assert(row:active(1, "FOUND"))
end

-- On the starting turn, seeing another class is insufficient evidence
-- that every Prophet has already been taken.
local start = match("holy", {{Individual=1}})
assert(start:active(1, "FOUND"), "partial first timeline")
start:next()
assert(not start:active(1, "FOUND"), "stop when the Prophet race is over")
local full = match("holy", {{Individual=1}})
full.faiths = {{Religion=1,Founder=3}, {Religion=2,Founder=4}}
assert(not full:active(1, "FOUND"))
local excluded = match("holy", offer(-1))
excluded.info.LeaderTraits[2] = {LeaderType="L2", TraitType="BLOCK"}
excluded.blocked[1] = {GreatPersonClassType=prophet, TraitType="BLOCK"}
assert(not excluded:active(2, "FOUND"))
local disabled = match("mixed", offer(-1))
disabled.off.VICTORY_RELIGIOUS = true
for id = 1, 5 do assert(not disabled:active(id, "FOUND")) end

-- The first two Deity games with the Workshop seat filter, plus a
-- normal Single Player table. The number of openings is per table.
local function check(seats, seed, timeline)
    local row = match("mixed", timeline)
    local get = row.env.GameConfiguration.GetValue
    row.env.GameConfiguration.GetValue = function(key)
        if key == "GAME_SYNC_RANDOM_SEED" then return seed end
        return get(key)
    end
    if #seats < 5 then
        row.env.ExposedMembers.CivvisAiFixOnly = "," .. table.concat(seats, ",") .. ","
    end
    local seen, founders = {}, 0
    for _, id in ipairs(seats) do
        row:start(id)
        local memory = assert(row.players[id].properties.CivvisRivalsMemory1)
        local opening = assert(memory:match("^(%a+)|"))
        assert(not seen[opening], "a specialty repeated")
        seen[opening] = true
        if row:active(id, "FOUND") then founders = founders + 1 end
    end
    assert(seen.holy and seen.tourist and founders == 1)
    if #seats >= 3 then assert(seen.moonshot) end
    if #seats == 5 then assert(seen.swing and seen.siege) end
end
for _, timeline in ipairs({offer(nil), offer(-1), {{Individual=1}}}) do
    check({2,3,5}, 939795712, timeline)
    check({1,4}, -285171584, timeline)
    check({1,2,3,4,5}, 0, timeline)
end
-- The full engine leaves some seats to this AI. A test's own list still counts.
do
    local row = match("mixed")
    row.env.ExposedMembers.CivvisAiFixRest = ",2,4,"
    for id = 1, 5 do row:start(id) end
    for id = 1, 5 do
        assert((row.players[id].properties.CivvisRivalsMemory1 ~= nil) == (id == 2 or id == 4), "seat " .. id)
    end
    row = match("mixed")
    row.env.ExposedMembers.CivvisAiFixRest, row.env.ExposedMembers.CivvisAiFixOnly = ",2,4,", ",4,5,"
    for id = 1, 5 do row:start(id) end
    for id = 1, 5 do
        assert((row.players[id].properties.CivvisRivalsMemory1 ~= nil) == (id == 4), "both lists, seat " .. id)
    end
end
print("CIVVIS AI fix: Prophet offers, actual claims and fresh Single Player openings passed.")
