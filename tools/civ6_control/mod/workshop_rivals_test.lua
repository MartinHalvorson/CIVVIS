-- Run from the repository root under lua5.1. Exercise the subscriber payload,
-- including the actual SQL -> game event mapping, without the desktop app.
local payload = built or dofile("tools/civ6_control/mod_test_payload.lua")("rivals")
local function source(name)
    local text = assert(payload[name], "missing AI fix file: " .. name)
    assert(#text > 500, "empty AI fix build: " .. name)
    return text
end
local script = source("CivvisRivals.lua")
local report = source("CivvisReport.lua")
local ids, count = {}, 0
local reached = {}
for key, number in source("CivvisPriorities.sql"):gmatch("'CIVVIS_([A-Z_]+)', 'Call Lua Function', 'CivvisRivalsActive', (%d+)") do
    ids[key], count = tonumber(number), count + 1
end
assert(count > 0)
local function signal()
    local callbacks = {}
    return setmetatable({list = callbacks, Add = function(fn) callbacks[#callbacks+1] = fn end,
        Remove = function(fn)
            for i = #callbacks, 1, -1 do if callbacks[i] == fn then table.remove(callbacks, i) end end
        end},
        {__call = function(_, ...)
            local result
            for _, fn in ipairs(callbacks) do result = fn(...) end
            return result
        end})
end
local function rows(values)
    return setmetatable(values or {}, {__call = function(t)
        local i = 0
        return function() i = i + 1 return t[i] end
    end})
end
local function constant(value) return function() return value end end
local function group(items)
    return {Members=function() return ipairs(items) end, GetCount=function() return #items end}
end
-- Rich, and cities that make enough: workshop_focus_test.lua has the other cases.
local treasury = {GetGoldBalance=constant(500), GetGoldYield=constant(50), GetTotalMaintenance=constant(20)}
local citizens = {IsYieldFavored=constant(false), SetFavoredYield=function() error("no button needed") end}
local function player(id, human, minor)
    local p = {id=id, properties={}, cities={}, units={}, districts={}, met={}, atWar={}, opinions={}, stats={}, tech={}, culture={}}
    p.GetID, p.IsHuman, p.IsMajor, p.IsAlive = constant(id), constant(human), constant(not minor), constant(true)
    function p:GetCities() return group(self.cities) end
    function p:GetDistricts() return group(self.districts) end
    function p:GetUnits()
        for _, unit in ipairs(self.units) do unit.GetType = unit.GetType or unit.GetUnitType end
        return group(self.units)
    end
    function p:GetDiplomacy() return self end
    function p:HasMet(other) return self.met[other] end
    function p:IsAtWarWith(other) return self.atWar[other] end
    -- Civ VI returns nothing at all, not nil, for a property nobody has set.
    function p:GetProperty(k) if self.properties[k] ~= nil then return self.properties[k] end end
    function p:SetProperty(k,v) assert(not human and not minor) self.properties[k] = v end
    function p:AttachModifierByID(name) assert(not human and not minor) self.opinions[#self.opinions+1] = name end
    function p:GetStats() return self.stats end
    function p:GetTechs() return self.tech end
    function p:GetCulture() return self.culture end
    function p:GetTreasury() return treasury end
    -- No envoy to send, and a pantheon already: workshop_work_test.lua has the other cases.
    function p:GetInfluence() return {GetTokensToGive=constant(0)} end
    function p:GetReligion() return {GetPantheon=constant(1)} end
    return p
end

-- Each load still executes the chunk in the current world, creating its own
-- locals and callbacks. Only the compilation is shared across worlds.
local run
local function world(mode, multiplayer, hotseat, network, humanId, majorCount)
    local h = {turn=1, mode=mode, off={}, faiths={}, properties={}, open=false, blocked={}, scans=0}
    local players, majors, configs = {}, {}, {}
    majorCount = majorCount or 6
    for id = 0, majorCount do
        players[id] = player(id, id == (humanId or 0), id == majorCount)
        if id < majorCount then majors[#majors+1] = players[id] end
        configs[id] = {GetLeaderTypeName=constant("L"..id), GetCivilizationTypeName=constant("C"..id),
            GetCivilizationDescription=constant("Known empire "..id), GetLeaderName=constant("Leader "..id)}
    end
    -- The gameplay context has the mode value. Only the UI has IsHotseat.
    h.hotseat = hotseat
    local gc = {IsAnyMultiplayer=constant(multiplayer),
        GetStartTurn=constant(1), GetGameSpeedType=constant(1)}
    function gc.GetValue(key)
        -- No value at all, not nil, for a setting the game was not begun with, as Civ VI does.
        local own = {CIVVIS_LINEUP="mode", CIVVIS_OPEN_BOOK="open", CIVVIS_BONUSES="bonuses",
            CIVVIS_SHOW_STRATEGIES="showStrategies", RULESET="ruleset"}
        if own[key] then
            if h[own[key]] ~= nil then return h[own[key]] end
            return
        end
        if key == "GAME_MODE" then return network or hotseat and 208129763 or multiplayer and -1 or 3915931367 end
        if key == "GAME_HANDICAP" then return h.difficulty end
        return 0
    end
    local info = {
        Units={UNIT_SETTLER={Hash=123}, UNIT_TRADER={Hash=124}, UNIT_SPY={Hash=125},
            [2]={UnitType="UNIT_SETTLER"}, [3]={UnitType="UNIT_GREAT_PROPHET"}},
        Districts={[1]={DistrictType="DISTRICT_SEOWON"},[2]={DistrictType="DISTRICT_LAVRA"},
            [3]={DistrictType="DISTRICT_CITY_CENTER",CityCenter=true}},
        DistrictReplaces=rows({{CivUniqueDistrictType="DISTRICT_SEOWON",ReplacesDistrictType="DISTRICT_CAMPUS"},
            {CivUniqueDistrictType="DISTRICT_LAVRA",ReplacesDistrictType="DISTRICT_HOLY_SITE"}}),
        Buildings={BUILDING_TEMPLE={Index=1},BUILDING_STATUE_LIBERTY={Index=2,Hash=202}},
        BuildingReplaces=rows({{CivUniqueBuildingType="BUILDING_PRASAT",ReplacesBuildingType="BUILDING_TEMPLE"}}),
        Technologies={TECH_ROCKETRY={Index=7}}, Civics={}, Projects={PROJECT_LAUNCH_MOON_LANDING={Index=9}},
        GameSpeeds={[1]={CostMultiplier=100}}, Maps={[1]={MapSizeType="SMALL"}},
        Map_GreatPersonClasses=rows({{MapSizeType="SMALL",GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET",MaxWorldInstances=2}}),
        LeaderTraits=rows({{LeaderType="L1",TraitType="BLOCK"}}), CivilizationTraits=rows({}),
        ExcludedGreatPersonClasses=rows(h.blocked),
        Religions={[0]={Pantheon=true},[1]={Pantheon=false},[2]={Pantheon=false}},
        Victories=setmetatable({}, {__index=function() return {} end}),
        Modifiers={CIVVIS_FEARS_L2={},CIVVIS_FEARS_L3={}}, DiplomaticStates={},
    }
    info.Buildings.BUILDING_PRASAT = {Index=4}
    local game = {GetCurrentGameTurn=function() return h.turn end, IsVictoryEnabled=function(key) return not h.off[key] end,
        GetReligion=function() return {GetReligions=function() return h.faiths end} end,
        GetLocalPlayer=constant(0)}
    function game:SetProperty(key,value) h.properties[key]=value end
    function game:GetProperty(key) return h.properties[key] end
    local env = setmetatable({Players=players, PlayerConfigurations=configs, PlayerManager={GetAliveMajors=constant(majors)},
        GameInfo=info, GameConfiguration=gc, Game=game, GlobalParameters={}, DefenseTypes={DISTRICT_GARRISON=0},
        ExposedMembers={}, YieldTypes={PRODUCTION=1, GOLD=2}, Map={GetMapSize=constant(1), GetPlot=function() return {IsCoastalLand=constant(true)} end},
        print=function(...) error(table.concat({...}," ")) end}, {__index=_G})
    h.env, h.p, h.players, h.info = env, players[1], players, info
    function h:load()
        env.GameEvents={CivvisRivalsActive=signal(), CivvisElsewhere=signal(), PlayerTurnStartComplete=signal(), BuildingConstructed=signal()}
        env.LuaEvents={NewGameInitialized=signal()}
        run = run or assert(loadstring(script .. "\nreturn plan, conditions, observe, windows, reference, choose, siteTable, siteRanks, adaptiveOpening", "CivvisRivals.lua"))
        setfenv(run,env)
        self.plan, self.conditions, self.observe, self.windows, self.reference, self.choose, self.siteTable, self.siteRanks, self.adaptiveOpening = run()
    end
    function h:active(id, key)
        local enabled = env.GameEvents.CivvisRivalsActive(id, assert(ids[key], key))
        if enabled then reached[key] = true end
        return enabled
    end
    function h:elsewhere(id) return env.GameEvents.CivvisElsewhere(id, 0) end
    function h:start(id) env.GameEvents.PlayerTurnStartComplete(id) end
    function h:next() self.turn = self.turn + 1 self:start(1) end
    function h:addCity(queue)
        local city = {GetPopulation=constant(3), GetX=constant(1), GetY=constant(1),
              GetBuildQueue=constant({GetCurrentProductionTypeHash=constant(queue)}),
              GetCitizens=constant(citizens), GetYield=constant(30), GetGrowth=constant({GetHousing=constant(4)})}
        table.insert(self.p.cities,city)
        return city
    end
    h:load()
    return h
end

-- The embedded planner gets the saved Workshop assignment by name. It
-- cannot select a person, a Firaxis slot, or a disabled victory.
do
    for _, mode in ipairs({"jack","forward","foundry","tally","moonshot","tourist","holy","siege","swing"}) do
        local row = world(mode)
        local pick = row.env.ExposedMembers.CivvisRivalsAgent
        assert(pick(1) == mode and not pick(0), mode)
    end
    assert(not world("site", true, true).env.ExposedMembers.CivvisRivalsAgent)
    assert(not world("firaxis").env.ExposedMembers.CivvisRivalsAgent)
    -- The tutorial, the scenarios and the rulesets of other mods keep the opponents made for them, in one
    -- seat and in Hot Seat, whatever lineup a save names.
    for rules, ours in pairs({RULESET_STANDARD=true, RULESET_EXPANSION_1=true, RULESET_EXPANSION_2=true, RULESET_TUTORIAL=false,
            RULESET_SCENARIO_VIKINGS=false, RULESET_EXPANSION=false, RULESET_EXPANSION_2_OF_A_MOD=false}) do
        for _, hotseat in ipairs({false, true}) do
            local row = world("holy", hotseat, hotseat)
            row.ruleset, row.env.ExposedMembers = rules, {}
            row:load()
            row:start(0) row:start(1)
            assert((next(row.p.properties) ~= nil) == ours, rules)
            assert((row.env.ExposedMembers.CivvisRivalsAgent ~= nil) == (ours and not hotseat), rules)
            assert(row:active(1, "FOUND") == ours, rules)
        end
    end
    local split = world("split")
    assert(split.env.ExposedMembers.CivvisRivalsAgent(1, {1,3,5}) and not split.env.ExposedMembers.CivvisRivalsAgent(2))
    local mix = world("mixed")
    assert(getfenv(split.plan) == split.env and getfenv(mix.plan) == mix.env, "each world keeps its own callbacks")
    mix.p.properties.CivvisRivalsMemory1 = "tourist|moonshot|48|2"
    assert(mix.env.ExposedMembers.CivvisRivalsAgent(1) == "moonshot")
    local holy = world("holy")
    holy.blocked[1] = {TraitType="BLOCK", GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET"}
    assert(holy.env.ExposedMembers.CivvisRivalsAgent(1) == "jack")
    local off = world("swing")
    off.off.VICTORY_DIPLOMATIC = true
    assert(off.env.ExposedMembers.CivvisRivalsAgent(1) == "jack")
end

-- The embedded worker keeps the full-engine constraints even where
-- Firaxis, using Workshop priorities on its own, would play differently.
do
    local function deal(row, order)
        local pick, counts, agents = row.env.ExposedMembers.CivvisRivalsAgent, {}, {}
        for _, seat in ipairs(order) do
            local name, save = pick(seat, order)
            assert(name and save)
            counts[name] = 1 + (counts[name] or 0)
            agents[seat] = name
        end
        return counts, agents
    end
    local all = {1,2,3,4,5}
    local one = deal(world("mixed"), {1})
    assert(one.jack == 1)
    local split = deal(world("split"), {1,3,5})
    assert(split.tourist == 1 and split.moonshot == 1 and split.swing == 1 and not split.holy)
    local mixed = deal(world("mixed"), all)
    assert(mixed.tourist == 1 and mixed.holy == 1 and mixed.moonshot == 1 and mixed.swing == 1 and mixed.siege == 1)
    local strong, seats = deal(world("strong"), all)
    assert(strong.moonshot == 3 and strong.tourist == 1 and strong.holy == 1)
    assert(seats[1] == "tourist" and seats[2] == "holy")
    local function seeded(barred, majorCount)
        local row = world("strong", nil, nil, nil, nil, majorCount)
        local get = row.env.GameConfiguration.GetValue
        row.env.GameConfiguration.GetValue = function(key)
            if key == "GAME_SYNC_RANDOM_SEED" then return 2 end
            return get(key)
        end
        local traits = {}
        for _, id in ipairs(barred) do
            traits[#traits + 1] = {LeaderType="L"..id, TraitType="BLOCK"}
        end
        row.info.LeaderTraits = rows(traits)
        row.blocked[1] = {TraitType="BLOCK", GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET"}
        return row
    end
    local trio = {5,1,3}
    local _, fresh = deal(seeded({}), trio)
    assert(fresh[3] == "tourist" and fresh[5] == "holy" and fresh[1] == "moonshot")
    local _, wrap = deal(seeded({5}), trio)
    assert(wrap[3] == "tourist" and wrap[1] == "holy" and wrap[5] == "moonshot")
    local noFounder = deal(seeded({1,5}), trio)
    assert(noFounder.moonshot == 3, "no eligible Science seat leaves the old deal intact")
    local noRace = seeded({})
    noRace.off.VICTORY_DIPLOMATIC = true
    assert(deal(noRace, trio).moonshot == 3)
    local old = seeded({})
    for _, id in ipairs(trio) do old.players[id].properties.CivvisRivalsMemory1 = "moonshot|moonshot|38|0" end
    assert(deal(old, trio).moonshot == 3, "an existing deal survives the change")
    local seven = {4,7,3,2,6,1,5}
    local count, freshSeven = deal(seeded({}, 8), seven)
    assert(count.moonshot == 5 and count.tourist == 1 and count.holy == 1)
    assert(freshSeven[6] == "tourist" and freshSeven[7] == "holy")
    local _, wrapped = deal(seeded({7}, 8), seven)
    assert(wrapped[6] == "tourist" and wrapped[1] == "holy" and wrapped[7] == "moonshot")
    local earlier = seeded({}, 8)
    for _, id in ipairs(seven) do
        local goal = id == 4 and "tourist" or "moonshot"
        earlier.players[id].properties.CivvisRivalsMemory1 = goal.."|"..goal.."|38|0"
    end
    local legacy, prior = deal(earlier, seven)
    assert(legacy.moonshot == 6 and prior[4] == "tourist" and not legacy.holy)
    local closed = seeded({}, 8)
    closed.off.VICTORY_RELIGIOUS = true
    local _, noReligion = deal(closed, seven)
    local _, nobody = deal(seeded({1,2,3,4,5,7}, 8), seven)
    for _, id in ipairs(seven) do
        assert(noReligion[id] == prior[id] and nobody[id] == prior[id], "keep the original five-seat rotation")
    end
    local nine = {4,7,3,9,2,8,6,1,5}
    local amount, freshNine = deal(seeded({}, 10), nine)
    assert(amount.moonshot == 7 and amount.tourist == 1 and amount.holy == 1)
    assert(freshNine[8] == "tourist" and freshNine[9] == "holy")
    local _, skip = deal(seeded({9,1}, 10), nine)
    assert(skip[8] == "tourist" and skip[2] == "holy" and skip[9] == "moonshot" and skip[1] == "moonshot")
    local savedNine, closedNine = seeded({}, 10), seeded({}, 10)
    for _, id in ipairs(nine) do
        local goal = (id == 4 or id == 9) and "tourist" or "moonshot"
        savedNine.players[id].properties.CivvisRivalsMemory1 = goal.."|"..goal.."|38|0"
    end
    closedNine.off.VICTORY_DIPLOMATIC = true
    local previous, before = deal(savedNine, nine)
    assert(previous.moonshot == 7 and previous.tourist == 2 and not previous.holy)
    local _, closedGoals = deal(closedNine, nine)
    local _, noProphet = deal(seeded({1,2,3,4,5,6,7,9}, 10), nine)
    for _, id in ipairs(nine) do
        assert(closedGoals[id] == before[id] and noProphet[id] == before[id], "preserve both Culture seats")
    end
    local disabled = world("strong")
    disabled.off.VICTORY_DIPLOMATIC = true
    local counts = deal(disabled, all)
    assert(counts.tourist == 1 and counts.moonshot == 4)
    local barred = world("mixed")
    barred.blocked[1] = {TraitType="BLOCK", GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET"}
    counts, seats = deal(barred, {1,2})
    assert(seats[2] == "holy" and seats[1] == "tourist")
    local saved = world("strong")
    saved.players[2].IsAlive, saved.players[2].WasEverAlive = constant(false), constant(true)
    saved.players[2].properties.CivvisRivalsMemory1 = "holy|siege|48|2"
    saved.players[4].properties.CivvisRivalsMemory1 = "tourist|moonshot|38|0"
    counts, seats = deal(saved, {5,1,2,3,4})
    assert(seats[1] == "tourist" and seats[2] == "siege" and seats[4] == "moonshot")
    local only = world("split")
    only.players[1].properties.CivvisRivalsMemory1 = "siege|holy|45|3"
    assert(only.env.ExposedMembers.CivvisRivalsAgent(1, {1}) == "holy", "existing religion survives a reload")
end

local h = world()
do
    h:start(0)
    local saved = assert(h.properties.CivvisRivalsSite1, "a direct start has no menu value")
    h.turn = 52
    h:load()
    assert(h.env.ExposedMembers.CivvisRivalsSite() == saved, "direct start reload")
    local older = world()
    older.turn = 52
    older:start(1)
    assert(not older.properties.CivvisRivalsSite1 and not older.env.ExposedMembers.CivvisRivalsSite())
end

-- Reference draws from strategies::table. The numbers are rank positions
-- so a new Elo file can change the order without changing the shuffle.
do
    local row = world("site")
    local config = {enabled={moonshot=true, holy=true, siege=true, swing=true, tourist=true, tally=true}}
    local function check(seed, positions)
        config.seed = seed
        local order = {}
        for i=1,#positions do order[i] = i end
        local dealt = row.siteTable(config, order, constant(false))
        for i,index in ipairs(positions) do assert(dealt[i] == row.siteRanks[index], seed .. "/" .. i) end
    end
    check(0, {1})
    check(1, {1,9})
    check(7, {9,8,3,1,2})
    check(4294967295, {3,1,9,4,2,7,5})
    local get = row.env.ExposedMembers.CivvisRivalsSite
    local saved = get()
    assert(saved:match("^1=%a+,2=%a+,3=%a+,4=%a+,5=%a+$"), saved)
    for id, name in saved:gmatch("(%d+)=(%a+)") do
        assert(row.env.ExposedMembers.CivvisRivalsAgent(tonumber(id)) == name, saved)
    end
    assert(not row.properties.CivvisRivalsSite1, "a read must never write")
    row:start(0)
    assert(row.properties.CivvisRivalsSite1 == saved, "persist even when the app takes all rivals")
    for seat, key in saved:gmatch("(%d+)=(%a+)") do
        local id = tonumber(seat)
        row:start(id)
        assert(row.players[id].properties.CivvisRivalsMemory1:match("^"..key.."|"), "wrong opening for "..key)
    end
    row:load()
    row.siteRanks[1], row.siteRanks[2] = row.siteRanks[2], row.siteRanks[1]
    assert(row.env.ExposedMembers.CivvisRivalsSite() == saved, "an update must not deal again")
    local order = {1,3,6,8,10,11,12,13,14,17,22}
    local hand, deal = row.siteTable(config, order, function(id) return id == 1 end, "1=holy,3=siege")
    assert(hand[1] == "siege" and hand[3] == "holy", deal)
    for _, id in ipairs(order) do assert(hand[id], "missing a large table rival") end
    config.enabled = {}
    local fallback = row.siteTable(config, order, constant(true), deal)
    for _, id in ipairs(order) do assert(fallback[id] == "jack" or fallback[id] == "forward" or fallback[id] == "foundry") end
    assert(not world("firaxis").env.ExposedMembers.CivvisRivalsSite)
    assert(not world("site",true,false,1).env.ExposedMembers.CivvisRivalsSite)
end

-- Jack and Forward choose an opening by computer order, not by
-- military score on turn one. The selected strategy remains adaptive.
do
    for _, key in ipairs({"jack", "forward"}) do
        local row = world(key)
        for id, lane in ipairs({"tourist", "tourist", "tourist", "holy", "swing"}) do
            row:start(id)
            local memory = row.players[id].properties.CivvisRivalsMemory1
            assert(memory:match("^jack|"..lane.."|"), memory)
        end
    end
    local function opening(majors, after, difficulty, era, enabled, age, limit)
        return h.adaptiveOpening({mode="jack", originalMajors=majors, seats=majors-1, seat=majors-2-after,
            difficulty=difficulty, era=era, enabled=enabled, age=age or 0, turnLimit=limit or 500,
            canFound=true, scoreEnabled=true})
    end
    local all = {holy=true, swing=true, moonshot=true, tourist=true, siege=true}
    assert(opening(3,1,4,0,all) == "swing" and opening(3,1,5,0,all) == "tourist")
    assert(opening(4,1,5,0,all) == "swing" and opening(4,1,6,0,all) == "tourist")
    assert(opening(4,2,7,2,all) == "swing" and opening(2,0,7,0,all) == "swing")
    assert(opening(6,0,4,0,{holy=true,tourist=true}) == "holy")
    assert(opening(6,2,4,0,{moonshot=true}) == "moonshot")
    assert(not opening(6,0,4,0,all,50) and not opening(6,0,4,0,all,0,399))
end

h = world("mixed")
assert(#h.conditions == count)
for i,key in ipairs(h.conditions) do assert(ids[key] == i) end
for _, id in ipairs({0,6,9}) do
    h:start(id)
    for key in pairs(ids) do assert(not h:active(id,key), "human, minor or unknown") end
end
assert(not h:active(1,"GUARD"))
assert(not h.env.GameEvents.CivvisRivalsActive(1,999))
do
    -- The game asks about every strategy. A cached no needs no player
    -- calls. A cached yes must still yield to the app or a human immediately.
    local row, reads = world(), 0
    assert(not row:active(1,"GUARD"))
    local alive = row.p.IsAlive
    row.p.IsAlive = function(...) reads = reads + 1 return alive(...) end
    assert(not row:active(1,"GUARD") and reads == 0)
    assert(row:active(1,"WORKS") and reads == 1)
    row.env.ExposedMembers.CivvisAiFixRest = ",2,"
    assert(not row:active(1,"WORKS"))
    row:start(1)
    assert(next(row.p.properties) == nil)
    row.env.ExposedMembers.CivvisAiFixRest = nil
    row.p.IsHuman = constant(true)
    assert(not row:active(1,"WORKS"))
    row.p.IsHuman = constant(false)
    assert(row:active(1,"WORKS"))
    row.turn, reads = row.turn + 1, 0
    assert(not row:active(1,"GUARD") and reads > 0)
end
-- How a rival stands: none of these is an objective.
local standing = {WORKS = true, PEACE = true, CALM = true, FULL = true, WARY = true, SHRINES = true, STAGES = true, CAMPS = true}
local seen = {}
for id=1,5 do
    h:start(id)
    local active = 0
    for key in pairs(ids) do
        if not standing[key] and h:active(id,key) then
            assert(not seen[key], "duplicate opening "..key)
            seen[key], active = true, active+1
        end
    end
    assert(active==1, "one primary objective before founding")
    assert(h:active(id,"WORKS"), "production comes first under every plan")
end
assert(seen.FOUND and seen.STAGE and seen.ENVOYS and seen.CAMPUS and seen.MUSTER)
assert(not world("holy",true,false):active(1,"FOUND"), "unrecognized multiplayer mode")
assert(world("holy",true,true):active(1,"FOUND"), "local Hot Seat AI")
assert(world("holy"):active(1,"FOUND"))
-- Hot Seat starts with two people and four computers. A mode switch must
-- never turn on decisions for a person, a Firaxis seat or an unknown game.
local function checkHotSeat()
    for _, mode in ipairs({"mixed", "split", "firaxis"}) do
        for _, hotseat in ipairs({true, false}) do
            local row = world(mode, true, hotseat)
            row.players[1].IsHuman = constant(true)
            for id = 0, 5 do
                row:start(id)
                local expected = hotseat and id >= 2 and (mode == "mixed" or (mode == "split" and id % 2 == 0))
                assert(row:active(id, "WORKS") == expected)
                assert((next(row.players[id].properties) ~= nil) == expected)
            end
        end
    end
    local unknown = world("mixed", true, false)
    unknown.env.GameConfiguration.GetValue = function() return nil end
    unknown:load()
    unknown:start(1)
    assert(not unknown:active(1, "WORKS") and next(unknown.p.properties) == nil)
end
checkHotSeat()
-- Autoplay can take the human seat between the opening grants and
-- the first strategy request. It must not move any opponent to the
-- other half of a split or add an extra CIVVIS seat to a mixed game.
do
    for _, mode in ipairs({"split", "mixed", "strong", "firaxis"}) do
        for _, person in ipairs({0, 3}) do
            local row = world(mode, false, false, nil, person)
            row.env.LuaEvents.NewGameInitialized()
            row.players[person].IsHuman = constant(false)
            row.env.LuaEvents.NewGameInitialized() -- A second callback must not deal the seats again.
            local computer = 0
            for id=0,5 do
                if id~=person then computer = computer + 1 end
                local plays = id~=person and mode~="firaxis" and (mode~="split" or computer%2==1)
                local signed = false
                for key in pairs(ids) do if row:active(id,key) then signed = true end end
                assert(signed==plays, mode.." autoplay seat "..person.." changed strategy at "..id)
                row:start(id)
                assert((row.players[id].properties.CivvisRivalsMemory1~=nil)==plays)
            end
        end
    end
end
-- The same Computer seats play at every native difficulty. Neither choosing
-- a strategy nor switching it off may write the game's handicap or slot type.
local function checkPicker()
    for _, level in ipairs({"SETTLER","CHIEFTAIN","WARLORD","PRINCE","KING","EMPEROR","IMMORTAL","DEITY"}) do
        for _, mode in ipairs({"mixed","firaxis","split"}) do
            local row = world(mode)
            row.difficulty = "DIFFICULTY_" .. level
            row.open = true
            row:load()
            for id=0,6 do
                row:start(id)
                local signed = false
                for key in pairs(ids) do if row:active(id,key) then signed = true end end
                local plays = id>0 and id<6 and (mode=="mixed" or (mode=="split" and id%2==1))
                assert(signed==plays, mode.." at "..level.." slot "..id)
                local props = row.players[id].properties
                if plays then
                    assert(props.CivvisRivalsMemory1 and props.CivvisRivalsHistory1)
                    if mode=="mixed" then
                        assert(props.CivvisRivalsMemory1==h.players[id].properties.CivvisRivalsMemory1,
                            "keep the Play Now mix at "..level)
                    end
                else
                    assert(next(props)==nil, "untouched computer, human or city-state")
                end
            end
            if mode=="firaxis" then
                row.env.GameEvents.BuildingConstructed(1,1,2)
                assert(next(row.properties)==nil)
                -- No Controls or Reports hooks are available. The UI must exit.
                setfenv(assert(loadstring(report,"CivvisReport.lua")),row.env)()
                assert(next(row.env.ExposedMembers)==nil)
            end
            assert(row.env.GameConfiguration.GetValue("GAME_HANDICAP")=="DIFFICULTY_"..level)
        end
    end
    -- Choose by original computer order, even with gaps, other humans,
    -- out-of-order enumeration and a reload after the first computer falls.
    local row = world("split",true,true)
    local p = row.players
    p[1].IsHuman = constant(true)
    row.env.ExposedMembers.CivvisSoloSeats = {[1]=true} -- No leftover Single Player mark counts in Hot Seat.
    row.env.PlayerManager.GetWasEverAliveMajors = constant({p[4],p[0],p[2],p[1],p[5]})
    row.env.PlayerManager.GetAliveMajors = row.env.PlayerManager.GetWasEverAliveMajors
    for _, id in ipairs({1,2,4,5}) do row:start(id) end
    assert(p[2].properties.CivvisRivalsMemory1 and p[5].properties.CivvisRivalsMemory1)
    assert(next(p[1].properties)==nil and next(p[4].properties)==nil)
    p[2].IsAlive=constant(false)
    row.env.PlayerManager.GetAliveMajors=constant({p[0],p[1],p[4],p[5]})
    row:load()
    row:start(4)
    for key in pairs(ids) do assert(not row:active(4,key)) end
    local answered = false
    for key in pairs(ids) do if row:active(5,key) then answered = true end end
    assert(next(p[4].properties)==nil and answered)
    -- A build without the roster helper still knows who started the game.
    row.env.PlayerManager.GetWasEverAliveMajors=nil
    p[3]=nil
    p[2].WasEverAlive=constant(true)
    row:load()
    row:start(4)
    for key in pairs(ids) do assert(not row:active(4,key), "split changed after elimination") end
    assert(next(p[4].properties)==nil)
end
checkPicker()

-- Autoplay can switch the human to a computer after initial units and
-- bonuses but before the first strategy query. The same seats must play
-- both now and in a save made while the switch is in effect.
for _, hotseat in ipairs({false,true}) do
    local row = world("split",hotseat,hotseat)
    row.env.LuaEvents.NewGameInitialized()
    assert(row.properties.CivvisRivalsComputers1 == "1,2,3,4,5")
    row.players[0].IsHuman = constant(false)
    for pass=1,2 do
        for id=0,5 do
            row:start(id)
            assert((row.players[id].properties.CivvisRivalsMemory1 ~= nil) == (id%2 == 1))
            if id%2 == 0 then for key in pairs(ids) do assert(not row:active(id,key)) end end
        end
        row:load()
    end
end

-- A game saved inside an app turn can load without the app. A query
-- before the interface removes the mark must not lock in the wrong lineup.
for _, mode in ipairs({"mixed", "split"}) do
    local row, fresh = world(mode), world(mode)
    row.players[1].IsHuman = constant(true)
    for id=1,5 do assert(not row:active(id, "WORKS")) end
    row.players[1].IsHuman = constant(false)
    row.env.ExposedMembers.CivvisSoloSeats = {}
    for id=1,5 do
        row:start(id)
        fresh:start(id)
        assert(row.players[id].properties.CivvisRivalsMemory1 == fresh.players[id].properties.CivvisRivalsMemory1)
    end
end

-- If only some rivals have an agent, a rival left to the mod can ask
-- for a strategy first. Save each agent's place in the opening rotation.
for _, mode in ipairs({"mixed", "split"}) do
    local row, fresh = world(mode), world(mode)
    local shared = row.env.ExposedMembers
    shared.CivvisSoloSeats = {[1]=true, [3]=true}
    if mode=="mixed" then shared.CivvisSoloSeats[2] = true end
    shared.CivvisAiFixRest = mode=="mixed" and ",4,5," or ",2,4,5,"
    row.players[1].IsHuman = constant(true)
    row:load()
    row.env.LuaEvents.NewGameInitialized()
    for id=1,5 do
        row:start(id)
        if shared.CivvisSoloSeats[id] then
            assert(next(row.players[id].properties)==nil)
        else
            fresh:start(id)
        end
    end
    row.players[1].IsHuman = constant(false)
    shared.CivvisAiFixRest = nil
    row.turn, fresh.turn = 2, 2
    for id=1,5 do
        row:start(id)
        fresh:start(id)
        assert(row.players[id].properties.CivvisRivalsMemory1 == fresh.players[id].properties.CivvisRivalsMemory1)
    end
end

-- The app marks a computer as human for its turn. Ask the first strategy
-- question while the mark is on, then continue without the app.
for _, marked in ipairs({1,3,5}) do
    local row = world("split")
    local shared = row.env.ExposedMembers
    row.players[marked].IsHuman = constant(true)
    if marked==3 then
        -- An early query on load can precede the app's seat list.
        assert(not row:active(2,"WORKS"))
    end
    shared.CivvisSoloSeats = {[1]=true, [3]=true, [5]=true}
    shared.CivvisAiFixRest = ",2,4,"
    for id=1,5 do
        assert(not row:active(id,"WORKS"), "neither the app's turn nor a Firaxis turn belongs to the mod")
    end
    -- One blocked handoff opens only that computer's priorities. Never
    -- let it admit a human seat, a different rival or a Firaxis seat.
    shared.CivvisAiFixRest = ",2,4,"..marked..","
    assert(not row:active(marked,"WORKS"))
    row.players[marked].IsHuman = constant(false)
    for id=0,5 do assert(row:active(id,"WORKS") == (id==marked)) end
    shared.CivvisAiFixRest = ",2,4,"
    assert(not row:active(marked,"WORKS"))
    row.turn = row.turn+1
    for id=1,5 do
        row:start(id)
        assert(next(row.players[id].properties)==nil)
    end
    shared.CivvisAiFixRest = nil
    row.turn = row.turn+1
    for id=0,6 do
        row:start(id)
        local expected = id==1 or id==3 or id==5
        assert((row.players[id].properties.CivvisRivalsMemory1~=nil)==expected, "split changed on fallback")
    end
end

-- A leader who cannot earn a Prophet should not turn five different
-- specialties into two copies of one opening and no religion opponent.
local function checkMixedOpenings()
    for blocked=1,5 do
        for seed=-5,5 do
            local row=world("mixed")
            local get=row.env.GameConfiguration.GetValue
            row.env.GameConfiguration.GetValue=function(key)
                if key=="GAME_SYNC_RANDOM_SEED" then return seed end
                return get(key)
            end
            row.info.LeaderTraits=rows({{LeaderType="L"..blocked,TraitType="BLOCK"}})
            row.blocked[1]={GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET",TraitType="BLOCK"}
            local dealt={}
            for _,id in ipairs({4,2,3,5,1}) do
                row:start(id)
                local opening=row.players[id].properties.CivvisRivalsMemory1:match("^(%a+)|")
                assert(id~=blocked or opening~="holy", "ineligible founder")
                assert(not dealt[opening], "duplicate "..opening.." with a restricted leader")
                dealt[opening]=true
            end
            assert(dealt.tally == (seed % 2 == 1 and true or nil))
            if not dealt.tally then
                assert(dealt.holy and dealt.tourist and dealt.moonshot and dealt.swing and dealt.siege)
            end
        end
    end
end
checkMixedOpenings()

-- With two opponents and no possible religion opening, both remaining
-- specialist victories should be represented, including in a late start.
local function checkClosedRace()
    for _,reason in ipairs({"era","exclusions","slots","prophets"}) do
        local row=world("mixed")
        row.off.VICTORY_CONQUEST,row.off.VICTORY_DIPLOMATIC=true,true
        row.env.PlayerManager.GetAliveMajors=constant({row.players[0],row.players[1],row.players[2]})
        if reason=="era" then
            for id=1,2 do row.players[id].GetEra=constant(4) end
        elseif reason=="exclusions" then
            row.info.LeaderTraits[2]={LeaderType="L2",TraitType="BLOCK"}
            row.blocked[1]={GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET",TraitType="BLOCK"}
        elseif reason=="slots" then
            row.faiths={{Religion=1,Founder=3},{Religion=2,Founder=4}}
        else
            row.info.GreatPersonIndividuals={[1]={GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET"}}
            row.env.Game.GetGreatPeople=constant({
                GetTimeline=constant({{Individual=1,Claimant=4}}),CanRecruitPerson=constant(false)})
        end
        row:start(1)
        row:start(2)
        local seen={}
        for id=1,2 do
            local opening=row.players[id].properties.CivvisRivalsMemory1:match("^(%a+)|")
            seen[opening]=true
        end
        assert(seen.tourist and seen.moonshot,"lost specialty when religion unavailable: "..reason)
    end
end
checkClosedRace()

local blocked = world("holy")
blocked.blocked[1]={GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET",TraitType="BLOCK"}
assert(not blocked:active(1,"FOUND"))
local holy = world("holy")
holy.faiths={{Religion=0,Founder=1},{Religion=1,Founder=3}}
assert(holy:active(1,"FOUND"), "a pantheon takes no slot")
holy.faiths[3]={Religion=2,Founder=2}
holy:next()
assert(not holy:active(1,"FOUND"), "the last slot closes even in a committed opening")
holy = world("holy")
holy:start(1)
holy.faiths={{Religion=1,Founder=3},{Religion=2,Founder=1}}
holy:next()
assert(holy:active(1,"TEMPLE"))
local city = holy:addCity()
city.GetBuildings=constant({HasBuilding=function(_,i) return i==4 end})
city.GetReligion=constant({GetMajorityReligion=constant(1)})
holy.p.districts={{GetType=constant(2)}}
holy:next()
assert(holy:active(1,"SPREAD") and holy:active(1,"DENY_FAITH"), "its own city lost: more of the units that win it back")
city.GetReligion=constant({GetMajorityReligion=constant(2)})
holy:next()
assert(holy:active(1,"SPREAD") and not holy:active(1,"DENY_FAITH"), "safe at home, it spreads")
city.GetReligion=constant({GetMajorityReligion=constant(1)})
holy:next()
assert(holy.observe(1,2).sites==1)

local moon = world("moonshot")
moon:addCity()
assert(moon:active(1,"EXPAND"))
moon:addCity()
moon:next()
assert(moon:active(1,"EXPAND"), "two cities long before it can write: no Campus to wait for yet")
moon.p.districts={{GetType=constant(1), IsComplete=constant(false)}}
moon:next()
assert(not moon:active(1,"EXPAND") and moon:active(1,"CAMPUS"), "its first Campus is being built")
moon.p.districts={{GetType=constant(3),GetDamage=constant(0)},{GetType=constant(1),IsComplete=constant(true)}}
moon:next()
assert(moon:active(1,"EXPAND"), "it stands")
moon.p.districts[2].IsPillaged=constant(true)
moon:next()
assert(moon:active(1,"EXPAND"), "a pillaged Campus is not a first one")
moon.p.districts[3]={GetType=constant(1),IsComplete=constant(false)}
moon:next()
assert(moon:active(1,"EXPAND"), "nor is a second one")
moon.p.districts={moon.p.districts[3],moon.p.districts[2]}
moon:next()
assert(moon:active(1,"EXPAND"), "in any order")
moon:addCity(123)
moon.p.districts={{GetType=constant(1)},{GetType=constant(1)}}
moon:next()
assert(moon:active(1,"INDUSTRY") and not moon:active(1,"EXPAND"))
moon.p.tech.HasTech=function(_,i) return i==7 end
moon:next()
assert(moon:active(1,"PORT") and not moon:active(1,"LAUNCH"))
moon.info.Districts[4]={DistrictType="DISTRICT_SPACEPORT"}
moon.p.districts[4]={GetType=constant(4),IsComplete=constant(false)}
moon.p.districts[3]={GetType=constant(3),GetDamage=constant(0)}
moon:next()
assert(moon:active(1,"PORT"), "an unfinished Spaceport cannot launch")
moon.p.districts[4].IsComplete=constant(true)
moon:next()
assert(moon:active(1,"LAUNCH") and not moon:active(1,"PORT"))
moon.p.districts[4].IsPillaged=constant(true)
moon:next()
assert(moon:active(1,"PORT"), "a sabotaged Spaceport needs repair")
moon.p.districts[4].IsPillaged=constant(false)
moon.p.districts[3]={GetType=constant(3),GetDamage=constant(30)}
moon:next()
assert(moon:active(1,"GUARD") and not moon:active(1,"LAUNCH"))
assert(moon:active(1,"WORKS"), "and under attack")
moon.p.districts[3].GetDamage=constant(0)
moon:load()
moon:next()
assert(moon:active(1,"GUARD"),"memory survives loading")
moon.turn=moon.turn+3
assert(moon:active(1,"LAUNCH") and not moon:active(1,"GUARD"))

local swing=world("swing")
local harbor=swing:addCity()
swing:addCity() swing:addCity()
swing.p.stats.GetDiplomaticVictoryPoints=constant(16)
swing.info.Civics.CIVIC_CIVIL_ENGINEERING={Index=1}
swing.p.culture.HasCivic=constant(true)
assert(not swing:active(1,"STATUE"), "the coast alone does not qualify a city")
harbor.GetBuildQueue=constant({CanProduce=function(_,hash,exclusion,results)
    assert(hash==202 and exclusion==false and results==true)
    return true
end})
swing:next()
assert(swing:active(1,"STATUE"))
swing.env.GameEvents.BuildingConstructed(3,11,2)
swing:next()
assert(not swing:active(1,"STATUE"))
local score=world("swing")
score.off=setmetatable({}, {__index=constant(true)})
assert(score:active(1,"SCORE"))
local duel=world("jack")
duel.players[2].GetStats=function() error("read an unmet opponent") end
duel.p.met[3]=true
duel.players[3].stats.GetNumProjectsAdvanced=constant(1)
assert(duel:active(1,"DENY_SPACE"))
local scans=0
duel.env.ExposedMembers.CivvisRivalsObserve=function(id, religion)
    scans=scans+1
    return duel.observe(id,religion)
end
duel:next()
for key in pairs(ids) do duel:active(1,key) end
assert(scans==1, "one observation across every SQL callback")

-- A plan that fails leaves the same record as an order that fails. A condition only
-- reads, so the start of the turn writes it, once.
do
    local row, said = world("jack"), {}
    local kept = row.p.properties
    row.env.print=function(...) said[#said+1]=table.concat({...}," ") end
    row.env.ExposedMembers.CivvisRivalsObserve=function() error("no such look\nstack traceback: ...") end
    assert(row:active(1,"SCORE") or row:active(1,"CAMPUS") or row:active(1,"FOUND") or row:active(1,"WORKS"))
    assert(kept.CivvisRivalsFault1==nil and #said==0,"a condition writes nothing")
    row:start(1)
    assert(kept.CivvisRivalsFault1:match("^%d+: could not observe from the interface: [^\n]*no such look$"),kept.CivvisRivalsFault1)
    assert(kept.CivvisRivalsMemory1,"it plans from what the game script sees")
    row:start(1)
    assert(#said==1,"said once a turn")
    row.env.ExposedMembers.CivvisRivalsObserve=function() return {} end
    row:next()
    assert(kept.CivvisRivalsFault1:match("^%d+: could not plan: "),kept.CivvisRivalsFault1)
    assert(#said==2 and said[2]:find("could not plan 1",1,true))
end

-- A rival's cities get their orders once a turn, from the interface, with its plan.
do
    local row, calls = world("jack"), {}
    row.env.ExposedMembers.CivvisRivalsCities=function(id, lane, job, support)
        assert(row.plan and type(lane)=="string" and type(job)=="string")
        assert(support==nil or type(support)=="string")
        calls[#calls+1]=id
    end
    row:start(0)
    assert(#calls==0, "never a human player")
    row:start(1)
    assert(#calls==1 and calls[1]==1)
    row:next()
    assert(#calls==2)
    local said={}
    row.env.print=function(...) said[#said+1]=table.concat({...}," ") end
    row.env.ExposedMembers.CivvisRivalsCities=function() error("no such city") end
    row:next()
    assert(#said==1 and said[1]:find("could not direct cities 1",1,true))
end

-- A rival's cards are looked at once a turn, by the interface, during its turn.
do
    local row, calls = world("jack"), {}
    row.env.ExposedMembers.CivvisRivalsCards=function(id) calls[#calls+1]=id end
    row:start(0)
    assert(#calls==0, "never a human player")
    row:start(1)
    assert(#calls==1 and calls[1]==1)
    local said={}
    row.env.print=function(...) said[#said+1]=table.concat({...}," ") end
    row.env.ExposedMembers.CivvisRivalsCards=function() error("no such card") end
    row:next()
    assert(#said==1 and said[1]:find("could not choose cards 1",1,true))
end

local function raceWarnings()
    local row=world("moonshot")
    row.p.met[3]=true
    local other=row.players[3]
    other.stats.GetNumProjectsAdvanced=constant(1)
    assert(row:active(1,"DENY_SPACE"))
    row.info.Units[4]={UnitType="UNIT_SPY"}
    row.p.units={{GetType=constant(4)},{GetType=constant(4)}}
    row:next()
    assert(not row:active(1,"DENY_SPACE"),"two spies are already available")
    other.stats.GetDiplomaticVictoryPoints=constant(16)
    row.p.culture.GetStaycationers=constant(99)
    other.culture.GetTouristsTo=constant(75)
    row:next()
    assert(row:active(1,"DENY_VOTE") and not row:active(1,"DENY_TOUR"))
    local bands=row.windows.continents6
    assert(bands.tourist.early < bands.swing.early)
    row.turn=1+2*bands.tourist.early
    assert(row:active(1,"DENY_TOUR") and not row:active(1,"DENY_VOTE"),"clock changes a close race")
    row.p.met[4]=true
    row.players[4].culture.GetStaycationers=constant(200)
    row:next()
    assert(row:active(1,"DENY_VOTE"),"a stronger defender raises the visitor target")
    row.info.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION={Index=10}
    row.p.units={}
    row:next()
    assert(row:active(1,"DENY_SPACE"),"an actual launch is urgent")
end
raceWarnings()

local function teamWarnings()
    local row=world("moonshot",true,true)
    local partner=row.players[0] -- human teammate in Hot Seat
    row.p.met[0]=true
    row.p.GetTeam,partner.GetTeam=constant(0),constant(0)
    row.p.culture.GetStaycationers=constant(99)
    row.p.stats.GetMilitaryStrength=constant(200)
    row.p.CanDeclareWarOn=constant(true)
    partner.stats.GetMilitaryStrength=constant(50)
    partner.stats.GetNumProjectsAdvanced=constant(1)
    partner.stats.GetDiplomaticVictoryPoints=constant(19)
    partner.culture.GetTouristsTo=constant(90)
    partner.GetReligion=constant({GetReligionTypeCreated=constant(2)})
    row.faiths={{Religion=1,Founder=1},{Religion=2,Founder=0}}
    local city=row:addCity()
    city.GetReligion=constant({GetMajorityReligion=constant(2)})
    local unseen=0
    row.players[2].GetTeam=function() unseen=unseen+1 return 0 end
    for _,key in ipairs({"DENY_SPACE","DENY_VOTE","DENY_TOUR","DENY_FAITH"}) do
        assert(not row:active(1,key),"a teammate triggered "..key)
    end
    assert(not row.observe(1,1).advantage and unseen==0)
    partner.GetTeam=constant(3)
    row:next()
    assert(row:active(1,"DENY_TOUR"),"a rival can still trigger a counter")
    local observed=row.observe(1,1)
    assert(observed.rivalSpace and observed.rivalTour==0.9 and observed.conversionRisk)
    partner.culture.GetTouristsTo=constant(0)
    row:next()
    assert(row:active(1,"DENY_VOTE"),"a met opponent can threaten another victory")
    for _=1,5 do row:addCity() end
    assert(row.observe(1,1).conversionRisk,"one city in six")
    row:addCity()
    assert(not row.observe(1,1).conversionRisk,"one in seven")
    city.GetReligion=constant({GetMajorityReligion=constant(0)})
    assert(not row.observe(1,1).conversionRisk,"a pantheon is not a rival religion")
    row.p.GetTeam,partner.GetTeam=constant(-1),constant(-1)
    assert(row.observe(1,1).rivalSpace,"unassigned seats are independent")
end
teamWarnings()

local function cultureTargets()
    local row=world("moonshot")
    local a,b=row.players[3],row.players[4]
    row.p.met[3],row.p.met[4]=true,true
    row.p.culture.GetStaycationers=constant(99)
    a.culture.GetTouristsTo=constant(92)
    b.culture.GetStaycationers=constant(199)
    b.culture.GetTouristsTo=constant(82)
    -- 82 of 100 is a closer race than 92 of 200. No team API required.
    assert(row.observe(1,nil).rivalTour==0.82 and row:active(1,"DENY_TOUR"))
    a.GetTeam,b.GetTeam=constant(2),constant(2)
    assert(row.observe(1,nil).rivalTour==0.92,"a rival's teammate cannot raise its target")
    row.p.GetTeam,b.GetTeam=constant(0),constant(0)
    assert(not row.observe(1,nil).rivalTour,"a teammate can defend against a visiting rival")
    row.p.culture.GetStaycationers=constant(199)
    row.p.GetTeam=constant(1)
    assert(not row.observe(1,nil).rivalTour,"equal domestic leaders both face the full target")
    row.p.met[4]=false
    row.p.culture.GetStaycationers=constant(99)
    assert(row.observe(1,nil).rivalTour==0.92,"unmet teams cannot block a known threat")
end
cultureTargets()

local function spaceMilestones()
    local row = world("moonshot")
    row.p.tech.HasTech = function(_, i) return i <= row.tech end
    row.p.stats.GetNumProjectsAdvanced = function(_, i) return i <= row.project and 1 or 0 end
    row.info.Technologies.TECH_SATELLITES = {Index=8}
    row.info.Technologies.TECH_NANOTECHNOLOGY = {Index=9}
    row.info.Technologies.TECH_SMART_MATERIALS = {Index=10}
    row.info.Technologies.TECH_OFFWORLD_MISSION = {Index=11}
    row.info.Projects.PROJECT_LAUNCH_EARTH_SATELLITE = {Index=8}
    row.info.Projects.PROJECT_LAUNCH_MARS_BASE = {Index=10}
    row.info.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION = {Index=11}
    local cards
    row.env.ExposedMembers.CivvisRivalsCards = function(id, job) if id == 1 then cards = job end end
    row.info.Districts[4] = {DistrictType="DISTRICT_SPACEPORT"}
    row.p.districts = {{GetType=constant(4)}}
    row:addCity()
    row.p.met[3] = true
    row.players[3].stats.GetNumProjectsAdvanced = constant(1)
    for i=8,11 do
        row.tech, row.project = i-1,i
        row:next()
        assert(row:active(1,"RESEARCH") and not row:active(1,"DENY_SPACE"))
        assert(cards == "RESEARCH")
        assert(not row:active(1,"LASER") and not row:active(1,"LAUNCH"))
        row.tech = i
        row:next()
        assert(row:active(1,i==11 and "LASER" or "LAUNCH") and not row:active(1,"RESEARCH"))
        assert(cards == (i==11 and "LASER" or "LAUNCH"))
    end
    row.p.stats.GetDiplomaticVictoryPoints=constant(18)
    row:addCity(202)
    row:load()
    row:next()
    assert(row:active(1,"LASER") and not row:active(1,"STATUE"), "keep the expedition moving")
    row.off.VICTORY_TECHNOLOGY=true
    row:load()
    row:next()
    assert(row:active(1,"STATUE") and not row:active(1,"LASER"))
    row.off.VICTORY_TECHNOLOGY=nil
    row.info.Projects.PROJECT_LAUNCH_MARS_BASE=nil
    row.info.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION=nil
    row.p.stats.GetDiplomaticVictoryPoints=constant(0)
    row.p.properties={}
    row.project, row.tech=9,8
    row:load()
    row:next()
    assert(row:active(1,"LAUNCH"), "earlier rulesets can pursue separate Mars modules")
end
spaceMilestones()

-- Isolationism prevents training a Settler. Keep the victory plan, prefer
-- an available trade route, then resume expansion when the policy comes out.
do
    local row = world("tourist")
    row:addCity()
    row:addCity()
    row.p.cities[2].GetBuildQueue = constant({GetUnitCost=constant(65)})
    row.p.GetTrade = constant({GetOutgoingRouteCapacity=constant(1)})
    row.info.Policies = {POLICY_ISOLATIONISM={Index=0}}
    local active, calls = true, 0
    function row.p.culture:IsPolicyActive(index)
        calls = calls + 1
        return active and index == 0
    end
    assert(not row:active(1,"EXPAND") and row:active(1,"TRADE"),"Isolationism bars Settlers")
    assert(row:active(1,"STAGE") and calls == 1,"check once per plan")
    local blocked = row.observe(1)
    assert(not blocked.canSettle and not blocked.settlerCost,"do not scout sites for a prohibited unit")
    active = false
    row:next()
    assert(row:active(1,"EXPAND") and not row:active(1,"TRADE"),"the card came out")
    assert(row.observe(1).settlerCost == 65)
    row.p.culture.IsPolicyActive = function() error("not available") end
    row:next()
    assert(row:active(1,"EXPAND"),"the policy query failed")
    row.p.culture.IsPolicyActive = nil
    row:next()
    assert(row:active(1,"EXPAND"),"no policy query")
    row.p.culture.IsPolicyActive = constant(true)
    row.info.Policies = {}
    row:next()
    assert(row:active(1,"EXPAND"),"ruleset without Isolationism")
end

local function availableCapacity()
    local row = world("tourist")
    row.turn=140
    row:addCity(124)
    row.p.GetTrade=constant({GetOutgoingRouteCapacity=constant(2),GetNumOutgoingRoutes=constant(1)})
    assert(not row:active(1,"TRADE"), "a trader is already being built")
    row.p.GetTrade=constant({GetOutgoingRouteCapacity=constant(3),GetNumOutgoingRoutes=constant(1)})
    row:next()
    assert(row:active(1,"TRADE"))
    row.info.Units[4]={UnitType="UNIT_TRADER"}
    for i=1,2 do row.p.units[i]={GetUnitType=constant(4)} end
    row:next()
    assert(not row:active(1,"TRADE"), "idle traders can fill routes")
    row.p.met[3]=true
    row.players[3].stats.GetNumProjectsAdvanced=constant(1)
    row.p.GetSpyCapacity=constant(0)
    row:next()
    assert(not row:active(1,"DENY_SPACE"))
    row.p.GetSpyCapacity=constant(1)
    row:next()
    assert(row:active(1,"DENY_SPACE"))
    row.p.GetNumSpiesOffMap=constant(1)
    row:next()
    assert(not row:active(1,"DENY_SPACE"), "traveling spies still count")
    row.p.GetNumSpiesOffMap=constant(0)
    row:addCity(125)
    row:next()
    assert(not row:active(1,"DENY_SPACE"), "do not double up on spy training")
end
availableCapacity()

local function spyMenus()
    local row=world("moonshot")
    row.turn=146
    row.p.met[3]=true
    row.players[3].stats.GetNumProjectsAdvanced=constant(1)
    row.p.GetSpyCapacity=constant(2)
    row.p.GetTrade=constant({GetOutgoingRouteCapacity=constant(1),GetNumOutgoingRoutes=constant(0)})
    row.env.MilitaryFormationTypes={STANDARD_MILITARY_FORMATION=0}
    local first,second=row:addCity():GetBuildQueue(),row:addCity():GetBuildQueue()
    local checks,wrong=0,0
    local function menu(listed,ready)
        return function(_,params,exclude,results)
            checks=checks+1
            if type(params)~="table" or params.UnitType~=125 or params.MilitaryFormationType~=0
                or (exclude and results~=nil) or (not exclude and (not listed or results~=true)) then
                wrong=wrong+1
            end
            if exclude then return listed end
            return ready,{}
        end
    end
    first.CanProduce=menu(false,false)
    second.CanProduce=menu(true,false)
    assert(not row:active(1,"DENY_SPACE") and row:active(1,"TRADE"), "no city can start a Spy")
    assert(checks==3 and wrong==0, "check listing and availability once, using standard formation")
    second.CanProduce=menu(true,true)
    row:next()
    assert(row:active(1,"DENY_SPACE"), "the second city can now train a Spy")
    second.CanProduce=function() error("no menu data") end
    row:next()
    assert(row:active(1,"DENY_SPACE"), "one missing menu is not an explicit refusal")
    second.CanProduce=menu(true,false)
    row.env.MilitaryFormationTypes={STANDARD_FORMATION=0}
    row:next()
    assert(not row:active(1,"DENY_SPACE") and wrong==0, "alternate formation spelling")
    local before=checks
    row.env.MilitaryFormationTypes=nil
    row:next()
    assert(row:active(1,"DENY_SPACE") and checks==before, "missing formation keeps the fallback")
    row.env.MilitaryFormationTypes={STANDARD_FORMATION=0}
    row.p.GetNumSpiesOffMap=constant(2)
    row:next()
    assert(not row:active(1,"DENY_SPACE") and checks==before, "no menu queries with a full corps")
    row.p.GetNumSpiesOffMap=constant(0)
    row.off.VICTORY_TECHNOLOGY=true
    row:load()
    row:next()
    assert(not row:active(1,"DENY_SPACE") and checks==before, "science victory disabled")
end
spyMenus()

local function recruitableProphet()
    local row=world("holy")
    local people={GetTimeline=constant({{Individual=1},{Individual=2,Claimant=1}})}
    row.env.Game.GetGreatPeople=constant(people)
    row.info.GreatPersonIndividuals={
        {GreatPersonClassType="GREAT_PERSON_CLASS_SCIENTIST"},
        {GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET"},
    }
    people.CanRecruitPerson=function(_,id,i) return id==1 and i==2 end
    assert(row:active(1,"FOUND"), "the Prophet is still recruitable")
    people.CanRecruitPerson=constant(false)
    row:next()
    assert(not row:active(1,"FOUND"), "all Prophets have been claimed")
    local owner=world("holy")
    owner.p.units={{GetUnitType=constant(3)}}
    assert(owner:active(1,"TEMPLE") and not owner:active(1,"FOUND"), "own Prophet needs a site")
end
recruitableProphet()

local function localDefense()
    local row = world("moonshot")
    -- The observer catches game API failures. Record forbidden reads outside
    -- that protected call so a caught error still fails the test.
    local forbidden = 0
    local function forbiddenRead(message)
        forbidden = forbidden + 1
        error(message)
    end
    row:addCity()
    row:addCity() -- same coordinates deliberately overlap both rings
    row.p.met[3], row.p.atWar[3] = true, true
    row.p.stats.GetMilitaryStrength=constant(20)
    row.players[3].stats.GetMilitaryStrength=constant(100)
    row.players[3].GetUnits=function() forbiddenRead("foreign list inspected") end
    row.info.Units[4]={UnitType="UNIT_WARRIOR",Domain="DOMAIN_LAND",Combat=20}
    row.info.Units[5]={UnitType="UNIT_SCOUT",Domain="DOMAIN_LAND",Combat=10,PromotionClass="PROMOTION_CLASS_RECON"}
    local directions={{1,0},{1,-1},{0,-1},{-1,0},{-1,1},{0,1}}
    local lookups, visible, detected, at, occupant = 0, false, false, {}, {}
    local plots, coordinates = 0, 0
    row.env.Map.GetPlot=function(x,y)
        return {GetX=constant(x),GetY=constant(y),IsCoastalLand=constant(true)}
    end
    row.env.Map.GetAdjacentPlot=function(x,y,i)
        local dir=directions[i+1]
        plots = plots + 1
        return {GetX=function() coordinates = coordinates + 1 return x+dir[1] end,
            GetY=function() coordinates = coordinates + 1 return y+dir[2] end}
    end
    row.env.PlayersVisibility={[1]={
        IsVisible=function(_,x,y) return visible and at[x..","..y] or false end,
        IsUnitVisible=function(_,u) return detected end,
    }}
    row.env.Units={GetUnitsInPlot=function(plot)
        local key=plot:GetX()..","..plot:GetY()
        lookups=lookups+1
        if not (visible and at[key]) then forbiddenRead("a hidden tile was inspected") end
        return occupant[key]
    end}
    local function place(x,y,owner,t)
        local key=x..","..y
        at[key]=true
        occupant[key]={{GetOwner=function()
            if not detected then forbiddenRead("an undetected owner was inspected") end
            return owner
        end,GetUnitType=function()
            if not detected then forbiddenRead("an undetected unit was inspected") end
            return t
        end}}
        return occupant[key][1]
    end
    place(3,1,3,4)
    assert(row:active(1,"SCREEN") and row:active(1,"CAMPUS") and lookups==0)
    assert(plots > 0 and coordinates == plots * 2, "one coordinate pair per plot, including the third ring")
    local first = plots
    visible=true
    row:next()
    assert(row:active(1,"SCREEN") and not row:active(1,"GUARD") and lookups==2)
    detected=true
    row:next()
    assert(row:active(1,"GUARD") and not row:active(1,"CAMPUS"), "threat before the breach")
    assert(plots == first, "reuse the rings, never the visibility or the units")
    at={}
    row.turn=row.turn+4
    assert(row:active(1,"CAMPUS") and row:active(1,"SCREEN"), "a distant war cannot freeze research")
    place(4,1,3,4)
    row:next()
    assert(row:active(1,"GUARD"), "a stronger opponent approaches in the third ring")
    at={}
    row.turn=row.turn+2
    assert(row:active(1,"SCREEN"))
    row.p.atWar[3]=false
    place(2,1,3,4)
    row.players[6].IsBarbarian=constant(true)
    place(1,2,6,5)
    place(0,1,6,4).IsEmbarked=constant(true)
    place(1,0,6,4).IsDelayedDeath=constant(true)
    row:next()
    assert(not row:active(1,"SCREEN") and not row:active(1,"GUARD"), "peace, scouts and invalid targets")
    place(1,2,6,4)
    row:next()
    assert(row:active(1,"SCREEN") and not row:active(1,"GUARD"), "do not count one warrior twice")
    place(0,2,6,4)
    row:next()
    assert(row:active(1,"GUARD"), "multiple barbarian attackers can threaten an undefended city")
    at={}
    row:load()
    row:next()
    assert(row:active(1,"CAMPUS") and not row:active(1,"GUARD"), "quiet peace releases the emergency")

    -- A healthy field army can cover a warrior. A siege or ranged unit in
    -- striking distance can still threaten the city without entering it.
    row.p.units={{GetType=constant(4)},{GetType=constant(4)},{GetType=constant(4)}}
    row.p.stats.GetMilitaryStrength=constant(300)
    row.p.atWar[3]=true
    place(3,1,3,4)
    row:next()
    assert(row:active(1,"SCREEN") and not row:active(1,"GUARD"), "one warrior facing a stronger army")
    -- A catapult has Bombard instead of RangedCombat. A quadrireme's
    -- approach can raise a warning one tile before it can shoot.
    local attackers={
        {"UNIT_ARCHER", "RANGED", 15, 25, 0, 2},
        {"UNIT_CATAPULT", "SIEGE", 25, 0, 35, 2},
        {"UNIT_QUADRIREME", "NAVAL_RANGED", 20, 25, 0, 1},
        {"UNIT_PRIVATEER", "NAVAL_RAIDER", 40, 50, 0, 2},
    }
    for _,attacker in ipairs(attackers) do
        local kind,class,combat,ranged,bombard,reach=unpack(attacker)
        row.info.Units[7]={UnitType=kind, Combat=combat, RangedCombat=ranged, Bombard=bombard, Range=reach,
            PromotionClass="PROMOTION_CLASS_"..class, Domain=class:find("NAVAL") and "DOMAIN_SEA" or "DOMAIN_LAND"}
        place(3,1,3,7)
        detected=false
        row:next()
        assert(not row:active(1,"GUARD"), "a concealed attacker cannot raise the alarm")
        detected=true
        row:next()
        assert(row:active(1,"GUARD") and not row:active(1,"CAMPUS"), class.." inside the second ring")
        at={}
        row:next()
        assert(row:active(1,"GUARD"), "briefly retain the alert while at war")
    end
    row.p.atWar[3]=false
    place(3,1,6,7)
    row.turn=row.turn+3
    assert(not row:active(1,"GUARD"), "one raider with no damage and no major opponent")
    row.env.DefenseTypes.DISTRICT_OUTER=2
    row.p.districts={{GetType=constant(3),GetDamage=function(_,layer) return layer==2 and 10 or 0 end}}
    row:next()
    assert(row:active(1,"GUARD"), "a ranged raider near damaged walls")
    row.p.units,row.p.districts={},{}
    row.p.stats.GetMilitaryStrength=constant(20)
    at={}
    row.p.atWar[3]=true
    row.turn=row.turn+8
    row.env.PlayersVisibility=nil
    assert(row:active(1,"GUARD"), "missing visibility must retain the defensive fallback")
    row.p.atWar[3]=false
    row.turn=row.turn+8
    row.p.stats.GetMilitaryStrength=constant(300)
    row.p.CanDeclareWarOn=constant(false)
    assert(not row.observe(1).advantage, "a weak ally is no excuse for a siege")
    row.p.CanDeclareWarOn=constant(true)
    assert(row.observe(1).advantage)
    assert(forbidden==0, "the observer attempted to read hidden information")
end
localDefense()

local function testFrontier()
    local row=world("moonshot")
    row.turn=101
    row.info.Units[4]={UnitType="UNIT_SCOUT",Domain="DOMAIN_LAND",Combat=10}
    row.info.Units.UNIT_SETTLER.Index=2
    local x,visible,cost=5,true,180
    row.p.units={{GetType=constant(4),GetX=function() return x end,GetY=constant(1)}}
    row.env.PlayersVisibility={[1]={IsVisible=function() return visible end}}
    row.env.Map.GetPlotDistance=function(ax,ay,bx,by) return math.abs(bx-ax) end
    row.env.Map.GetPlot=function(px,py)
        assert(visible or px==1, "hidden tile read")
        return {GetOwner=constant(-1), IsWater=constant(false), IsImpassable=constant(false),
                IsFreshWater=constant(true)}
    end
    local queue={GetUnitCost=function(_,i) assert(i==2) return cost end}
    for i=1,10 do row:addCity().GetBuildQueue=constant(queue) end
    row.p.districts={{GetType=constant(1)},{GetType=constant(1)}}
    assert(row:active(1,"EXPAND") and row:active(1,"SETTLE"),"a profitable eleventh city needs both the unit and its operation")
    cost=2000
    row:next()
    assert(not row:active(1,"EXPAND"),"use production cost")
    cost,x=180,4
    row:next()
    assert(not row:active(1,"EXPAND"),"too close")
    x=8
    row:next()
    assert(not row:active(1,"EXPAND"),"too far")
    x,visible=5,false
    row:next()
    assert(not row:active(1,"EXPAND"),"no visibility")
    visible=true
    row.env.GameConfiguration.GetMaxTurns=constant(160)
    row:next()
    assert(not row:active(1,"EXPAND"),"too little time for a return")
end
testFrontier()

-- The local site report counts only additional sites. Use the same width as
-- no_city_limit_width_for, less the Settlers that have already set out.
do
    local row=world("tourist")
    local ui=row.env.ExposedMembers
    local places,limit=3
    ui.CivvisRivalsObserve=function(id, religion)
        local s=row.observe(id,religion)
        s.places=places
        return s
    end
    ui.CivvisRivalsCities=function(_,_,_,support,_,room)
        limit=support=="EXPAND" and room or nil
    end
    row.info.Units[4]={UnitType="UNIT_WARRIOR",Domain="DOMAIN_LAND",Combat=20}
    for i=1,4 do
        row:addCity(i<=2 and 123 or nil)
        row.p.units[i]={GetType=constant(4)}
    end
    row:start(1)
    assert(limit==3 and row:active(1,"EXPAND"),"four guarded cities can train a third Settler")
    row.p.units[5]={GetType=constant(2)}
    row:next()
    assert(not limit and row:active(1,"SETTLE"),"two queued and one on the road fill the limit")
    row.p.units[5],places=nil,2
    row:next()
    assert(not limit and row:active(1,"SETTLE")==true,"the two available sites have been spoken for")
    row.p.units[4],places=nil,3
    row:next()
    assert(not limit,"too few guards to raise the limit")
    row.p.units[4]={GetType=constant(4)}
    places=nil
    row:next()
    assert(not limit,"a missing site report keeps the one-queue rule")
    for i=5,8 do
        row:addCity()
        row.p.units[i]={GetType=constant(4)}
    end
    row.turn,places=100,3
    row.p.cities[3].GetBuildQueue=constant({GetUnitCost=constant(170)})
    row:next()
    assert(limit==3,"the Culture opening has ended but known sites can still repay the Settler")
    row.env.GameConfiguration.GetMaxTurns=constant(160)
    row:next()
    assert(not limit,"too late to pay for a ninth city")
end

-- The single specialization, mixed and adaptive settings select only
-- enabled victories. Every non-score game retains a primary plan.
local keys={"VICTORY_RELIGIOUS","VICTORY_CULTURE","VICTORY_TECHNOLOGY","VICTORY_DIPLOMATIC","VICTORY_CONQUEST"}
local roles={FOUND=1,STAGE=2,CAMPUS=3,ENVOYS=4,MUSTER=5}
local solo={holy="religion",tourist="culture",moonshot="science",swing="diplomacy",siege="domination"}
for lane,suffix in pairs(solo) do
    local sample,only=h.reference(false,{[lane]=true})
    assert(sample=="continents6_"..suffix and only==lane and h.windows[sample])
    assert(h.reference(true,{[lane]=true}):find("^pangaea2"),"keep duels separate")
end
assert(h.reference(false,{tourist=true,moonshot=true})=="continents6_no_diplo_religion")
local choices = {"site","mixed","firaxis","split","strong","jack","forward","foundry","tally","holy","tourist","moonshot","swing","siege"}
for mask=0,31 do
    for _, mode in ipairs(choices) do
        local row=world(mode)
        for i,key in ipairs(keys) do row.off[key] = math.floor(mask / 2^(i-1)) % 2 == 0 end
        for seat=1,5 do
            local total=0
            for key,lane in pairs(roles) do
                if row:active(seat,key) then
                    assert(not row.off[keys[lane]], key.." disabled in "..mask)
                    total=total+1
                end
            end
            local plays=mode~="firaxis" and (mode~="split" or seat%2==1)
            local agent = mode
            if mode=="site" then
                local deal = row.env.ExposedMembers.CivvisRivalsSite()
                agent = assert(deal:match(seat .. "=(%a+)"))
            end
            if plays and (mode=="mixed" or mode=="split") then
                row:start(seat)
                agent=row.players[seat].properties.CivvisRivalsMemory1:match("^(%a+)|")
            end
            assert(total==(plays and agent~="foundry" and agent~="tally" and mask~=0 and 1 or 0))
            assert(row:active(seat,"SCORE")== (plays and agent~="foundry" and (mask==0 or agent=="tally")))
            assert(row:active(seat,"INDUSTRY")== (agent=="foundry"))
            if mode=="forward" then
                row:start(seat)
                assert(row.players[seat].properties.CivvisRivalsMemory1:match("^jack|"), "ForwardSettle shares Jack's plan")
            end
        end
    end
end

-- The points opening survives a load and switches with the game clock.
do
    for _, speed in ipairs({50, 100, 150}) do
        for _, cap in ipairs({200, 500, 600}) do
            local row = world("tally")
            row.info.GameSpeeds[1].CostMultiplier = speed
            row.env.GameConfiguration.GetMaxTurns = constant(cap * speed / 100)
            row.turn = math.min(cap,500) * speed * 32 / 10000
            row:start(1)
            assert(row:active(1,"SCORE"))
            row:load()
            row:next()
            assert(row:active(1,"CAMPUS") and row.p.properties.CivvisRivalsMemory1:match("^tally|moonshot|"))
        end
    end
    local row = world("tally")
    row.off.VICTORY_SCORE = true
    assert(row.env.ExposedMembers.CivvisRivalsAgent(1) == "jack")
    local late = {mode="tally",age=200,turnLimit=500,enabled={tally=true,swing=true,tourist=true}}
    assert(h.choose(late,{}) == "swing")
    late.enabled.swing = false
    assert(h.choose(late,{}) == "tourist")
    late.enabled.tourist = false
    assert(h.choose(late,{}) == "score")
end

-- A save loaded at the end of the industrial opening chooses the first
-- available late race. The start turn and speed both count.
do
    for _, speed in ipairs({50, 100, 150}) do
        for _, cap in ipairs({200, 500, 600}) do
            local row = world("foundry")
            row.info.GameSpeeds[1].CostMultiplier = speed
            row.env.GameConfiguration.GetMaxTurns = constant(cap * speed / 100)
            row.turn = math.min(cap,500) * speed * 48 / 10000
            row:start(1)
            assert(row:active(1,"INDUSTRY"))
            row:load()
            row:next()
            assert(row:active(1,"CAMPUS") and row.p.properties.CivvisRivalsMemory1:match("^foundry|moonshot|"))
        end
    end
    local s = {mode="foundry",age=240,turnLimit=500,enabled={tourist=true,swing=true}}
    assert(h.choose(s,{}) == "tourist")
    s.enabled.tourist = false
    assert(h.choose(s,{}) == "swing")
    s.enabled.swing = false
    assert(h.choose(s,{}) == "score")
end

-- Strongest: science for four of five seats and culture for the fifth. A
-- religion or an army does not pull a seat off a path the game's AI wins with.
local function checkStrongest()
    local row=world("strong")
    local science,culture=0,0
    for seat=1,5 do
        if row:active(seat,"CAMPUS") then science=science+1 end
        if row:active(seat,"STAGE") then culture=culture+1 end
    end
    assert(science==4 and culture==1, science.." science, "..culture.." culture")
    local elo={holy=1942,tourist=1668,moonshot=1476,swing=1452,siege=1433}
    local all={holy=true,tourist=true,moonshot=true,swing=true,siege=true}
    local function seat(mode,enabled,duel)
        return {mode=mode,enabled=enabled,duel=duel,seat=1,seed=0,seats=5,age=60,era=2,goal=20,
            founded=true,prophet=true,sites=4,theaters=0,tourism=0,culture=20,science=20,campuses=0,
            spaceports=0,dvp=0,favor=0,troops=12,atWar=true,advantage=true}
    end
    local kept={lane="moonshot",opening="moonshot",since=0}
    assert(h.choose(seat("strong",all,false),kept)=="moonshot","a religion is not a reason to stop")
    assert(h.choose(seat("mixed",all,false),kept)=="holy","the other lineups still follow the position")
    assert(h.choose(seat("strong",{holy=true,siege=true},false),{})~="score","no proven path: the ratings deal")
    assert(h.choose(seat("strong",all,true),kept)=="holy","a duel keeps the ratings")
end
checkStrongest()

-- With the app playing every rival the mod has no opening on file. If
-- seat one falls before the first handoff, seat two keeps its own plan.
local function checkStrongHandoff(last)
    local row = world("strong")
    local p, manager, shared = row.players, row.env.PlayerManager, row.env.ExposedMembers
    shared.CivvisAiFixRest = ","
    row:start(2)
    assert(next(p[2].properties) == nil)
    p[1].IsAlive, p[1].WasEverAlive = constant(false), constant(true)
    if last then
        -- Fall back to the player flag. One surviving rival does
        -- not turn a six-player game into a duel.
        for id=3,5 do p[id].IsAlive, p[id].WasEverAlive = constant(false), constant(true) end
        manager.GetAliveMajors = constant({p[2],p[0]})
    else
        manager.GetWasEverAliveMajors = constant({p[4],p[1],p[0],p[3],p[5],p[2]})
        manager.GetAliveMajors = constant({p[3],p[2],p[0],p[4],p[5]})
    end
    shared.CivvisAiFixRest = nil
    row.turn = 30
    for id=0,6 do row:start(id) end
    assert(p[2].properties.CivvisRivalsMemory1:match("^moonshot|"), "the defeated Culture seat moved")
    for _, id in ipairs({0,1,6}) do assert(next(p[id].properties) == nil) end
end
checkStrongHandoff(false)
checkStrongHandoff(true)

-- Civ VI plays a round for a rival whose deal is still open, or whose planner rests
-- after a fault. A save made in that round keeps the goal the planner goes on with.
local function checkLentRound()
    local row = world("strong")
    local saved, shared = row.players[2].properties, row.env.ExposedMembers
    saved.CivvisRivalsMemory1 = "holy|holy|0|0"
    shared.CivvisSoloPlans, shared.CivvisAiFixRest = {[2]="holy"}, ",2,"
    row.turn = 30
    row:start(2)
    assert(saved.CivvisRivalsHistory1, "the round itself is played")
    assert(saved.CivvisRivalsMemory1 == "holy|holy|0|0", saved.CivvisRivalsMemory1)
    row:load()
    assert(shared.CivvisRivalsAgent(2, {1,2,3,4,5}) == "holy", "loaded in that round")
    shared.CivvisSoloPlans, shared.CivvisAiFixRest = {[2]="holy"}, nil
    row.turn = 31
    row:start(2)
    assert(saved.CivvisRivalsMemory1:match("^holy|moonshot|"), "no planner is there to go on with it")
end
checkLentRound()

local function checkPhases()
    local war=world("siege")
    war.info.Units[4]={UnitType="UNIT_WARRIOR",Domain="DOMAIN_LAND",Combat=20}
    for i=1,4 do war.p.units[i]={GetType=constant(4)} end
    war:addCity()
    war.p.met[3], war.p.atWar[3]=true,true
    assert(war:active(1,"SIEGE") and war:active(1,"FLEET"))
    war.info.Technologies.TECH_ADVANCED_FLIGHT={Index=8}
    war.p.tech.HasTech=function(_,i) return i==8 end
    war:next()
    assert(war:active(1,"AIR"))
    local congress=world("swing")
    congress.p.GetEra=constant(3)
    assert(congress:active(1,"CONGRESS"))
    local row=world("tourist")
    row:addCity() row:addCity() row:addCity()
    assert(row:active(1,"EXPAND"))
    for _=1,4 do row:addCity() end
    row:next()
    assert(row:active(1,"EXPAND"),"seven cities")
    row:addCity()
    row:next()
    assert(not row:active(1,"EXPAND") and not row:active(1,"SETTLE"),"eight-city core")
    row.p.GetEra=constant(3)
    row.info.Districts[4]={DistrictType="DISTRICT_THEATER"}
    row.p.districts={{GetType=constant(4)},{GetType=constant(4)}}
    row:next()
    assert(row:active(1,"TOUR"))
    row.p.GetTrade=constant({GetOutgoingRouteCapacity=constant(1)})
    row:next()
    assert(row:active(1,"TRADE"))
    row.p.GetTreasury=constant({GetGoldBalance=constant(1),GetGoldYield=constant(1),GetTotalMaintenance=constant(5)})
    row:next()
    assert(row:active(1,"CREDIT") and not row:active(1,"TRADE"))
    local turn=world("jack")
    turn:addCity()
    turn.info.GameSpeeds[1].CostMultiplier=50
    turn.off.VICTORY_RELIGIOUS=true
    turn.env.Game.GetReligion=function() error("religion disabled") end
    turn.turn=100
    assert(turn:active(1,"EXPAND") and turn:active(1,"SETTLE"))
    turn:next()
    assert(not turn:active(1,"EXPAND") and not turn:active(1,"SETTLE"),"200 standard turns are 100 online")
end
checkPhases()

-- A Domination seat need not wait for a rival's victory clock to run out.
do
    local row=world("siege")
    local env,p,victim=row.env,row.p,row.players[2]
    local light,walls,legal,defence,near=true,0,true,25,0
    local sent=0
    for _=1,3 do row:addCity() end
    p.met[2]=true
    p.stats.GetMilitaryStrength=constant(200)
    victim.stats.GetMilitaryStrength=constant(100)
    env.PlayersVisibility={[1]={IsVisible=function() return light end, IsRevealed=function() return light end}}
    -- Only the interface can tell an original capital. The game script's cities have no such function, as in Civ VI.
    local original=true
    local city={GetX=constant(5),GetY=constant(0),GetOwner=constant(2),GetID=constant(77)}
    victim.GetCities=constant({GetCapitalCity=constant(city), Members=function() return ipairs({city}) end})
    env.DefenseTypes.DISTRICT_OUTER=1
    env.Map.GetPlot=constant({GetAreaID=constant(1)})
    env.Map.GetPlotDistance=function(x,y,u,v) return math.abs(x-u)+math.abs(y-v) end
    env.CityManager={GetDistrictAt=function()
        assert(light,"never inspect fogged defences")
        return {GetMaxDamage=function() return walls end,GetDefenseStrength=function() return defence end}
    end}
    row.info.Units[10]={Domain="DOMAIN_LAND",Combat=25}
    row.info.Units[11]={Domain="DOMAIN_LAND",Combat=15,RangedCombat=25}
    for i=1,4 do
        p.units[i]={GetUnitType=constant(i==1 and 10 or 11),GetX=constant(i==1 and 3 or i==2 and 4 or 1),
            GetY=constant(0),IsEmbarked=constant(false),GetDamage=constant(0)}
    end
    env.ExposedMembers.CivvisRivalsObserve=function(id)
        local s=row.observe(id)
        s.nearby=near
        return s
    end
    env.ExposedMembers.CivvisRivalsOriginal=setfenv(assert(loadstring("return "..assert(
        report:match("ExposedMembers%.CivvisRivalsOriginal = (function%(owner, city%).-\n    end)\n")))),
        {CityManager={GetCity=function(owner,id)
            assert(owner==2 and id==77)
            return {IsOriginalCapital=function() return original end}
        end}})()
    env.WarTypes={FORMAL_WAR=4}
    env.ExposedMembers.CivvisRivalsWars=function(id,target)
        assert(id==1 and target==2)
        if legal then return "FORMAL_WAR" end
    end
    function p:DeclareWarOn(id,kind)
        assert(id==2 and kind==4)
        sent=sent+1
        self.atWar[id]=true
    end
    local function peace()
        row:next()
        assert(sent==0 and not p.properties.CivvisRivalsFault1)
    end
    light=false; peace()
    light,walls=true,100; peace()
    walls,original=0,false; peace()
    original=true
    walls,legal=0,false; peace()
    legal,defence=true,40; peace()
    defence,near=25,1; peace()
    near=nil; peace()
    near,p.units[1].GetDamage=0,constant(50); peace()
    p.units[1].GetDamage,p.units[2].GetX=constant(0),constant(1); peace()
    p.units[2].GetX,victim.stats.GetMilitaryStrength=constant(4),constant(180); peace()
    victim.stats.GetMilitaryStrength=constant(100)
    -- Catapults and archers break a city, but none of them can enter it. The only soldier that can is far away.
    row.info.Units[12]={Domain="DOMAIN_LAND",Combat=25,Bombard=35}
    p.units[1].GetUnitType=constant(12)
    p.units[4].GetUnitType,p.units[4].GetX=constant(10),constant(40); peace()
    p.units[1].GetUnitType=constant(10)
    row:next()
    row:next()
    assert(sent==1 and not p.properties.CivvisRivalsFault1,"one legal strike on the visible capital")
end

-- Everybody turns on whoever is about to win: no new friendship from a third of
-- the civilizations won over, war from half, by a seat that can carry it.
local function checkRunaway()
    local row=world("moonshot")
    row.env.WarTypes={SURPRISE_WAR=7}
    row.info.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION={Index=10}
    local declared,allowed,asked={},"SURPRISE_WAR",0
    row.env.ExposedMembers.CivvisRivalsWars=function(id,target)
        assert(id==1)
        asked=asked+1
        return allowed
    end
    function row.p:DeclareWarOn(target,kind) declared[#declared+1]=target..":"..kind self.atWar[target]=true end
    for _=1,3 do row:addCity() end
    for id=2,5 do row.p.met[id]=true end
    row.faiths={{Religion=1,Founder=2}}
    row.p.stats.GetMilitaryStrength=constant(60)
    local function follow(faith,...)
        for id=1,5 do row.players[id].GetReligion=constant({GetPantheon=constant(1)}) end
        for _,id in ipairs({...}) do
            row.players[id].GetReligion=constant({GetPantheon=constant(1), GetReligionInMajorityOfCities=constant(faith)})
        end
        row:next()
        return row:active(1,"WARY"),#declared
    end
    for id=2,5 do row.players[id].stats.GetMilitaryStrength=constant(100) end
    local feared=row.p.opinions
    local wary,wars=follow(1,2)
    assert(not wary and wars==0 and #feared==0,"a religion at home only threatens nobody")
    row.p.met[3],row.p.met[4]=nil,nil -- far away, and counted all the same
    wary,wars=follow(1,2,3)
    assert(wary and wars==0 and #feared==1 and feared[1]=="CIVVIS_FEARS_L2","two of six: no friendship, no war yet")
    allowed=nil
    wary,wars=follow(1,2,3,4)
    assert(wary and wars==0 and asked==1,"three of six, but the game allows no war on a friend")
    assert(#feared==1,"one opinion lasts")
    allowed="SURPRISE_WAR"
    row.p.atWar[5]=true
    assert(select(2,follow(1,2,3,4))==0 and asked==1,"nor beside a war it is losing")
    row.p.atWar[5],row.turn=nil,row.turn+10 -- the alarm of that war runs out
    assert(select(2,follow(1,1,3))==0 and asked==1,"a founder that has lost its own cities is one short")
    -- Losing its own cities to it counts like anybody else's. A weak rival goes too:
    -- at peace nothing stops the Missionaries.
    row.p.stats.GetMilitaryStrength=constant(1)
    assert(select(2,follow(1,1,2,3))==1 and declared[1]=="2:7","three of six, its founder counted: war on the founder")
    assert(select(2,follow(1,1,2,3))==1,"one declaration is enough")
    assert(#feared==2,"a win that is near is feared again after ten turns")
    for _=1,8 do follow(1,1,2,3) end
    assert(#feared==2)
    follow(1,1,2,3)
    assert(#feared==3)
    -- Two seats with one leader cannot be told apart by an opinion: neither is feared.
    local own=row.env.PlayerConfigurations[4].GetLeaderTypeName
    row.env.PlayerConfigurations[4].GetLeaderTypeName=row.env.PlayerConfigurations[2].GetLeaderTypeName
    row.turn=row.turn+10
    follow(1,1,2,3)
    assert(#feared==3 and row.p.properties.CivvisRivalsFault1==nil,"an opinion that would hit a bystander too")
    row.env.PlayerConfigurations[4].GetLeaderTypeName=own
    -- An order that fails is written down, and the next one still goes out.
    local attach,quiet=row.p.AttachModifierByID,row.env.print
    row.p.AttachModifierByID=function() error("no such call\nstack traceback: ...") end
    row.env.print,row.turn,row.p.atWar=function() end,row.turn+10,{}
    follow(1,1,2,3)
    assert(row.p.properties.CivvisRivalsFault1:match("^%d+: could not fear a winner: [^\n]*no such call$"),row.p.properties.CivvisRivalsFault1)
    assert(#declared==2,"and it still goes to war")
    row.p.AttachModifierByID,row.env.print=attach,quiet
    row.info.Modifiers.CIVVIS_FEARS_L2=nil
    row.turn=row.turn+10
    follow(1,1,2,3)
    assert(#feared==3,"a leader this item has no row for")
    row.p.atWar={}
    row.off.VICTORY_RELIGIOUS=true
    row:load()
    wary=follow(1,2,3,4)
    assert(not wary and #declared==2,"no threat with religious victories off")
    -- The other races, from the plan's own fields.
    local s={mode="moonshot",enabled={moonshot=true,swing=true,tourist=true},duel=false,seat=1,seed=0,seats=5,age=150,
        era=4,goal=20,sites=0,theaters=0,tourism=0,culture=10,science=10,campuses=1,spaceports=0,dvp=6,favor=0,
        troops=9,cities=4,walkers=0,coast=0,navy=0,tradeGap=0,canSettle=false,nearby=0,enemyNear=0,frontier=false,
        temples=0,spies=0,strength=100,rivals={[2]=100,[3]=100},rivalDvp=8,voteId=3}
    local old={lane="moonshot",opening="moonshot",since=0}
    local p=h.plan(s,old)
    assert(p.fears==3 and not p.urgent and not p.attacks,"eight points: no friends")
    s.rivalDvp=14
    assert(h.plan(s,old).attacks==3,"fourteen: war")
    s.dvp=15
    assert(not h.plan(s,old).fears,"not against somebody it is ahead of")
    s.dvp,s.rivalDvp=6,0
    s.launchedId=2
    assert(h.plan(s,old).attacks==2,"a ship on its way")
    s.launched=true
    assert(h.plan(s,old).fears==2 and not h.plan(s,old).attacks,"unless its own is flying")
    s.launched,s.launchedId=nil,nil
    s.tourId,s.rivalTour=3,0.75
    assert(h.plan(s,old).fears==3 and not h.plan(s,old).attacks)
    s.rivalTour=0.95
    assert(h.plan(s,old).attacks==3)
    s.atWar=true
    assert(h.plan(s,old).attacks==3,"a war it is not losing keeps nobody at home")
    s.outmatched=true
    assert(not h.plan(s,old).attacks)
    s.atWar,s.outmatched=nil,nil
    s.strength,s.rivals[3],s.rivals[2]=100,190,80
    assert(not h.plan(s,old).attacks,"all of them together are not strong enough")
    -- A religion that leads in half of the civilizations: strength no longer counts.
    s.tourId,s.rivalTour,s.enabled.holy=nil,nil,true
    s.faithId,s.faithWon,s.majors,s.strength=3,2,6,1
    assert(h.plan(s,old).fears==3 and not h.plan(s,old).attacks,"a third is a warning")
    s.faithWon=3
    assert(h.plan(s,old).attacks==3,"half is war for the weakest")
    s.cities=2
    assert(not h.plan(s,old).attacks,"not with two cities")
    s.cities,s.bankrupt=4,true
    assert(not h.plan(s,old).attacks,"nor without Gold")
    s.bankrupt,s.launched=nil,true
    assert(not h.plan(s,old).attacks,"nor with its own ship on the way")
    s.launched,s.atWar,s.outmatched=nil,true,true
    assert(not h.plan(s,old).attacks,"nor beside a war it is losing")
    s.atWar,s.outmatched,s.launchedId=nil,nil,2
    assert(not h.plan(s,old).attacks,"against a ship strength still counts")
    s.launchedId,s.faithWon=3,2
    assert(h.plan(s,old).urgent and not h.plan(s,old).attacks,"also when a religion follows from far behind")
end
checkRunaway()

-- Rocketry opens the space race to every seat, whatever it was dealt, unless it is
-- about to win another way.
local function checkRocketry()
    local row=world("moonshot")
    local h=row
    row:addCity()
    for id=2,5 do row.p.met[id]=true end
    row:next()
    local s={mode="mixed",enabled={moonshot=true,tourist=true,holy=true,swing=true,siege=true},duel=false,seat=1,seed=0,
        seats=5,age=210,era=5,goal=20,sites=3,theaters=4,tourism=200,culture=90,science=20,campuses=1,spaceports=0,dvp=0,
        favor=0,troops=9,founded=true,majors=6,faithOwn=1,tourOwn=0.4}
    for _,lane in ipairs({"holy","tourist","swing","siege"}) do
        local old={lane=lane,opening=lane,since=200}
        s.rocketry=nil
        assert(h.choose(s,old)==lane,"no rocket, no change: "..lane)
        s.rocketry=true
        assert(h.choose(s,old)=="moonshot","with Rocketry at once: "..lane)
        s.enabled.moonshot=nil
        assert(h.choose(s,old)==lane,"not without a Science Victory: "..lane)
        s.enabled.moonshot=true
        s.mode=lane
        assert(h.choose(s,old)==lane,"a player who asked for this kind of opponent gets it: "..lane)
        local before = s.age
        s.age, s.spaceports, s.campuses = 300, 2, 6
        assert(h.choose(s,old)==lane,"keep playing the selected specialist after the cooldown: "..lane)
        s.age, s.spaceports, s.campuses = before, 0, 1
        for _,mode in ipairs({"split","strong","jack"}) do
            s.mode=mode
            assert(h.choose(s,old)=="moonshot",mode..": "..lane)
        end
        s.mode="mixed"
    end
    local function stays(lane,key,below,from)
        local was=s[key]
        s[key]=below
        assert(h.choose(s,{lane=lane,opening=lane,since=200})=="moonshot",lane.." is not near enough")
        s[key]=from
        assert(h.choose(s,{lane=lane,opening=lane,since=200})==lane,lane.." finishes first")
        assert(h.choose(s,{lane="siege",opening="siege",since=200})=="moonshot","only the plan it is on")
        s[key]=was
    end
    stays("holy","faithOwn",3,4)
    stays("tourist","tourOwn",0.69,0.7)
    stays("swing","dvp",13,14)
    s.majors=nil
    assert(h.choose(s,{lane="holy",opening="holy",since=200})=="moonshot","no count of followers, no exception")
    s.majors=6
    -- Its first finished Spaceport does not end a victory that is a step away: from there it is fifty turns to the space win.
    s.spaceports,s.campuses,s.science=1,5,240
    local function near(lane,key,below,from,since)
        local was=s[key]
        s[key]=below
        assert(h.choose(s,{lane=lane,opening=lane,since=since})=="moonshot",lane..": more than a step to go")
        s[key]=from
        assert(h.choose(s,{lane=lane,opening=lane,since=since})==lane,lane..": the last step")
        assert(h.choose(s,{lane="siege",opening="siege",since=since})=="moonshot","only the plan it is on")
        s[key]=was
    end
    near("holy","faithOwn",4,5,20)
    near("tourist","tourOwn",0.89,0.9,20)
    near("swing","dvp",16,17,20)
    s.spaceports,s.campuses,s.science=0,1,20
    -- Its own standings: the ranking counts the followers of a religion everywhere,
    -- the rest is of met civilizations only.
    local function faith(id,which) row.players[id].GetReligion=constant({GetReligionInMajorityOfCities=constant(which),
        GetReligionTypeCreated=constant(-1)}) end
    for id=1,5 do faith(id,id<=3 and 1 or 2) end
    row.p.culture.GetTouristsTo=constant(60)
    row.players[3].culture.GetStaycationers=constant(99)
    local seen=h.observe(1,1)
    assert(seen.faithOwn==3,"itself and two others: "..tostring(seen.faithOwn))
    assert(seen.tourOwn==0.6,"against the most who stay at home: "..tostring(seen.tourOwn))
    row.p.met[3]=nil
    seen=h.observe(1,1)
    assert(seen.faithOwn==3 and seen.tourOwn>0.6,"no other number of a civilization it has not met")
    assert(not h.observe(1,nil).faithOwn,"no religion of its own")
    -- A rival's religion is counted the same way, once its founder is known.
    row.faiths={{Religion=2,Founder=4}}
    for id=2,5 do row.p.met[id]=nil end
    assert(not h.observe(1,1).faithId,"nobody knows whose religion it is")
    row.p.met[4]=true
    seen=h.observe(1,1)
    assert(seen.faithId==4 and seen.faithWon==2,"its founder and one it has never met")
    row.p.met[4],row.p.met[5]=nil,true
    assert(not h.observe(1,1).faithId,"a follower is not the founder")
end
checkRocketry()

-- Two ships on their way: the one that arrives first is the one to stop, whoever
-- launched first and in whatever order the players are listed.
do
    local row=world("moonshot")
    row.info.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION={Index=10}
    row:load()
    row:addCity()
    local function fly(id,points,speed)
        row.p.met[id]=true
        local stats=row.players[id].stats
        stats.GetNumProjectsAdvanced=constant(1)
        stats.GetScienceVictoryPoints,stats.GetScienceVictoryPointsPerTurn=constant(points),constant(speed)
        stats.GetScienceVictoryPointsTotalNeeded=constant(25)
    end
    fly(3,9,1) fly(4,4,3)
    assert(row.observe(1).launchedId==4,"seven turns to go against sixteen")
    fly(3,4,3) fly(4,9,1)
    assert(row.observe(1).launchedId==3)
end

-- What makes room for a city runs beside the plan and its response, for as long
-- as a Settler is owed a site. Asking for the next one does not.
local function checkSettling()
    local row=world("tourist")
    row:addCity()
    assert(row:active(1,"EXPAND") and row:active(1,"SETTLE") and row:active(1,"STAGE"))
    row:addCity(123)
    row:next()
    assert(not row:active(1,"EXPAND") and row:active(1,"SETTLE"),"a Settler in the queue keeps its site")
    -- The plan's own fields, from here: nobody near, then an enemy at a city.
    local s={mode="mixed",enabled={moonshot=true,tourist=true},duel=false,seat=1,seed=0,seats=5,age=60,era=1,
        goal=20,sites=0,theaters=0,tourism=0,culture=10,science=10,campuses=1,spaceports=0,dvp=0,favor=0,
        troops=9,cities=4,walkers=0,coast=0,navy=0,tradeGap=0,canSettle=true,nearby=0,enemyNear=0,
        frontier=false,temples=0,spies=0,atWar=true}
    local old={lane="moonshot",opening="moonshot",since=0}
    local far=h.plan(s,old)
    assert(far.support=="EXPAND" and far.settling,"a distant war: "..tostring(far.support))
    s.nearby=nil
    assert(not h.plan(s,old).settling,"at war and blind: stay home")
    s.nearby,s.enemyNear=2,2
    local raided=h.plan(s,old)
    assert(raided.support=="GUARD" and not raided.settling,"an enemy at the gates: "..tostring(raided.support))
    s.atWar,s.nearby,s.enemyNear=false,3,0
    assert(h.plan(s,old).support=="GUARD" and not h.plan(s,old).settling,"raiders in peacetime")
    s.nearby,s.cities,s.walkers=0,12,1
    assert(h.plan(s,old).settling and h.plan(s,old).support~="EXPAND","the last Settler still lands")
    s.walkers=0
    assert(not h.plan(s,old).settling,"enough cities")
    -- One citizen cannot train a Settler, and a party started now is lost.
    s.cities,s.canSettle=1,false
    assert(not h.plan(s,old).settling,"the only city has one citizen")
    s.canSettle=true
    assert(h.plan(s,old).settling,"its second citizen can go")
    s.canSettle,s.queuedSettlers=false,1
    assert(h.plan(s,old).settling,"a Settler in production")
    s.queuedSettlers,s.walkers=nil,1
    assert(h.plan(s,old).settling,"and on the road")
    s.walkers,s.cities=0,2
    assert(h.plan(s,old).settling,"two small cities")
    -- At most six traveling and training together, even on an open map.
    s.cities,s.troops,s.walkers,s.places=12,12,3,6
    s.age,s.canSettle,s.settlerCost,s.turnLimit=100,true,140,500
    local capacity=h.plan(s,old)
    assert(capacity.support=="EXPAND" and capacity.settlerLimit==3,"three of six are walking")
    s.queuedSettlers=3
    assert(h.plan(s,old).support~="EXPAND","all six accounted for")
    s.walkers,s.queuedSettlers,s.tradeGap=0,nil,1
    assert(h.plan(s,old).support=="TRADE","fill the trade route before growing beyond the opening target")
    s.tradeGap,s.bankrupt=0,true
    assert(h.plan(s,old).support=="CREDIT","expansion must not displace a recovery")
end
checkSettling()

-- How a rival stands, beside its plan: whether there is land left for a Settler, whether anybody near is worth a war or to
-- be feared, and which districts its plan needs (CivvisVotes.sql takes those from every rival).
local function checkStanding()
    local s={mode="mixed",enabled={moonshot=true,tourist=true},duel=false,seat=1,seed=0,seats=5,age=60,era=1,
        goal=20,sites=0,theaters=0,tourism=0,culture=10,science=10,campuses=1,spaceports=0,dvp=0,favor=0,
        troops=4,cities=4,walkers=0,coast=0,navy=0,tradeGap=0,canSettle=true,nearby=0,enemyNear=0,
        frontier=false,temples=0,spies=0,atWar=false,strength=100,neighbour=100}
    local old={lane="moonshot",opening="moonshot",since=0}
    local way=h.plan(s,old)
    assert(way.settling,"there is land left")
    assert(way.calm,"nobody near is to be feared")
    s.troops=3
    assert(not h.plan(s,old).calm,"a city without a soldier")
    s.troops,s.neighbour=4,140
    assert(not h.plan(s,old).calm,"much stronger than itself: it raises soldiers")
    s.neighbour=nil
    assert(not h.plan(s,old).calm,"it knows of nobody's strength yet")
    s.neighbour=100
    assert(not way.full)
    s.places=0
    way=h.plan(s,old)
    assert(way.full and not way.settling and way.support~="EXPAND","no place is left for a Settler")
    s.places=1
    assert(h.plan(s,old).settling and not h.plan(s,old).full)
    -- Time to stop a winner: soldiers count in full for as long as it attacks.
    s.launchedId,s.rivals=3,{[3]=100}
    way=h.plan(s,old)
    assert(way.attacks==3 and not way.calm,"a leader is about to win and it goes to war")
    s.launchedId,s.rivals=nil,nil
    assert(h.plan(s,old).calm)
    s.enemyNear,s.nearby=2,2
    way=h.plan(s,old)
    assert(way.support=="GUARD","an enemy at a city")
    assert(not way.calm)
    s.enemyNear,s.nearby,s.mode,s.enabled.siege=0,0,"siege",true
    way=h.plan(s,{lane="siege",opening="siege",since=0})
    assert(way.lane=="siege","a conqueror")
    assert(not way.calm)

    -- What Civ VI hears of it.
    local row=world("tourist")
    row:addCity()
    row.env.ExposedMembers.CivvisRivalsObserve=function(id,religion)
        local seen=row.observe(id,religion)
        seen.places,seen.neighbour,seen.strength,seen.troops=0,1,10,9
        return seen
    end
    row:next()
    assert(row:active(1,"FULL") and not row:active(1,"EXPAND") and not row:active(1,"SETTLE"),"no place is left")
    assert(row:active(1,"CALM"))
    assert(row:active(1,"STAGES"),"a Culture victory needs its Theater Squares")

    -- A network game has no word of anybody's strength (only the interface knows it): then nobody is known to be weak either.
    for _,kind in ipairs({"local","network"}) do
        row=kind=="local" and world("jack") or world("jack",true,false,1161765858)
        row.info.Units[4]={UnitType="UNIT_WARRIOR",Domain="DOMAIN_LAND",Combat=20,PromotionClass="PROMOTION_CLASS_MELEE"}
        row.info.Units[5]={UnitType="UNIT_CATAPULT",Domain="DOMAIN_LAND",Combat=25,Bombard=35,PromotionClass="PROMOTION_CLASS_SIEGE"}
        for i=1,3 do
            row:addCity()
            row.p.units[i]={GetUnitType=constant(5),GetX=constant(1),GetY=constant(1),GetOwner=constant(1)}
        end
        row.p.met[2]=true
        row.players[2].cities[1]={GetX=constant(5),GetY=constant(1),GetOwner=constant(2),GetPopulation=constant(5)}
        row.env.PlayersVisibility={[1]={IsRevealed=constant(true),IsVisible=constant(false)}}
        row.env.Map.GetPlotDistance=function(x,y,u,v) return math.abs(x-u)+math.abs(y-v) end
        if kind=="local" then
            row.players[1].stats.GetMilitaryStrength,row.players[2].stats.GetMilitaryStrength=constant(60),constant(600)
            row.env.ExposedMembers.CivvisRivalsObserve=row.observe
        end
        row:next()
        local seen=row.observe(1)
        assert(seen.troops==3 and not seen.melee,"no Catapult takes a city")
        assert(seen.neighbour==(kind=="local" and 600 or nil),kind..": "..tostring(seen.neighbour))
        assert(not row:active(1,"CALM"),kind..": ten times as strong, or nobody knows")
        row.p.units[3].GetUnitType=constant(4)
        assert(row.observe(1).melee,"a Warrior does")
    end
end
checkStanding()
for key in pairs(ids) do assert(reached[key],"unreachable priority "..key) end

-- Use the actual UI script in a second sandbox, with the same shared bridge
-- as the game, and deliberately deny its access to an unmet player's history.
local function reportUI(row)
    local buttons, controls, chart = {}, {}, {}
    for id in source("CivvisReport.xml"):gmatch('ID="(%w+)"') do
        local c={hidden=true}
        function c:SetHide(b) self.hidden=b end
        function c:IsHidden() return self.hidden end
        function c:SetText(t) self.text=t end
        function c:SetToolTipString(t) self.tip=t end
        function c:SetTruncateWidth(w) self.truncate=w end
        function c:RegisterCallback(_,fn) buttons[id]=fn end
        function c:ChangeParent(p) self.parent=p end
        controls[id]=c
    end
    -- InGame.lua loads each add-in hidden. The Reports button changes parents
    -- but the panel stays inside the original context.
    local ctx={hidden=true}
    function ctx:SetHide(b) self.hidden=b end
    function ctx:BuildInstanceForControl(name,t,parent)
        assert(name=="RivalClockRow" and parent==controls.ClockRows)
        chart[#chart+1]=t
        for _, id in ipairs({"Victory","Range","Row","Band","Now"}) do
            t[id]=setmetatable({},{__index=controls[id]})
            t[id].SetOffsetX=function(_,x) assert(x>=103 and x<=343) end
            t[id].SetSizeX=function(_,x) assert(x>0 and x<=240) end
            t[id].SetToolTipString=function(self, tip) self.tip = tip end
        end
    end
    controls.ClockRows.CalculateSize=function() end
    function ctx:LookUpControl(path)
        if path=="/InGame/EndGameMenu/MainPanel" then return row.endPanel end
        if path=="/InGame/TopOptionsMenu/GameDetails" then return row.details end
        if path=="/InGame/PlayerChange" then return row.cover end
        if path=="/InGame/DiplomacyRibbon/LeaderStack" then return assert(row.ribbon, "unexpected ribbon access") end
        assert(path=="/InGame/ReportsList/GlobalReportsStack")
        return {CalculateSize=function() end}
    end
    function ctx:SetInputHandler(fn) self.input=fn end
    function ctx:SetShutdown(fn) self.shutdown=fn end
    local events={LocalPlayerChanged=signal(),LocalPlayerTurnEnd=signal(),LoadGameViewStateDone=signal(),
        TeamVictory=signal(),PlayerDefeat=signal(),DiplomacyMeet=signal(),DiplomacyDeclareWar=signal(),
        DiplomacyMakePeace=signal(),DiplomacyRelationshipChanged=signal(),DiplomacySessionClosed=signal(),
        LocalPlayerTurnBegin=signal(),RemotePlayerTurnBegin=signal(),PlayerInfoChanged=signal(),
        PlayerRestored=signal(),PlayerIntroduced=signal(),UserOptionChanged=signal()}
    local lua={PartialScreenHooks_OpenReportsList=signal(),PartialScreenHooks_CloseAllExcept=signal(),
        PartialScreenHooks_CloseReportsList=signal(),EndGameMenu_Shown=signal(),InGameTopOptionsMenu_Show=signal()}
    -- Every city stands on the shore of an unknown world: no place for another one (workshop_settle_test.lua has them).
    local shore={GetX=constant(1),GetY=constant(1),GetIndex=constant(1),IsWater=constant(true),IsCoastalLand=constant(true)}
    local unknown={IsRevealed=constant(false),IsVisible=constant(false)}
    local ui=setmetatable({ContextPtr=ctx,Controls=controls,Events=events,LuaEvents=lua,Mouse={eLClick=1},
        PlayersVisibility=row.env.PlayersVisibility or setmetatable({},{__index=constant(unknown)}),
        PlayerManager=setmetatable({GetAlive=constant({})},{__index=row.env.PlayerManager}),
        Map=setmetatable({GetPlot=constant(shore),GetPlotByIndex=constant(shore),GetAdjacentPlot=function() end},{__index=row.env.Map}),
        Locale={Lookup=function(s, leader, civ)
            if s=="LOC_DIPLOMACY_DEAL_PLAYER_PANEL_TITLE" then return leader .. " / " .. civ end
            return s
        end},KeyEvents={KeyUp=1},Keys={VK_ESCAPE=27}}, {__index=row.env})
    ui.GameConfiguration=setmetatable({IsHotseat=constant(row.hotseat)}, {__index=row.env.GameConfiguration})
    setfenv(assert(loadstring(report,"CivvisReport.lua")),ui)()
    assert((row.env.ExposedMembers.CivvisRivalsObserve ~= nil) == (row.hotseat or not row.env.GameConfiguration.IsAnyMultiplayer()))
    assert(controls.RivalsButton.parent)
    return buttons, controls, chart, ctx, events, lua
end

local function strategyNames()
    local function load(row)
        local _,_,_,_,events = reportUI(row)
        events.LoadGameViewStateDone()
        return events
    end
    -- Missing on old saves, false or zero on new ones. Even an open
    -- playbook must not cause a read of the ribbon.
    local old = world("holy")
    old.open = true
    load(old)
    for _, value in ipairs({false, 0}) do old.showStrategies = value load(old) end
    local network = world("site",true,false,1161765858)
    network.showStrategies = true
    load(network)

    local function control(id, children, hidden)
        return {GetID=constant(id),GetChildren=constant(children or {}),IsHidden=constant(hidden or false)}
    end
    local function ribbon(row, ...)
        local children = {control("Top"), control("LeaderContainer", {}, true)}
        local icons = {}
        for _, id in ipairs({...}) do
            local icon = control("Portrait")
            icon.tip = "Leader "..id.." / Known empire "..id
            function icon:GetToolTipString() return self.tip end
            function icon:SetToolTipString(tip) self.tip = tip end
            children[#children+1] = control("LeaderContainer", {control("StatBacking", {control("SelectButton", {icon})})})
            icons[#icons+1] = icon
        end
        row.ribbon = control("LeaderStack", children)
        row.players[0].GetMetTurn = function(self, id) return self.met[id] or -1 end
        return unpack(icons)
    end
    local version = assert(report:match('local strategyVersion = "(%d*)"'))
    local suffix = version == "" and "" or " "..version
    local row = world("site")
    row.showStrategies = true
    row.properties.CivvisRivalsSite1 = "11=jack,1=holy,2=foundry,3=moonshot"
    row.players[1].properties.CivvisHandicapDifficulty = 8
    row.players[1].properties.CivvisRivalsMemory1 = "holy|tourist|30|0"
    row.players[0].met[2] = 4
    local inspected = false
    row.players[3].GetProperty = function() inspected = true end
    local me, first, second = ribbon(row, 0, 2, 1)
    local plain, own = second.tip, me.tip
    local events = load(row)
    assert(me.tip == own and second.tip == plain)
    assert(first.tip == "Leader 2 / Known empire 2[NEWLINE]CIVVIS HammerTime"..suffix, first.tip)
    row.players[0].met[1] = 7
    events.DiplomacyMeet(1,0)
    local expected = plain.."[NEWLINE]Lv 8 (Deity) CIVVIS LeapOfFaith"..suffix
    assert(second.tip == expected, second.tip)
    events.LocalPlayerTurnBegin()
    assert(second.tip == expected, "duplicate name on repeated refresh")
    second.tip = plain
    events.DiplomacySessionClosed()
    assert(second.tip == expected, "lost name after the stock ribbon rebuilt")
    first.tip = "custom tooltip"
    events.UserOptionChanged()
    assert(first.tip == "custom tooltip")
    -- UI mods (CQUI, Better Leader Icon) append intel lines after the localized title.
    second.tip = plain .. "[NEWLINE]Extra mod intel"
    events.UserOptionChanged()
    local modExpected = plain .. "[NEWLINE]Extra mod intel[NEWLINE]Lv 8 (Deity) CIVVIS LeapOfFaith" .. suffix
    assert(second.tip == modExpected, second.tip)
    events.LocalPlayerTurnBegin()
    assert(second.tip == modExpected, "no duplicate label on modded multi-line tooltip")
    first.tip = nil
    events.UserOptionChanged()
    assert(first.tip == nil, "nil tooltip does not crash")
    assert(not inspected, "read an unmet rival's properties")

    -- The active planner can assign a different strategy from the fixed
    -- pick, e.g. when a leader cannot recruit a Prophet.
    for _, blocked in ipairs({false, true}) do
        local fixed = world("holy")
        fixed.showStrategies = true
        fixed.players[0].met[1] = 1
        fixed.env.ExposedMembers.CivvisSoloSeats = {[1]=true}
        fixed.env.ExposedMembers.CivvisAiFixRest = ","
        if blocked then
            fixed.blocked[1] = {TraitType="BLOCK",GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET"}
        end
        local _, icon = ribbon(fixed, 0, 1)
        load(fixed)
        local handle = blocked and "JackOfAllTrades" or "LeapOfFaith"
        assert(icon.tip == plain.."[NEWLINE]CIVVIS "..handle..suffix, icon.tip)
    end

    local split = world("split")
    split.showStrategies = 1
    split.players[0].met = {[1]=3,[2]=4,[3]=6}
    split.env.ExposedMembers.CivvisSoloSeats = {[1]=true,[3]=true}
    split.env.ExposedMembers.CivvisAiFixRest = ",2,4,"
    split.env.ExposedMembers.CivvisSoloPlans = {[1]="siege"}
    split.env.PlayerConfigurations[1].GetHandicapTypeID = constant(41)
    split.info.Difficulties = {[41]={DifficultyType="DIFFICULTY_PRINCE"}}
    split.env.PlayerConfigurations[2] = split.env.PlayerConfigurations[1]
    local _, civvis, firaxis, jack = ribbon(split, 0, 1, 1, 3)
    load(split)
    assert(civvis.tip == plain.."[NEWLINE]Lv 4 (Prince) CIVVIS SiegeTheDay"..suffix, civvis.tip)
    assert(firaxis.tip == plain, "Firaxis copy of the same leader")
    assert(jack.tip:find("CIVVIS JackOfAllTrades",1,true))

    -- Lv 4 (Prince) - No bonuses (fair4) distinguishes itself from Prince with Firaxis bonuses (ai4)
    -- right on the leader portrait tooltip.
    local fair = world("site")
    fair.showStrategies = true
    fair.properties.CivvisRivalsSite1 = "1=moonshot,2=holy"
    fair.players[0].met = {[1]=2,[2]=3}
    fair.players[1].properties.CivvisHandicapDifficulty = 4
    fair.players[2].properties.CivvisHandicapDifficulty = 4
    fair.players[2].properties.CivvisHandicapLevel = 0
    local _, fairIcon, paidIcon = ribbon(fair, 0, 1, 2)
    local fairEvents = load(fair)
    local fairExpected = "Leader 1 / Known empire 1[NEWLINE]Lv 4 (Prince, no bonuses) CIVVIS MoonshotFactory"..suffix
    local paidExpected = "Leader 2 / Known empire 2[NEWLINE]Lv 4 (Prince) CIVVIS LeapOfFaith"..suffix
    assert(fairIcon.tip == fairExpected, fairIcon.tip)
    assert(paidIcon.tip == paidExpected, paidIcon.tip)
    fairEvents.LocalPlayerTurnBegin()
    assert(fairIcon.tip == fairExpected, "duplicate fair4 badge on repeated refresh")

    -- Elo pace table headers in CivvisReport.xml expose hover tooltips explaining the benchmarks.
    local xml = source("CivvisReport.xml")
    for _, heading in ipairs({"PACE", "YOU", "PRINCE", "DEITY"}) do
        assert(xml:find('ConsumeMouse="1"%s+ToolTip="[^"]+"%s+String="'..heading..'"'), "missing tooltip on "..heading)
    end

    local hot = world("mixed",true,true)
    hot.showStrategies = true
    hot.players[2].IsHuman = constant(true)
    hot.players[0].met[1] = 3
    hot.p.properties.CivvisRivalsMemory1 = "tourist|moonshot|48|2"
    local _, human, rival = ribbon(hot, 0, 2, 1)
    local change = load(hot)
    assert(human.tip == "Leader 2 / Known empire 2" and rival.tip:find("CIVVIS CultureShock",1,true))
    hot.env.Game.GetLocalPlayer = constant(2)
    hot.players[2].GetMetTurn = hot.players[0].GetMetTurn
    change.LocalPlayerChanged()
    assert(rival.tip == plain, "the next person has not met this rival")
end
strategyNames()

-- A save loaded from inside the game: one listener left in LuaEvents would hold the whole old report.
do
    local _, _, _, ctx, _, lua = reportUI(world("holy"))
    local function left()
        local n = 0
        for _, event in pairs(lua) do n = n + #event.list end
        return n
    end
    assert(left() == 4, left() .. " listeners")
    ctx.shutdown()
    assert(left() == 0, left() .. " listeners outlast the game")
end

-- Exit to the main menu and start another game: Civ VI keeps ExposedMembers, and the game script of the second game
-- runs before its interface. The first game's interface must be gone from there by then.
local function secondGame()
    local first, own = world("mixed"), {}
    local shared = first.env.ExposedMembers
    for name in pairs(shared) do own[name] = true end
    local _,_,_,menu = reportUI(first)
    local lent = {}
    for name, value in pairs(shared) do
        if not own[name] then
            assert(type(value) == "function", name)
            lent[name] = value
        end
    end
    for _, name in ipairs({"Observe", "Cities", "Governments", "Governors"}) do assert(lent["CivvisRivals"..name], name) end
    menu.shutdown()
    for name in pairs(lent) do assert(shared[name] == nil, name.." is still that of the finished game") end
    for name in pairs(own) do assert(shared[name] ~= nil, name.." belongs to the game script") end

    -- The second game's rivals play from the game script until the interface has loaded, and by it from then on.
    local second = world("mixed")
    second.env.ExposedMembers = shared
    second:load()
    second:start(1)
    assert(second.p.properties.CivvisRivalsMemory1 and not second.p.properties.CivvisRivalsFault1)
    reportUI(second)
    local now = {}
    for name, value in pairs(lent) do
        now[name] = assert(shared[name], name)
        assert(now[name] ~= value, name)
    end
    -- A context that goes late takes only what is its own.
    menu.shutdown()
    for name, value in pairs(now) do assert(shared[name] == value, name) end
end
secondGame()

-- The same game may have a UI on one peer and none on another. Host AI
-- polls may precede the turn event. Neither can change the saved choices.
for _, mode in ipairs({1161765858, 20463770, -413661464, 3881305832, 285185446}) do
    assert(not world(nil,true,false,mode):active(1,"WORKS"))
    assert(not world("firaxis",true,false,mode):active(1,"WORKS"))
    for _, choice in ipairs({"site","mixed","strong","jack","forward","foundry","tally","holy","tourist","moonshot","swing","siege"}) do
        local rival = world(choice,true,false,mode)
        rival:start(1)
        assert(rival:active(1,"WORKS"), choice)
    end
    local host, peer = world("split",true,false,mode), world("split",true,false,mode)
    local calls = 0
    local function uiCall() calls = calls+1 end
    for _, row in ipairs({host, peer}) do
        row.players[1].IsHuman=constant(true)
        row.players[0].met[2], row.open = true, true
        local shared = row.env.ExposedMembers
        shared.CivvisAiFixOnly, shared.CivvisAiFixRest, shared.CivvisSoloSeats = ",", ",", {[1]=true}
        for _, k in ipairs({"Observe","Warnings","Cities","Cards","Governments","Wars","Beyond","CivicOpen"}) do
            shared["CivvisRivals"..k] = uiCall
        end
        for id=0,5 do
            if row == host then row:active(id, "WORKS") end
            row:start(id)
            assert(row:active(id,"WORKS") == (id==2 or id==4))
        end
    end
    assert(calls == 0)
    for id=0,5 do
        local a,b=host.players[id].properties,peer.players[id].properties
        assert(a.CivvisRivalsMemory1 == b.CivvisRivalsMemory1)
        assert((next(a)~=nil)==(id==2 or id==4))
    end
    local buttons,controls=reportUI(host)
    buttons.RivalsButton()
    assert(controls.Title.text=="Victory pace" and controls.Connection.text:find("Connected"))
    -- The second person disconnected before this reload.
    host.players[1].IsHuman=constant(false)
    host:load()
    for id=0,5 do assert(host:active(id,"WORKS") == (id==2 or id==4)) end
end

-- Read the same decision through the game condition and the open playbook.
-- The report should explain the latest entry even when an older alert remains.
local function checkWarnings()
    local function known(row)
        row.open=true
        row.players[0].met[1]=true
        local buttons,controls=reportUI(row)
        return function(key,expected,phrase)
            row:next()
            assert(row:active(1,key)==expected,key)
            buttons.RivalsButton()
            assert(controls.Title.text=="Known empire 1")
            assert((controls.Summary.text:find(phrase,1,true)~=nil)==expected,controls.Summary.text)
            buttons.Close()
        end
    end

    -- Save favor from twelve of twenty points on. The margin also holds
    -- when a ruleset uses a different victory target.
    for _,goal in ipairs({20,24}) do
        local row=world("moonshot")
        row.env.GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED=goal
        row:load()
        row:addCity()
        row.p.met[3]=true
        local check=known(row)
        for _,gap in ipairs({9,8,4,9}) do
            row.players[3].stats.GetDiplomaticVictoryPoints=constant(goal-gap)
            check("DENY_VOTE",gap<=8,"within eight points")
        end
    end

    -- The two cities can follow different religions. Neither outside
    -- religion by itself has a sixth of this empire's twelve cities.
    local row=world("holy")
    row.info.Religions[3]={Pantheon=false}
    row.faiths={{Religion=1,Founder=1},{Religion=2,Founder=3},{Religion=3,Founder=4}}
    for _=1,12 do row:addCity() end
    local check=known(row)
    row.p.cities[1].GetReligion=constant({GetMajorityReligion=constant(2)})
    local warning="one in six cities follows an opposing religion"
    check("DENY_FAITH",false,warning)
    row.p.cities[2].GetReligion=constant({GetMajorityReligion=constant(3)})
    check("DENY_FAITH",true,warning)
    row.p.cities[1].GetReligion=constant({GetMajorityReligion=constant(1)})
    check("DENY_FAITH",false,warning)
end
checkWarnings()

local function screen()
    local row=world("tourist")
    local buttons,controls,chart,ctx,events,lua=reportUI(row)
    row.players[0].met[1]=true
    row.players[2].GetProperty=function() error("unmet rival's private report") end
    row:start(1)
    buttons.RivalsButton()
    assert(not ctx.hidden and not controls.Report.hidden, "report and add-in context must both be visible")
    assert(controls.Page.text=="1  /  10" and controls.Title.text=="Victory pace","no spoilers by default")
    assert(controls.Connection.text=="CultureShock   /   Waiting", "planning alone is not a game query")
    -- Bonuses past the difficulty's own are said on every page, and only where there are any.
    assert(controls.Bonuses.text=="", "an ordinary game says nothing of bonuses")
    local given=row.players[1].GetProperty
    row.players[1].GetProperty=function(self,key) if key=="CivvisHandicapLevel" then return 5 end return given(self,key) end
    buttons.Next()
    assert(controls.Bonuses.text=="AI   /   Lv 9 (Deity+1)", controls.Bonuses.text)
    assert(controls.Bonuses.tip:find("+120%%") and controls.Title.truncate==292)
    for _,pending in ipairs({"CivvisHandicapOpeningWarriors", "CivvisHandicapWaitingCities"}) do
        row.players[1].GetProperty=function(self,key)
            if key=="CivvisHandicapDifficulty" then return 8 end
            if key==pending then return key=="CivvisHandicapOpeningWarriors" and 1 or {{city=1}} end
            return given(self,key)
        end
        buttons.Previous()
        assert(controls.Bonuses.text=="Lv 8 / Units pending",controls.Bonuses.text)
        assert(controls.Bonuses.tip:find("retry each turn") and controls.Bonuses.tip:find("+100%%"))
        buttons.Next()
    end
    row.players[1].GetProperty=given
    buttons.Previous()
    assert(controls.Bonuses.tip=="" and controls.Title.truncate==475)
    row.bonuses="ai1"
    buttons.Next()
    assert(controls.Bonuses.text=="AI level unconfirmed")
    buttons.Previous()
    row.bonuses=nil
    row.ruleset="RULESET_STANDARD"
    for i=1,5 do row.players[i].GetProperty=function(_,key) if key=="CivvisHandicapDifficulty" then return 4 end end end
    buttons.Next()
    assert(controls.Bonuses.text=="Lv 4 / No bonuses" and controls.Bonuses.tip:find("No extra yields"))
    assert(not controls.Bonuses.tip:find("%%") and not controls.Bonuses.tip:find("Technology boosts"))
    buttons.Previous()
    for i=1,5 do row.players[i].GetProperty=given end
    for n=1,8 do
        row.players[1].GetProperty=function(self,key)
            if key=="CivvisHandicapDifficulty" then return n end
            if key=="CivvisHandicapLevel" and n>=4 then return n-4 end
            return given(self,key)
        end
        buttons.Next()
        if n == 4 then assert(controls.Bonuses.text=="Prince / Firaxis bonuses")
        else assert(controls.Bonuses.text:find("Lv "..n.." ",1,true),controls.Bonuses.text) end
        if n < 4 then assert(controls.Bonuses.tip:find("No extra yields")) end
        if n >= 4 then assert(controls.Bonuses.tip:find("+"..((n-3)*10).."% unit XP",1,true)) end
        if n >= 4 then
            assert(controls.Bonuses.tip:find("Technology boosts  "..(n-3).."    Civic boosts  "..(n-3),1,true))
        else
            assert(not controls.Bonuses.tip:find("boosts"))
        end
        if n == 8 then assert(controls.Bonuses.tip:find("+100%%") and controls.Bonuses.tip:find("Settlers  2")) end
        buttons.Previous()
        row.ruleset="RULESET_EXPANSION_1"
        buttons.Next()
        assert(not controls.Bonuses.tip:find("boosts"))
        buttons.Previous()
        row.ruleset="RULESET_STANDARD"
    end
    row.ruleset=nil
    row.players[1].GetProperty=given
    buttons.Next()
    buttons.Previous()
    assert(controls.Bonuses.text=="" and controls.Title.text=="Victory pace")
    assert(not row:active(0,"STAGE") and not row:active(1,"CAMPUS"))
    buttons.Close()
    assert(ctx.hidden and controls.Report.hidden)
    buttons.RivalsButton()
    assert(not ctx.hidden and not controls.Report.hidden)
    assert(controls.Connection.text:find("Waiting"), "no human or rejected priority can confirm the install")
    assert(row:active(1,"STAGE"))
    buttons.Close()
    buttons.RivalsButton()
    assert(controls.Connection.text=="CultureShock   /   Connected")
    assert(controls.Connection.tip:find("turn 1") and not controls.Connection.tip:find("empire"))
    for _,key in ipairs(keys) do row.off[key]=key~="VICTORY_DIPLOMATIC" end
    buttons.RivalsButton()
    assert(controls.Connection.tip:find("Culture victory is disabled"))
    assert(controls.Status.text:find("Diplomacy only"))
    local dip=row.windows.continents6_diplomacy.swing
    assert(#chart==5 and chart[2].Range.text=="Disabled" and chart[2].Band.hidden)
    assert(chart[2].Row.tip == "Culture victory is disabled in this game.")
    assert(controls.Title.tip:find("middle 50%% of simulated wins") and controls.Close.tip == "Close this report (Esc)")
    assert(chart[4].Range.text=="T"..(2*dip.early).." - "..(2*dip.late) and not chart[4].Band.hidden)
    assert(chart[4].Row.tip:find("simulated wins"))
    row.info.GameSpeeds[1].CostMultiplier=50
    buttons.RivalsButton()
    assert(chart[4].Range.text=="T"..dip.early.." - "..dip.late,"pace at Online speed")
    row.off.VICTORY_DIPLOMATIC,row.off.VICTORY_CONQUEST=true,false
    buttons.RivalsButton()
    if not row.windows.continents6_domination.siege then
        assert(chart[5].Range.text=="Too few wins" and chart[5].Band.hidden)
        assert(chart[5].Row.tip:find("Not enough simulated wins"))
        assert(chart[4].Band.hidden and chart[4].Range.text=="Disabled")
        assert(chart[4].Row.tip == "Diplomacy victory is disabled in this game.")
    end
    row.off={}
    buttons.Previous()
    assert(controls.Title.text=="HammerTime" and controls.Status.text=="Industry")
    assert(controls.Title.tip:find("formerly ProdMaxxer", 1, true) and controls.Title.tip:find("Choose AI", 1, true))
    -- The Mac report font draws a box for a right arrow. Use its existing divider.
    assert(controls.Caption.text == "Playbook guide   /   Create Game   /   Choose AI")
    local expectedBooks = {"RunUpTheScore", "ForwardSettle", "JackOfAllTrades", "SiegeTheDay", "SwingVote", "MoonshotFactory", "CultureShock", "LeapOfFaith"}
    for _, name in ipairs(expectedBooks) do
        buttons.Previous()
        assert(controls.Title.text == name and controls.HistoryLabel.text == "COUNTERPLAY" and #controls.History.text > 0, name)
        assert(controls.Title.tip:find(name, 1, true) and controls.Title.tip:find("Choose AI", 1, true), name)
        if name == "CultureShock" then assert(controls.Title.tip:find("formerly TouristTrap", 1, true)) end
        if name == "LeapOfFaith" then assert(controls.Title.tip:find("formerly HolyRoller", 1, true)) end
        if name == "MoonshotFactory" then assert(controls.Title.tip:find("formerly MoonshotMaven", 1, true)) end
    end
    buttons.Close()
    row.open=true
    buttons.RivalsButton()
    assert(controls.Title.text=="Known empire 1" and controls.History.text:find("Build theaters"))
    assert(controls.Title.tip:find("CIVVIS open playbooks", 1, true) and controls.Title.tip:find("fog of war", 1, true))
    assert(controls.Summary.text:find("cultural core"))
    row.p.met[0],row.p.atWar[0]=true,true
    row:next()
    buttons.Close()
    buttons.RivalsButton()
    assert(controls.Summary.text:find("on hold") and controls.History.text:find("^T2    Defend cities%["))
    buttons.Next()
    assert(controls.Title.text=="Victory pace")
    events.LocalPlayerChanged()
    assert(ctx.hidden and controls.Report.hidden)
    row.players[0].met[1]=false
    buttons.RivalsButton()
    assert(controls.Page.text=="1  /  10")
    assert(ctx.input({GetMessageType=constant(1),GetKey=constant(27)}))
    assert(ctx.hidden and controls.Report.hidden)
    buttons.RivalsButton()
    events.LocalPlayerTurnEnd()
    assert(ctx.hidden and controls.Report.hidden)
    buttons.RivalsButton()
    lua.PartialScreenHooks_CloseAllExcept()
    assert(ctx.hidden and controls.Report.hidden)
    row:load()
    buttons.RivalsButton()
    assert(controls.Connection.text:find("Waiting"), "old save history cannot confirm a fresh session")
    row.env.ExposedMembers.CivvisRivalsStatus=function() return "mixed",3,3 end
    buttons.RivalsButton()
    assert(controls.Connection.text=="Mixed AI Strategies   /   Check setup")
    row.env.ExposedMembers.CivvisRivalsStatus=function() error("unavailable game script") end
    buttons.RivalsButton()
    assert(controls.Connection.text:find("Unconfirmed"))
    row.env.ExposedMembers.CivvisRivalsStatus=nil
    buttons.RivalsButton()
    assert(controls.Connection.text:find("Unconfirmed"))
    for i=1,5 do row.players[i].IsHuman=constant(true) end
    buttons.RivalsButton()
    assert(controls.Connection.text=="No computer opponents")
end
screen()

local function splitReport()
    local row=world("split")
    row.open=true
    row.players[0].met[1],row.players[0].met[2]=true,true
    row.players[2].GetProperty=function() error("Firaxis opponent has no CIVVIS history") end
    local buttons,controls=reportUI(row)
    row:start(2)
    for key in pairs(ids) do assert(not row:active(2,key)) end
    buttons.RivalsButton()
    assert(controls.Connection.text=="CIVVIS + Firaxis   /   Waiting")
    buttons.Close()
    row:start(1)
    for key in pairs(ids) do row:active(1,key) end
    buttons.RivalsButton()
    assert(controls.Connection.text=="CIVVIS + Firaxis   /   Connected")
    assert(controls.Title.text=="Known empire 1" and controls.Page.text=="1  /  11")
    buttons.Close()
    for _,id in ipairs({1,3,5}) do row.players[id].IsAlive=constant(false) end
    buttons.RivalsButton()
    assert(controls.Connection.text=="No CIVVIS opponents")
end
splitReport()

-- The app keeps its roster after it stops. Only the live assignment takes
-- these seats away from AI fix. It can change while the report is closed.
local function appReport(mode, prefix)
    local row = world(mode)
    local shared = row.env.ExposedMembers
    local seats = {[1]=true, [3]=true, [5]=true}
    if mode == "mixed" then seats[2], seats[4] = true, true end
    shared.CivvisSoloSeats = seats
    shared.CivvisAiFixRest = mode == "split" and ",2,4," or ","
    row.open, row.players[0].met[1] = true, true
    row.players[1].IsHuman = constant(true) -- first query during the app's turn
    local buttons, controls, _, _, _, hooks = reportUI(row)
    local function expect(label)
        buttons.RivalsButton()
        assert(controls.Connection.text == label, controls.Connection.text)
        buttons.Close()
    end
    for _, marked in ipairs({true, false}) do
        row.players[1].IsHuman = constant(marked)
        expect(prefix .. " / CIVVIS app")
        hooks.PartialScreenHooks_OpenReportsList()
        assert(controls.RivalsButton.text == "CIVVIS app")
        assert(controls.RivalsButton.tip == controls.Connection.tip)
        assert(controls.Connection.tip:find("close") and controls.Connection.tip:find("AI fix"))
        assert(controls.Connection.tip:find("separately") and controls.Connection.tip:find("reload"))
        assert(controls.Page.text == "1  /  10", "no old decisions for a rival the app plays")
    end
    for _, state in ipairs({"ready", "active"}) do
        shared.CivvisRivalsEngine = state
        hooks.PartialScreenHooks_OpenReportsList()
        assert(controls.RivalsButton.text == "CIVVIS "..state)
        expect("CIVVIS "..state)
        assert(controls.Connection.tip:find(prefix,1,true) and controls.Connection.tip:find("built%-in"))
    end
    -- The current workers know which settings the save actually started.
    -- Never infer them from a default, a lineup, or another controller.
    assert(not controls.Connection.tip:find("competition tactics",1,true))
    for _, competition in ipairs({true, false}) do
        for _, quick in ipairs({true, false}) do
            shared.CivvisRivalsTactics = {competition=competition, quick=quick}
            hooks.PartialScreenHooks_OpenReportsList()
            expect("CIVVIS active")
            local tip = controls.RivalsButton.tip
            assert(controls.Connection.tip:find(tip,1,true))
            assert(tip:find(competition and "competition tactics are on" or "competition tactics are off",1,true))
            assert(tip:find("under full fog of war",1,true))
            assert((tip:find("named strategies",1,true) ~= nil) == (not competition))
            assert((tip:find("Faster CIVVIS turns",1,true) ~= nil) == quick)
        end
    end
    shared.CivvisRivalsEngine = "missed turn"
    hooks.PartialScreenHooks_OpenReportsList()
    assert(controls.RivalsButton.text == "CIVVIS partial")
    expect("CIVVIS partial")
    assert(controls.Connection.tip:find("retry automatically") and controls.Connection.tip:find("Civ VI"))
    local rest = shared.CivvisAiFixRest
    shared.CivvisAiFixRest = nil
    for _, reason in ipairs({"unavailable", "time limit", "missing seat", "invalid decision", "wrong seat"}) do
        shared.CivvisRivalsEngine = reason
        hooks.PartialScreenHooks_OpenReportsList()
        assert(controls.RivalsButton.text == "CIVVIS stopped")
        expect("CIVVIS stopped")
        assert(controls.Connection.tip:find("Reload") and controls.Connection.tip:find("Civ VI chooses moves"))
        assert(not controls.Connection.tip:find("named strategies",1,true))
    end
    shared.CivvisRivalsEngine = nil
    hooks.PartialScreenHooks_OpenReportsList()
    assert(controls.RivalsButton.text == "CIVVIS AI fix"
        and controls.RivalsButton.tip == "Open CIVVIS AI fix status, offline Your Elo, Victory pace, and all 9 strategy playbooks.")
    shared.CivvisAiFixRest = rest
    hooks.PartialScreenHooks_OpenReportsList()
    assert(controls.RivalsButton.text == "CIVVIS app" and not controls.RivalsButton.tip:find("named strategies",1,true))
    shared.CivvisAiFixOnly = ",,"
    expect(mode == "split" and "No CIVVIS opponents" or "No computer opponents")
    shared.CivvisAiFixOnly = nil
    shared.CivvisAiFixRest = ",5,"
    expect(prefix .. "   /   Waiting") -- a computer is still using the mod
    hooks.PartialScreenHooks_OpenReportsList()
    assert(controls.RivalsButton.text == "CIVVIS AI fix")
    shared.CivvisAiFixRest = nil
    expect(prefix .. "   /   Waiting")
    row:start(1)
    for key in pairs(ids) do row:active(1,key) end
    expect(prefix .. "   /   Connected")
    shared.CivvisAiFixRest = mode == "split" and ",2,4," or ","
    expect(prefix .. " / CIVVIS app")
    for id in pairs(seats) do row.players[id].IsAlive = constant(false) end
    hooks.PartialScreenHooks_OpenReportsList()
    assert(controls.RivalsButton.text == "CIVVIS AI fix")
    expect(mode == "split" and "No CIVVIS opponents" or "No computer opponents")
end
appReport("mixed", "Mixed AI Strategies")
appReport("split", "CIVVIS + Firaxis")

-- A stale Single Player roster is never evidence that an app plays Hot Seat.
do
    local row = world("mixed", true, true)
    row.env.ExposedMembers.CivvisSoloSeats = {[1]=true}
    row.env.ExposedMembers.CivvisAiFixRest = ","
    row.env.ExposedMembers.CivvisRivalsEngine = "active"
    row.env.ExposedMembers.CivvisRivalsTactics = {competition=true, quick=true}
    local buttons, controls, _, _, _, hooks = reportUI(row)
    hooks.PartialScreenHooks_OpenReportsList()
    assert(controls.RivalsButton.text == "CIVVIS AI fix"
        and controls.RivalsButton.tip == "Open CIVVIS AI fix status, offline Your Elo, Victory pace, and all 9 strategy playbooks.")
    buttons.RivalsButton()
    assert(not controls.Connection.text:find("CIVVIS app") and not controls.Connection.text:find("CIVVIS active"))
end

-- Two humans have met different opponents. Neither the screen nor a read of
-- the previous player's history should survive a pass between their seats.
local function handoff()
    local row=world("mixed",true,true)
    local seat,reads=0,0
    row.env.Game.GetLocalPlayer=function() return seat end
    row.players[4].IsHuman=constant(true)
    row:start(1)
    assert(row:active(1,"WORKS"))
    row.players[0].met[1],row.players[4].met[3]=true,true
    for id=0,5 do
        row.players[id].GetProperty=function(p,key)
            assert(row.open and key=="CivvisRivalsHistory1")
            assert((seat==0 and p.id==1) or (seat==4 and p.id==3),"history read for the wrong player")
            reads=reads+1
            return p.id==1 and "201:LASER/-" or "201:STAGE/SCREEN"
        end
    end
    local buttons,controls,_,ctx,events=reportUI(row)
    for _,id in ipairs({0,4,0}) do
        seat=id
        events.LocalPlayerChanged()
        assert(ctx.hidden and controls.Report.hidden)
        row.open=true
        buttons.RivalsButton()
        assert(controls.Connection.text=="Mixed AI Strategies   /   Connected")
        assert(controls.Title.text==(id==0 and "Known empire 1" or "Known empire 3"))
        assert(controls.Next.tip=="Next: Victory pace")
        assert(controls.Previous.tip=="Previous: HammerTime (Industry)")
        assert(controls.History.text:find(id==0 and "Accelerate the expedition" or "Reinforce defenses"))
        buttons.Next()
        assert(controls.Title.text=="Victory pace" and controls.Page.text=="2  /  11")
        assert(controls.Previous.tip=="Previous: "..(id==0 and "Known empire 1 (Leader 1)" or "Known empire 3 (Leader 3)"))
        assert(controls.Next.tip=="Next: LeapOfFaith (Religion)")
        events.LocalPlayerTurnEnd()
        assert(ctx.hidden and controls.Report.hidden)
        seat=-1
        events.LocalPlayerChanged()
        buttons.RivalsButton()
        assert(controls.Guide.hidden and controls.Page.text=="1  /  10")
    end
    seat,row.open=4,false
    events.LocalPlayerChanged()
    buttons.RivalsButton()
    assert(controls.Guide.hidden and controls.Page.text=="1  /  10")
    assert(reads==3)
end
handoff()

-- Drive the shipped controls and events, including a pass between two
-- people and the game's separate end screen.
local function ratedWorld(hotseat)
    local row = world("mixed", hotseat, hotseat)
    row.endPanel, row.turn, row.seat = {}, 100, 0
    row.env.ExposedMembers.CivvisSoloSeats, row.env.ExposedMembers.CivvisAiFixRest = {true, true, true, true, true}, ","
    row.info.GameSpeeds[1].CostMultiplier = 50
    row.info.Difficulties = {[-44]={DifficultyType="DIFFICULTY_PRINCE"}, [-88]={DifficultyType="DIFFICULTY_DEITY"}}
    row.info.Eras = {[0]={EraType="ERA_ANCIENT"}, [1]={EraType="ERA_MEDIEVAL"}}
    row.env.GameConfiguration.GetStartEra = function() return row.era or 0 end
    row.env.Game.GetLocalPlayer = function() return row.seat end
    row.env.Game.GetWinningTeam = function() if row.winner then return row.winner end end
    for i=0,5 do
        row.players[i].GetTeam = constant(i+10) -- team IDs are not player IDs
        row.env.PlayerConfigurations[i].GetHandicapTypeID = constant(-44)
        row.players[i].GetScore = function() error("read a private score") end
    end
    function row:pace(i, score, science, culture)
        local p = self.players[i]
        p.IsHuman, p.GetScore = constant(true), constant(score)
        p.tech.GetScienceYield, p.culture.GetCultureYield = constant(science), constant(culture)
    end
    -- All that is read of a player, `size` times an ordinary one of Prince by
    -- this Online turn. Only a player's own cities say what they make.
    function row:empire(i, size, person)
        local p, age = self.players[i], math.min(self.turn, 170) / 100
        local grown = size * age^1.3
        self:pace(i, 338.5*grown, 57.2*grown, 47*grown)
        p.IsHuman, p.cities = constant(person == true), {}
        for n=1,math.floor(6*size*age^0.8+0.5) do
            p.cities[n] = {GetYield=person and constant(12*age) or function() error("read a private yield") end}
        end
        p.stats = {GetMilitaryStrength=constant(230*grown), GetNumTechsResearched=constant(math.floor(26*age*size^0.5)),
            GetDiplomaticVictoryPoints=constant(math.floor(2*grown)), GetNumProjectsAdvanced=constant(0)}
        p.culture.GetStaycationers, p.culture.GetTouristsTo = constant(20), constant(math.floor(3*grown))
    end
    function row:meet(count, size)
        for i=1,count or 5 do
            self.players[0].met[i] = true
            self:empire(i, size or 1)
        end
    end
    row:pace(0, 338.5, 57.2, 47)
    return row
end

-- The reading has to follow the outcome of the game.
local function eloFollowsTheGame()
    local function table_(size, theirs, level, turn)
        local row = ratedWorld()
        if level then
            for i=1,5 do row.env.PlayerConfigurations[i].GetHandicapTypeID=constant(level) end
        end
        row.turn = turn or 100
        row:empire(0, size, true)
        row:meet(5, theirs)
        return row
    end
    local function read(row)
        local buttons, c, _, _, events = reportUI(row)
        buttons.RivalsButton()
        assert(c.Next.tip == "Next: Victory pace")
        assert(c.Previous.tip == "Previous: HammerTime (Industry)")
        local now = assert(tonumber(c.Title.text:match("(%d+)$")))
        local win, loss = c.Summary.text:match("A win makes it (%d+), a loss from here (%d+)%.")
        return now, assert(tonumber(win)), assert(tonumber(loss)), events, c
    end
    local function ended(row, team)
        local _, _, _, events, c = read(row)
        events.TeamVictory(team)
        return assert(tonumber(c.FinalElo.text:match("(%d+)$")))
    end
    for _, turn in ipairs({20, 60, 100, 160, 240}) do
        for _, level in ipairs({-44, -88}) do
            local last
            for _, size in ipairs({0.4, 0.7, 1, 1.5, 2.5}) do
                local now, win, loss = read(table_(size, 1, level, turn))
                assert(loss <= now and now <= win, "between what a loss and what a win makes it")
                assert(not last or now > last, "a larger empire at the same table reads higher")
                -- Five CIVVIS opponents, with or without the Deity handicap.
                local best = level == -88 and 3170 or 2230
                assert(win >= best, "as well as the best of those beaten")
                assert(win - loss <= 380 + 10 or win == best, "no game moves anybody further but that")
                assert(ended(table_(size, 1, level, turn), 10) == win, "the win is worth what the page said")
                assert(ended(table_(size, 1, level, turn), 11) == loss, "and so is the loss")
                last = now
            end
            -- The same empire against stronger and weaker tables.
            local ahead, level_, behind = read(table_(1, 0.5, level, turn)), read(table_(1, 1, level, turn)), read(table_(1, 2, level, turn))
            assert(ahead > level_ and level_ > behind, "the others' boards count: turn " .. turn .. ", " .. level .. ": " .. ahead .. ", " .. level_ .. ", " .. behind)
        end
        assert(ended(table_(1, 1, -88, turn), 10) > ended(table_(1, 1, -44, turn), 10) + 100, "beating Deity is worth more")
    end
    -- The way to a victory counts too, one's own and theirs.
    local base = read(table_(1, 1, nil, 160))
    local row = table_(1, 1, nil, 160)
    row.info.Projects.PROJECT_LAUNCH_MARS_BASE, row.info.Projects.PROJECT_LAUNCH_EARTH_SATELLITE = {Index=10}, {Index=11}
    row.players[3].stats.GetNumProjectsAdvanced = constant(1)
    assert(read(row) < base, "a rival's launches")
    row = table_(1, 1, nil, 160)
    row.players[0].culture.GetTouristsTo = constant(18)
    assert(read(row) > base, "one's own tourists")
    row = table_(1, 1, nil, 160)
    row.players[3].stats.GetDiplomaticVictoryPoints = constant(18)
    assert(read(row) < base, "a rival's points in the Congress")
    -- An expedition under way: how fast it goes says who wins, not only how far
    -- it is. Playtest 12 (2026-12-30) was lost to one six light years and one
    -- turn away, while the page gave its player 88%.
    local function race(flights)
        local row = table_(1.5, 1, nil, 156)
        for i, flight in pairs(flights) do
            local stats = row.players[i].stats
            stats.GetScienceVictoryPoints, stats.GetScienceVictoryPointsPerTurn = constant(flight[1]), constant(flight[2])
            stats.GetScienceVictoryPointsTotalNeeded = constant(25)
        end
        return read(row)
    end
    local near, _, lost = race({[3]={19, 9}})
    assert(near - lost <= 40, "a rival a turn from arriving has as good as won: " .. near .. ", " .. lost)
    assert(race({[3]={19, 1}}) > near + 30, "six turns are more than one")
    local ours, won = race({[0]={19, 9}, [3]={19, 1}})
    assert(won - ours <= 40, "and so has the player: " .. ours .. ", " .. won)
    assert(race({[0]={19, 9}, [3]={19, 9}}) < ours, "two that arrive together")
    assert(race({[3]={19, 0}}) == race({[3]={19, -1}}), "none under way")
    -- Nor does it help that only the one who launched has been met.
    for _, turn in ipairs({12, 60, 150}) do
        for _, left in ipairs({1, 10, 50}) do
            local function alone(speed)
                local row = table_(1.5, 1, nil, turn)
                for i=2,5 do row.players[0].met[i] = nil end
                local stats = row.players[1].stats
                stats.GetScienceVictoryPoints, stats.GetScienceVictoryPointsPerTurn = constant(0), constant(speed)
                stats.GetScienceVictoryPointsTotalNeeded = constant(left)
                return read(row)
            end
            assert(alone(1) <= alone(0), "a rival's launch earned points on turn " .. turn .. ", " .. left .. " turns from arriving")
        end
    end
    -- Against the same boards a win over five CIVVIS seats is worth at
    -- least as much as a win over three CIVVIS seats and two stock seats.
    for _, turn in ipairs({30, 100, 160}) do
        local function against(mode)
            local row = table_(1, 1, nil, turn)
            row.mode = mode
            if mode == "split" then
                row.env.ExposedMembers.CivvisSoloSeats, row.env.ExposedMembers.CivvisAiFixRest = {[1]=true, [3]=true, [5]=true}, ",2,4,"
            end
            return read(row)
        end
        local civvis, win = against("mixed")
        local split, promised = against("split")
        assert(math.abs(civvis - split) <= 100, "same boards, close estimates")
        assert(win >= promised and win >= 2230, "a win earns the strongest opponent's rating")
        if turn == 100 then assert(win > promised, "beating the stronger field earns more") end
    end
    -- Rivals out of the game have no chance, and the others are no better off.
    row = table_(1, 1, nil, 160)
    for i=1,3 do
        row.players[i].IsAlive, row.players[i].WasEverAlive = constant(false), constant(true)
        row.players[i].GetScore = function() error("read the fallen") end
    end
    assert(read(row) > base)
    -- Nor does a fall cost the player anything, whoever else they have met: a small one's
    -- makes the others no stronger, and the fallen one remains known.
    for _, turn in ipairs({12, 60, 100, 160}) do
        for _, met in ipairs({1, 2, 4, 5}) do
            for _, sizes in ipairs({{1, 0.05}, {1, 0.3}, {1, 2}, {0.4, 0.3}, {2, 1}}) do
                row = table_(sizes[1], 1, nil, turn)
                row:empire(1, sizes[2])
                for i=met+1,5 do row.players[0].met[i] = nil end
                local function reading()
                    row.details = {}
                    local _, c, _, _, _, lua = reportUI(row)
                    lua.InGameTopOptionsMenu_Show()
                    return assert(tonumber(c.PauseElo.text:match("(%d+)$")))
                end
                local standing = reading()
                row.players[1].IsAlive, row.players[1].WasEverAlive = constant(false), constant(true)
                row.players[1].GetScore = function() error("read the fallen") end
                local fallen = reading()
                assert(fallen >= standing, "a rival's fall cost points on turn " .. turn .. ", " .. met .. " met: " .. standing .. ", " .. fallen)
                if met == 1 and turn == 100 then
                    local b, c = reportUI(row)
                    b.RivalsButton()
                    local promised = tonumber(c.Summary.text:match("a loss from here (%d+)%."))
                    assert(promised and c.Title.tip:find("Compared with 0 of 4 still in play.", 1, true),
                        "a fallen contact still leaves the stakes on the page: " .. tostring(c.Summary.text))
                    assert(ended(row, 12) == promised, "loss after sole contact fell matches the page")
                end
            end
        end
    end
    -- With no chance left the defeat itself changes nothing, however the losers compare.
    row = table_(1, 1, -88, 160)
    row.env.ExposedMembers.CivvisSoloSeats, row.env.ExposedMembers.CivvisAiFixRest = {}, nil
    row:empire(1, 8)
    row.players[0].stats.GetMilitaryStrength = constant(3 * row.players[0].stats.GetMilitaryStrength())
    for _, city in ipairs(row.players[0].cities) do city.GetYield = constant(3 * city.GetYield()) end
    local last = read(row)
    local final = ended(row, 11)
    assert(final <= last, "a defeat earned points: " .. last .. ", " .. final)
    -- Nobody is told of a player they have not met. The met ones stand for them.
    row = table_(1, 1, nil, 160)
    for i=3,5 do
        row.players[0].met[i] = nil
        row.players[i].GetScore = function() error("read a private score") end
        row.players[i].GetStats = function() error("read private figures") end
    end
    local partial = read(row)
    assert(partial ~= base, "two known opponents carry less evidence than five")
    -- One badly beaten neighbour must not stand in for four unbeaten ones.
    local exposed = table_(1, 0.3, nil, 60)
    local commanding = read(exposed)
    for i=2,5 do exposed.players[0].met[i]=nil end
    assert(read(exposed) < commanding, "unmet opponents keep their chances")

    -- Playtest 14 at the handoff. Public totals are rounded and military
    -- strength was absent from the export. Check a range of plausible values.
    for _, strength in ipairs({150, 200, 250}) do
        local game = ratedWorld()
        game.turn, game.off.VICTORY_DIPLOMATIC = 37, true
        game:empire(0, 1, true)
        game:meet(1)
        for i, stats in ipairs({{128, strength, 6, 13, 48, 21, 25, 18}, {63, 110, 2, 8, 0, 7, 8, 4}}) do
            local p = game.players[i-1]
            p.GetScore, p.stats.GetMilitaryStrength = constant(stats[1]), constant(stats[2])
            p.stats.GetNumTechsResearched, p.stats.GetDiplomaticVictoryPoints = constant(stats[4]), constant(0)
            p.tech.GetScienceYield, p.culture.GetCultureYield = constant(stats[7]), constant(stats[8])
            p.culture.GetTouristsTo = constant(0)
            p.treasury = {GetGoldYield=constant(stats[6]), GetTotalMaintenance=constant(0)}
            p.GetTreasury = constant(p.treasury)
            p.cities = {}
            for j=1,stats[3] do p.cities[j] = {GetYield=constant(stats[5]/stats[3])} end
        end
        local score, victory, defeat = read(game)
        if strength == 200 then
            assert(score == 2290 and victory == 2440 and defeat == 2120, "same board as the Rust forecast")
        end
        assert(score > 1944 and defeat < score and score < victory, "a lead over the one known opponent")
        assert(score == read(game), "no history on reopening")
        game:empire(0, 0.35, true)
        assert(read(game) < 1662, "the lineup alone cannot earn Emperor")
    end
end
eloFollowsTheGame()

local function playerElo()
    local row = ratedWorld()
    local buttons, c, _, ctx, events, lua = reportUI(row)
    local function view()
        buttons.RivalsButton()
        assert(not ctx.hidden and not c.EloTable.hidden and c.Guide.hidden and c.ClockRows.hidden)
        return tonumber(c.Title.text:match("(%d+)$"))
    end
    row:empire(0, 1, true)
    local ordinary = view()
    assert(ordinary > 1000 and ordinary < 2230, "an unbonused opening against five CIVVIS seats")
    assert(c.Title.text:find("Your Elo") and c.Status.text:find("Provisional"))
    assert(c.Summary.text:find("No living opponent to compare with yet. All three measures are in line.", 1, true))
    assert(c.Title.tip:find("CIVVIS controls 5 of 5 opponents", 1, true) and c.Title.tip:find("Limited information", 1, true))
    assert(c.EloYou.text==c.EloPrince.text and c.EloYou.text=="339[NEWLINE]57[NEWLINE]47")
    assert(c.EloDeity.text=="606[NEWLINE]145[NEWLINE]153" and c.Page.text=="1  /  11")
    assert(c.Caption.text:find("1,512 recorded games", 1, true))
    buttons.Next()
    assert(c.EloTable.hidden and c.Title.text=="Victory pace" and not c.ClockRows.hidden)
    buttons.Previous()
    assert(not c.EloTable.hidden and c.Title.tip:find("chance of winning") and c.Title.tip:find("opponents you are ahead of", 1, true) and not c.Title.tip:find("rivals", 1, true) and c.Title.tip:find("never uploaded", 1, true))
    for _, v in ipairs({{400,57.2,47,"Score is"}, {338.5,80,47,"Science is"}, {338.5,57.2,66,"Culture is"},
            {338.5,144.6,153.2,"Science and Culture are"}}) do
        row:pace(0, unpack(v))
        assert(view()>=ordinary and c.Summary.text:find(v[4] .. " your strongest"), v[4])
    end
    row:empire(0, 2, true)
    local double = view()
    assert(double>ordinary+100 and view()==double, "opening twice cannot earn points")
    row.info.GameSpeeds[1].CostMultiplier=100
    row.turn=200
    assert(view()==double, "the same game at another speed")
    row.turn=19
    assert(not view() and c.Status.text:find("turn 20") and not c.Title.text:find(tostring(double)))
    row.turn=20
    assert(view() and c.Status.text:find("Early"))
    row.turn=410
    row:empire(0, 0, true)
    assert(view()==400 and c.Summary.text:find("^Below Prince%."), "nothing left to rate")

    -- Rivals are CIVVIS's only while its engine plays them. Without it Civ VI's own AI does, also in Hot Seat.
    local function against(seats, rest, hotseat)
        row=ratedWorld(hotseat)
        row.env.ExposedMembers.CivvisSoloSeats, row.env.ExposedMembers.CivvisAiFixRest = seats, rest
        if hotseat then for i=1,5 do row.players[i].IsHuman=constant(false) end end
        row:empire(0, 1, true)
        row:meet()
        buttons,c,_,ctx,events,lua=reportUI(row)
        return view(), c.Title.tip:match("CIVVIS controls (%d of %d) opponents")
    end
    local all = {true, true, true, true, true}
    local played, count = against(all, ",")
    assert(count=="5 of 5")
    for _, case in ipairs({{{}, nil}, {nil, nil}, {all, ",", true}}) do
        local stock, none = against(case[1], case[2], case[3])
        assert(none=="0 of 5" and stock<played-500, "Civ VI's AI is not rated as CIVVIS")
    end
    local stopped, none = against(all, nil)
    assert(none=="0 of 5" and stopped==played, "an engine that stops late leaves the rating of those it played")

    -- The first result stays: EndGameMenu_Shown, opening Reports and One More Turn change nothing.
    row=ratedWorld()
    row:empire(0, 1, true)
    row:meet()
    buttons,c,_,ctx,events,lua=reportUI(row)
    local before = view()
    buttons.Close()
    events.PlayerDefeat(2)
    assert(c.FinalElo.hidden)
    row.players[2].IsAlive=constant(false)
    row.players[2].WasEverAlive=constant(true)
    events.TeamVictory(10)
    local first = tonumber(c.FinalElo.text:match("^Est%. Elo    (%d+)$"))
    assert(ctx.hidden and c.FinalElo.parent==row.endPanel and first>before)
    assert(c.FinalElo.tip:find("Victory") and c.FinalElo.tip:find("5 AI opponents") and c.FinalElo.tip:find("never uploaded", 1, true))
    row.turn=150
    row:empire(0, 3, true)
    lua.EndGameMenu_Shown()
    assert(view()==first and c.Status.text:find("Turn 100") and c.EloYou.text==c.EloPrince.text)

    local function finish(setup)
        local r = ratedWorld()
        r:empire(0, 1, true)
        r:meet()
        if setup then setup(r) end
        local b, controls, _, _, e, l = reportUI(r)
        if r.winner then l.EndGameMenu_Shown() else e.PlayerDefeat(0) end
        b.RivalsButton()
        assert(controls.FinalElo.hidden==(r.endPanel==nil))
        return tonumber(controls.Title.text:match("(%d+)$")), controls
    end
    local function deity(r)
        for i=1,5 do r.env.PlayerConfigurations[i].GetHandicapTypeID=constant(-88) end
    end
    local win = finish(function(r) r.winner=10 end)
    local lost, result = finish(function(r) r.winner=12 end)
    assert(lost<win and result.Status.text:find("Defeat") and result.Summary.text:find("5 AI opponents at Prince difficulty", 1, true))
    assert(finish(function(r) r.winner=12 r.players[2].tech.GetScienceYield=constant(0) end)>=lost, "a place among the losers")
    local fallen = finish(function(r) r:empire(0, 0, true) r.players[0].IsAlive=constant(false) end)
    assert(fallen<lost, "out of the game, whoever wins it")
    assert(finish(function(r) deity(r) r:empire(0, 0, true) r.players[0].IsAlive=constant(false) end)<1500,
        "Deity opponents are no credit for being beaten by them")
    -- Where nothing can be read of the fallen player, nothing is what they have left. Their
    -- rivals' level would make up for the defeat.
    for _, hard in ipairs({false, true}) do
        local r = ratedWorld()
        r:empire(0, 0.1, true)
        r:meet()
        if hard then deity(r) end
        local b, controls, _, _, e = reportUI(r)
        b.RivalsButton()
        local last = assert(tonumber(controls.Title.text:match("(%d+)$")))
        local p = r.players[0]
        p.IsAlive = constant(false)
        for _, name in ipairs({"GetScore", "GetTechs", "GetCulture", "GetStats", "GetTreasury", "GetCities"}) do p[name] = function() error("no such player") end end
        e.PlayerDefeat(0)
        local final = assert(tonumber(controls.FinalElo.text:match("(%d+)$")))
        assert(final <= last, "being eliminated earned points: " .. last .. ", " .. final)
    end
    local duel = function(r) r.env.PlayerManager.GetWasEverAliveMajors=constant({r.players[0],r.players[2]}) end
    assert(finish(function(r) r.winner=10 duel(r) end)<win, "one opponent is less to beat than five")
    local rating, panel = finish(function(r) r.winner=12 duel(r) end)
    assert(rating<=lost and panel.Summary.text:find("1 AI opponent at"), "winner restored on reload")
    local best = finish(function(r) r.winner=10 r.endPanel=nil deity(r) end)
    assert(best>win+300, "Reports works without the stock end panel")
    rating, panel = finish(function(r) r.winner=10 deity(r) r:empire(0, 4, true) end)
    assert(rating>2044 and panel.Summary.text:find("^Beyond Deity%. 5 AI opponents"))
    rating, panel = finish(function(r)
        r.winner=10
        r.env.PlayerManager.GetWasEverAliveMajors=constant({r.players[0],r.players[1],r.players[2]})
        r.players[1].properties.CivvisHandicapDifficulty=8
        r.players[2].properties.CivvisHandicapStockLevel=0
        r.players[1].IsHuman=constant(true)
        r.env.ExposedMembers.CivvisSoloSeats={[1]=true}
    end)
    assert(rating>win and rating<=best and panel.Summary.text:find("Prince to Deity"), "app seat and split difficulty")
    -- No result counts in a team game or against a level nobody confirmed.
    local alone
    for _, odd in ipairs({function(r) r.players[5].GetTeam=constant(10) end, function(r) r.bonuses="ai8" end}) do
        local won, page = finish(function(r) r.winner=10 odd(r) end)
        alone = alone or won
        assert(won==alone and math.abs(won-1000)<=200 and page.Status.text:find("Your empire only"))
        assert(finish(function(r) r.winner=12 odd(r) end)==won)
    end
    rating,panel=finish(function(r)
        r.winner=10
        for i=1,5 do r.players[i].properties.CivvisHandicapLevel=6 end
    end)
    assert(rating==best and panel.Summary.text:find("Deity"), "use the last measured level above Deity")
    -- A late start says nothing of the empire: the opponents' level and the result remain.
    rating,panel=finish(function(r) r.winner=10 r.era=1 end)
    assert(rating>2220 and rating<=2610 and panel.Caption.text:find("Result only") and panel.EloTable.hidden and not panel.Guide.hidden)
    for _, hard in ipairs({false, true}) do
        rating,panel=finish(function(r) r.winner=12 r.era=1 if hard then deity(r) end end)
        assert(rating<=(hard and 1944 or 1000) and not panel.Summary.text:find("Beyond Deity"), "a loss alone is no proof of strength")
    end

    -- The app borrowed the view when a rival won. Rate the person even
    -- though the local seat at that moment is a computer marked human.
    row=ratedWorld()
    row:empire(0, 1, true)
    row:meet()
    row.seat=1
    row.players[1].IsHuman=constant(true)
    row.env.ExposedMembers.CivvisSoloOpen={seat=1,person=0}
    buttons,c,_,ctx,events,lua=reportUI(row)
    row.details={}
    lua.InGameTopOptionsMenu_Show()
    assert(c.PauseElo.text=="Est. Elo    "..before, "rate the person while the app borrows the view")
    events.TeamVictory(11)
    assert(c.FinalElo.text=="Est. Elo    "..lost and c.FinalElo.tip:find("Defeat"))
    events.LocalPlayerChanged()
    assert(not c.FinalElo.hidden)

    -- Two people in Hot Seat: each has the rating of their own empire.
    row=ratedWorld(true)
    row.env.ExposedMembers.CivvisSoloSeats={[4]=true}
    row.env.ExposedMembers.CivvisSoloOpen={seat=4,person=0}
    row:empire(0, 1, true)
    row:empire(4, 2, true)
    buttons,c,_,ctx,events,lua=reportUI(row)
    assert(view()==alone and c.Summary.text:find("Your empire only"))
    events.PlayerDefeat(4)
    assert(c.FinalElo.hidden)
    row.seat=4
    events.LocalPlayerChanged()
    assert(ctx.hidden and view()>alone)
    local theirs = view()
    events.TeamVictory(14)
    assert(c.FinalElo.text=="Est. Elo    "..theirs and c.FinalElo.tip:find("Your empire only"))
    row.seat=0
    events.LocalPlayerChanged()
    assert(c.FinalElo.hidden and view()==alone)
end
playerElo()

local function pauseElo()
    local row=ratedWorld()
    row:empire(0, 1, true)
    local buttons,c,_,ctx,events,lua=reportUI(row)
    local pause=lua.InGameTopOptionsMenu_Show
    pause()
    assert(c.PauseElo.hidden, "a replacement menu may have no details area")
    row.details={}
    row.env.GameConfiguration.GetStartTurn=constant(3)
    for _, speed in ipairs({50,67,100,150,300}) do
        row.info.GameSpeeds[1].CostMultiplier=speed
        local first=2+math.ceil(speed/5)
        row.turn=first-1
        pause()
        assert(c.PauseElo.text=="First estimate on turn "..first)
        row.turn=first
        pause()
        assert(c.PauseElo.text:find("Early Elo") and not c.PauseElo.hidden)
    end
    row.info.GameSpeeds[1].CostMultiplier=50
    row.turn=62
    row:meet()
    row:empire(0, 2, true)
    pause()
    local large=tonumber(c.PauseElo.text:match("^Est%. Elo    (%d+)$"))
    assert(ctx.hidden and c.PauseElo.parent==row.details and large)
    assert(c.PauseElo.tip:find("Turn 62") and c.PauseElo.tip:find("A win makes it") and c.PauseElo.tip:find("Your Elo"))
    buttons.RivalsButton()
    assert(c.PauseElo.tip:find("Stock AI scale") and c.PauseElo.tip:find("Emperor 1662") and c.PauseElo.tip:find("Deity 1944"))
    assert(c.Title.text=="Your Elo    "..large and c.FinalElo.hidden)
    buttons.Close()
    row:empire(0, 1, true)
    pause()
    assert(tonumber(c.PauseElo.text:match("(%d+)$"))<large, "recheck even on the same turn")
    row.era=1
    pause()
    assert(c.PauseElo.hidden)
    row.era=0
    row.players[0].GetScore=nil
    pause()
    assert(c.PauseElo.hidden)
    row:empire(0, 1, true)
    pause()
    assert(not c.PauseElo.hidden)
    events.TeamVictory(10)
    pause()
    assert(c.PauseElo.hidden and c.FinalElo.text:find("^Est%. Elo    %d+$"))

    row=ratedWorld(true)
    row.details={}
    row:empire(0, 1, true)
    row:empire(4, 2, true)
    buttons,c,_,ctx,events,lua=reportUI(row)
    pause=lua.InGameTopOptionsMenu_Show
    pause()
    assert(c.PauseElo.hidden, "unknown handoff state")
    row.cover={IsHidden=constant(true)}
    pause()
    local mine=c.PauseElo.text
    assert(mine:find("^Est%. Elo    %d+$") and not c.PauseElo.hidden)
    events.LocalPlayerTurnEnd()
    assert(c.PauseElo.hidden)
    row.cover.IsHidden=constant(false)
    pause()
    assert(c.PauseElo.hidden, "do not show another person's rating on the handoff screen")
    row.seat=4
    row.cover.IsHidden=constant(true)
    pause()
    assert(c.PauseElo.text:find("^Est%. Elo    %d+$") and c.PauseElo.text~=mine and not c.PauseElo.hidden)
    events.LocalPlayerChanged()
    assert(c.PauseElo.hidden)
end
pauseElo()

local function modCompat()
    -- BBG Traditional Domination victory counts as domination when standard conquest is off.
    local bbg = world("siege")
    bbg.off.VICTORY_CONQUEST = true
    bbg.info.Victories = {
        VICTORY_CONQUEST = {VictoryType = "VICTORY_CONQUEST"},
        VICTORY_TRADITIONAL_DOMINATION = {VictoryType = "VICTORY_TRADITIONAL_DOMINATION"},
        VICTORY_TECHNOLOGY = {VictoryType = "VICTORY_TECHNOLOGY"},
    }
    bbg:load()
    bbg:start(1)
    assert(bbg.p.properties.CivvisRivalsMemory1 and bbg.p.properties.CivvisRivalsMemory1:match("^siege|"),
        "BBG Traditional Domination keeps siege lane: " .. tostring(bbg.p.properties.CivvisRivalsMemory1))

    -- GAME_TURN_LIMIT = TURNLIMIT_GAMESPEED uses GameSpeed_Turns sum instead of stale GetMaxTurns() = 500.
    local timed = world("moonshot")
    timed.info.GameSpeeds = {[1] = {GameSpeedType = "GAMESPEED_ONLINE", CostMultiplier = 50}}
    timed.info.GameSpeed_Turns = rows({
        {GameSpeedType = "GAMESPEED_ONLINE", TurnsPerIncrement = 100},
        {GameSpeedType = "GAMESPEED_ONLINE", TurnsPerIncrement = 150},
    })
    timed.env.GameConfiguration.GetMaxTurns = constant(500)
    local origGet = timed.env.GameConfiguration.GetValue
    local turnLimitMode = "TURNLIMIT_GAMESPEED"
    timed.env.GameConfiguration.GetValue = function(k)
        if k == "GAME_TURN_LIMIT" then return turnLimitMode end
        return origGet(k)
    end
    timed.turn = 240
    timed:load()
    timed:start(1)
    -- At turn 240 on 250-turn Online speed (age = 478, turnLimit = 500), rival is near end of game, not 1000-turn cap.
    assert(timed.p.properties.CivvisRivalsMemory1 ~= nil, "TURNLIMIT_GAMESPEED runs cleanly")
    turnLimitMode = "TURNLIMIT_NONE"
    timed.turn = 241
    timed:start(1)
    assert(timed.p.properties.CivvisRivalsMemory1 ~= nil, "TURNLIMIT_NONE runs cleanly")

    -- Missing vanilla rows (deleted Temple, deleted Settler, dangling BuildingReplaces, CostMultiplier = 0) never crash.
    local res = world("holy")
    res.info.Buildings = {}
    res.info.BuildingReplaces = rows({{CivUniqueBuildingType = "BUILDING_STAVE_CHURCH", ReplacesBuildingType = "BUILDING_TEMPLE"}})
    res.info.Units = {}
    res.info.GameSpeeds = {[1] = {CostMultiplier = 0}}
    res:addCity(1)
    res:load()
    res:start(1)
    assert(res.observe(1) ~= nil, "observe survives missing Temple/Settler/speed rows")
end
modCompat()
print("CIVVIS AI fix: verified the subscriber scripts, 8 difficulties, 32 victory masks, " .. #choices .. " AI choices and local report.")
