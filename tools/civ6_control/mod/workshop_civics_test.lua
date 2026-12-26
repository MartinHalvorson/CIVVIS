-- The civic orders of the built subscriber Lua, using the players and game events
-- of workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report, player = assert(loadstring(setup .. "\nreturn world, constant, report, player"))()

-- Realistic Gathering Storm Civic DAG (exact Civics / CivicPrereqs costs & edges).
local specs = {
    {"CODE_OF_LAWS", 20, "ERA_ANCIENT", {}},
    {"CRAFTSMANSHIP", 40, "ERA_ANCIENT", {"CODE_OF_LAWS"}},
    {"FOREIGN_TRADE", 40, "ERA_ANCIENT", {"CODE_OF_LAWS"}},
    {"MILITARY_TRADITION", 50, "ERA_ANCIENT", {"CRAFTSMANSHIP"}},
    {"MYSTICISM", 50, "ERA_ANCIENT", {"FOREIGN_TRADE"}},
    {"EARLY_EMPIRE", 70, "ERA_ANCIENT", {"FOREIGN_TRADE"}},
    {"STATE_WORKFORCE", 70, "ERA_ANCIENT", {"CRAFTSMANSHIP"}},
    {"DRAMA_POETRY", 110, "ERA_CLASSICAL", {"EARLY_EMPIRE"}},
    {"GAMES_RECREATION", 110, "ERA_CLASSICAL", {"STATE_WORKFORCE"}},
    {"POLITICAL_PHILOSOPHY", 110, "ERA_CLASSICAL", {"EARLY_EMPIRE", "STATE_WORKFORCE"}},
    {"MILITARY_TRAINING", 120, "ERA_CLASSICAL", {"GAMES_RECREATION", "MILITARY_TRADITION"}},
    {"THEOLOGY", 120, "ERA_CLASSICAL", {"DRAMA_POETRY", "MYSTICISM"}},
    {"DEFENSIVE_TACTICS", 175, "ERA_CLASSICAL", {"GAMES_RECREATION", "POLITICAL_PHILOSOPHY"}},
    {"RECORDED_HISTORY", 175, "ERA_CLASSICAL", {"DRAMA_POETRY", "POLITICAL_PHILOSOPHY"}},
    {"NAVAL_TRADITION", 220, "ERA_MEDIEVAL", {"DEFENSIVE_TACTICS"}},
    {"CIVIL_SERVICE", 300, "ERA_MEDIEVAL", {"DEFENSIVE_TACTICS", "RECORDED_HISTORY"}},
    {"FEUDALISM", 300, "ERA_MEDIEVAL", {"DEFENSIVE_TACTICS"}},
    {"DIVINE_RIGHT", 340, "ERA_MEDIEVAL", {"CIVIL_SERVICE", "THEOLOGY"}},
    {"MERCENARIES", 340, "ERA_MEDIEVAL", {"FEUDALISM", "MILITARY_TRAINING"}},
    {"GUILDS", 420, "ERA_MEDIEVAL", {"CIVIL_SERVICE", "FEUDALISM"}},
    {"MEDIEVAL_FAIRES", 420, "ERA_MEDIEVAL", {"FEUDALISM"}},
    {"EXPLORATION", 440, "ERA_RENAISSANCE", {"MEDIEVAL_FAIRES", "MERCENARIES"}},
    {"REFORMED_CHURCH", 440, "ERA_RENAISSANCE", {"DIVINE_RIGHT", "GUILDS"}},
    {"DIPLOMATIC_SERVICE", 600, "ERA_RENAISSANCE", {"GUILDS"}},
    {"HUMANISM", 600, "ERA_RENAISSANCE", {"GUILDS", "MEDIEVAL_FAIRES"}},
    {"MERCANTILISM", 720, "ERA_RENAISSANCE", {"HUMANISM"}},
    {"THE_ENLIGHTENMENT", 720, "ERA_RENAISSANCE", {"DIPLOMATIC_SERVICE", "HUMANISM"}},
    {"COLONIALISM", 800, "ERA_INDUSTRIAL", {"MERCANTILISM"}},
    {"OPERA_BALLET", 800, "ERA_INDUSTRIAL", {"THE_ENLIGHTENMENT"}},
    {"CIVIL_ENGINEERING", 1010, "ERA_INDUSTRIAL", {"MERCANTILISM"}},
    {"NATIONALISM", 1010, "ERA_INDUSTRIAL", {"THE_ENLIGHTENMENT"}},
    {"NATURAL_HISTORY", 1050, "ERA_INDUSTRIAL", {"COLONIALISM"}},
    {"SCORCHED_EARTH", 1210, "ERA_INDUSTRIAL", {"NATIONALISM"}},
    {"URBANIZATION", 1210, "ERA_INDUSTRIAL", {"CIVIL_ENGINEERING", "NATIONALISM"}},
    {"CONSERVATION", 1540, "ERA_MODERN", {"NATURAL_HISTORY"}},
    {"MASS_MEDIA", 1540, "ERA_MODERN", {"NATURAL_HISTORY", "URBANIZATION"}},
    {"MOBILIZATION", 1540, "ERA_MODERN", {"SCORCHED_EARTH", "URBANIZATION"}},
    {"CAPITALISM", 1580, "ERA_MODERN", {"MASS_MEDIA"}},
    {"CLASS_STRUGGLE", 1640, "ERA_MODERN", {"IDEOLOGY"}},
    {"IDEOLOGY", 1640, "ERA_MODERN", {"MASS_MEDIA", "MOBILIZATION"}},
    {"SUFFRAGE", 1640, "ERA_MODERN", {"IDEOLOGY"}},
    {"TOTALITARIANISM", 1640, "ERA_MODERN", {"IDEOLOGY"}},
    {"NUCLEAR_PROGRAM", 1715, "ERA_MODERN", {"IDEOLOGY"}},
    {"CULTURAL_HERITAGE", 1955, "ERA_ATOMIC", {"CONSERVATION"}},
    {"COLD_WAR", 2185, "ERA_ATOMIC", {"IDEOLOGY"}},
    {"PROFESSIONAL_SPORTS", 2185, "ERA_ATOMIC", {"IDEOLOGY"}},
    {"RAPID_DEPLOYMENT", 2415, "ERA_ATOMIC", {"COLD_WAR"}},
    {"SPACE_RACE", 2415, "ERA_ATOMIC", {"COLD_WAR"}},
    {"ENVIRONMENTALISM", 2880, "ERA_INFORMATION", {"CULTURAL_HERITAGE", "RAPID_DEPLOYMENT"}},
    {"GLOBALIZATION", 2880, "ERA_INFORMATION", {"RAPID_DEPLOYMENT", "SPACE_RACE"}},
    {"SOCIAL_MEDIA", 2880, "ERA_INFORMATION", {"PROFESSIONAL_SPORTS", "SPACE_RACE"}},
    {"SYNTHETIC_TECHNOCRACY", 3000, "ERA_INFORMATION", {"GLOBALIZATION", "SOCIAL_MEDIA"}},
    {"DIGITAL_DEMOCRACY", 3000, "ERA_INFORMATION", {"SOCIAL_MEDIA", "GLOBALIZATION"}},
    {"NEAR_FUTURE_GOVERNANCE", 3100, "ERA_INFORMATION", {"ENVIRONMENTALISM", "GLOBALIZATION"}},
    -- Future Era civics: no static CivicPrereqs; live nodes carry randomized prereqs.
    {"SMART_POWER_DOCTRINE", 3200, "ERA_FUTURE", {"SOCIAL_MEDIA"}},
    {"GLOBAL_WARMING_MITIGATION", 3200, "ERA_FUTURE", {"SMART_POWER_DOCTRINE", "NEAR_FUTURE_GOVERNANCE"}},
    {"CULTURAL_HEGEMONY", 3200, "ERA_FUTURE", {"NEAR_FUTURE_GOVERNANCE"}},
}

local ID, NAME, BEFORE = {}, {}, {}
for index, spec in ipairs(specs) do
    ID[spec[1]], NAME[index] = index, spec[1]
end
for index, spec in ipairs(specs) do
    BEFORE[index] = {}
    for _, pre in ipairs(spec[4]) do
        BEFORE[index][#BEFORE[index] + 1] = assert(ID[pre], pre)
    end
end

local GOVERNS = {"POLITICAL_PHILOSOPHY", "DIVINE_RIGHT", "REFORMED_CHURCH", "EXPLORATION", "TOTALITARIANISM", "CLASS_STRUGGLE",
    "SUFFRAGE", "DIGITAL_DEMOCRACY", "SYNTHETIC_TECHNOCRACY"}

-- Every call a culture object has in the game script, read in a running game on
-- 2026-12-23. The stand-in below may have no other: it once had `CanProgress`, which
-- only the interface has, and orders that never ran in the game passed here.
local gameScript = {}
for call in ([[
    ChangeCurrentCulturalProgress CivicCompletedThisTurn ClearPolicySlot GetAnarchyTurns
    GetCivicCompletedThisTurn GetCultureCost GetCultureYield GetNumPolicySlots GetPolicyToUnlock
    GetProgressingCivic GetSlotPolicy GetTurnsLeftOnCurrentCivic HasBoostBeenTriggered HasCivic
    IsDominantOver IsGovernmentUnlocked IsPolicyActive IsPolicyObsolete IsPolicyUnlocked Reset ReverseBoost
    SetCivic SetCivicCompletedThisTurn SetCulturalProgress SetCurrentGovernment SetProgressingCivic
    TriggerBoost UnlockGovernment UnlockPolicy
]]):gmatch("%S+") do gameScript[call] = true end

-- These civics and everything before them.
local function known(...)
    local has = {}
    local function add(i)
        if has[i] then return end
        has[i] = true
        for _, before in ipairs(BEFORE[i]) do add(before) end
    end
    for _, name in ipairs({...}) do add(ID[name]) end
    return has
end

local function each(list) return function() local i = 0 return function() i = i + 1 return list[i] end end end

-- One turn of a rival that knows `has` and is working on `now`.
local function turn(now, has, options)
    options = options or {}
    local h = world(options.mode or "moonshot")
    if options.faith then
        local seat = options.seat or 1
        local rival = h.players[seat]
        h.faiths = {{Religion = 1, Founder = 3}}
        if not options.noFounder then h.faiths[2] = {Religion = 2, Founder = seat} end
        if not options.noSite then rival.districts = {{GetType = constant(2)}} end
        if options.temple then h:addCity().GetBuildings = constant({HasBuilding = constant(true)}) end
        if options.rocketry then rival.tech.HasTech = constant(true) end
        if options.attack then rival.atWar[3] = true end
        for _, id in ipairs({3, 4}) do
            rival.met[id] = options.unmet ~= id
            h.players[id].GetReligion = constant({GetReligionInMajorityOfCities = constant(1)})
        end
        if options.larger then
            local majors = h.env.PlayerManager.GetAliveMajors()
            h.players[7] = player(7, true, false)
            majors[#majors + 1] = h.players[7]
        end
    end
    if options.dvp then h.players[options.seat or 1].stats.GetDiplomaticVictoryPoints = constant(options.dvp) end
    for _, key in ipairs(options.off or {}) do h.off[key] = true end
    local get = h.env.GameConfiguration.GetValue
    h.env.GameConfiguration.GetValue = function(key)
        if key == "GAMEMODE_TREE_RANDOMIZER" then return options.shuffled end
        return get(key)
    end
    local rows, before, governments = {}, {}, {{GovernmentType = "GOVERNMENT_CHIEFDOM"}}
    local tiers = {POLITICAL_PHILOSOPHY = 1, DIVINE_RIGHT = 2, REFORMED_CHURCH = 2, EXPLORATION = 2,
        TOTALITARIANISM = 3, CLASS_STRUGGLE = 3, SUFFRAGE = 3, DIGITAL_DEMOCRACY = 4, SYNTHETIC_TECHNOCRACY = 4}
    for index, spec in ipairs(specs) do
        if not (options.without or {})[spec[1]] then
            local row = {Index = index, CivicType = "CIVIC_" .. spec[1], Cost = spec[2], EraType = spec[3]}
            rows[index], rows[row.CivicType] = row, row
            -- The tree of the Future Era is drawn in each game and in no table.
            for _, name in ipairs(spec[3] ~= "ERA_FUTURE" and spec[4] or {}) do
                before[#before+1] = {Civic = row.CivicType, PrereqCivic = "CIVIC_" .. name}
            end
        end
    end
    for _, name in ipairs(GOVERNS) do governments[#governments+1] = {PrereqCivic = "CIVIC_" .. name,
        Tier = "Tier" .. tiers[name], Index = #governments} governments[name] = #governments - 1 end
    governments[#governments+1] = {GovernmentType = "GOVERNMENT_OLIGARCHY", Index = #governments,
        PrereqCivic = "CIVIC_POLITICAL_PHILOSOPHY"}
    h.info.Civics = setmetatable({}, {__index = rows, __call = function()
        local i = 0
        return function() repeat i = i + 1 until rows[i] or i > #specs return rows[i] end
    end})
    h.info.CivicPrereqs = each(before)
    h.info.Governments = setmetatable({}, {__index = function(_, i) return governments[i + 1] end, __call = each(governments)})
    if options.missing then h.info[options.missing] = nil end
    local culture = {now = now == nil and -1 or ID[now], orders = 0}
    function culture:HasCivic(i) return has[i] == true end
    function culture:GetProgressingCivic() return self.now end
    function culture:GetTurnsLeftOnCurrentCivic() return options.turns or 4 end
    function culture:CivicCompletedThisTurn() return options.completed == true end
    -- The interface's object: the same rival, with the chooser's own question.
    local seen = setmetatable({CanProgress = function(_, i)
        if has[i] or (options.closed or {})[NAME[i]] then return false end
        for _, name in ipairs(BEFORE[i]) do if not has[name] then return false end end
        return true
    end, GetCurrentGovernment = function() return governments[options.under or "CLASS_STRUGGLE"] or 0 end,
        GetAnarchyTurns = function(_, index)
            if index == #governments - 1 then return options.otherFree and 0 or 3 end
            return 0
        end,
        GetTurnsToProgressCivic = function(self, i)
            assert(self:CanProgress(i), "only price a choice this rival can see")
            return (options.prices or {})[NAME[i]]
        end}, {__index = culture})
    function culture:SetProgressingCivic(i)
        assert(seen:CanProgress(i), "not on offer: " .. tostring(NAME[i]))
        self.now, self.orders = i, self.orders + 1
    end
    if options.missing then culture[options.missing] = nil end
    for call, value in pairs(culture) do
        assert(type(value) ~= "function" or gameScript[call], "the game script has no culture:" .. call)
    end
    local seat = options.seat or 1
    h.players[seat].culture = options.missing ~= "culture" and culture or nil
    if options.missing ~= "report" then
        local read = assert(report:match("(local function read%(object, method, fallback, %.%.%.%).-\nend\n)"))
        local tiers = assert(report:match("(local governmentTiers =.-local function governmentTier%(row%).-\nend\n)"))
        local run = assert(loadstring(read .. tiers .. assert(report:match("(local function civicOpen%(id, index%).-\nend\n)%-%- The war one rival"),
            "the report's own answers") .. "return civicOpen, modern, shortGovernment"))
        setfenv(run, setmetatable({Players = {[seat] = {GetCulture = constant(seen)}},
            GameInfo = h.info}, {__index = h.env}))
        assert(report:find("CivvisRivalsCivicOpen, ExposedMembers.CivvisRivalsModern = civicOpen, modern", 1, true))
        local ui = h.env.ExposedMembers
        ui.CivvisRivalsCivicOpen, ui.CivvisRivalsModern, ui.CivvisRivalsShortGovernment = run()
    end
    h:load()
    h:start(seat)
    return NAME[culture.now], culture.orders
end
local function takes(now, has, want, options)
    local got, orders = turn(now, has, options)
    assert(got == want, tostring(got) .. " instead of " .. tostring(want))
    assert(orders == (want == now and 0 or 1), "one order, and none to go on")
end

-- One point from a diplomatic win, the live chooser can offer Global Warming
-- Mitigation ahead of another government. Future Era prerequisites vary.
do
    local ready = known("SMART_POWER_DOCTRINE", "NEAR_FUTURE_GOVERNANCE", "CLASS_STRUGGLE", "SYNTHETIC_TECHNOCRACY")
    local last = "GLOBAL_WARMING_MITIGATION"
    local other = "CULTURAL_HEGEMONY"
    takes(other, ready, last, {mode = "mixed", dvp = 19})
    takes(last, ready, last, {mode = "swing", dvp = 19})
    for _, options in ipairs({{dvp = 18}, {dvp = 20}, {off = {"VICTORY_DIPLOMATIC"}}, {mode = "moonshot"},
        {mode = "firaxis"}, {mode = "split", seat = 2}, {shuffled = 1}, {missing = "report"},
        {closed = {[last] = true}}, {without = {[last] = true}}}) do
        options.mode, options.dvp = options.mode or "mixed", options.dvp or 19
        takes(other, ready, other, options)
    end
    ready[ID[last]] = true
    takes(other, ready, other, {mode = "mixed", dvp = 19})
end

-- A founder with a Holy Site can answer a rival religion spreading to other
-- empires. In a Small game Brazil reached Feudalism but lacked Mysticism,
-- so the two turns shown for Theology stayed out of reach all game.
do
    local ready = known("DRAMA_POETRY", "FEUDALISM")
    local current = "MEDIEVAL_FAIRES"
    local function seeks(has, want, options, now)
        options = options or {}
        options.mode, options.faith = options.mode or "mixed", true
        takes(now or current, has, want, options)
    end
    seeks(ready, "MYSTICISM")
    -- World Rankings includes the follower in slot 4. Slot 3 is the founder.
    seeks(ready, "MYSTICISM", {unmet = 4})
    seeks(ready, "MYSTICISM", {mode = "split", seat = 1, turns = 2})
    takes(nil, ready, "MYSTICISM", {mode = "mixed", faith = true})
    seeks(ready, "MYSTICISM", {mode = "holy"})
    seeks(ready, "MYSTICISM", nil, "MYSTICISM")
    seeks(known("FEUDALISM", "MYSTICISM"), "DRAMA_POETRY")
    seeks(known("FEUDALISM", "DRAMA_POETRY", "MYSTICISM"), "THEOLOGY")
    seeks(known("FEUDALISM", "THEOLOGY"), current)
    seeks(known("DRAMA_POETRY", "DEFENSIVE_TACTICS"), "FEUDALISM", nil, "FEUDALISM")
    seeks(known("IDEOLOGY"), "CLASS_STRUGGLE", nil, "TOTALITARIANISM")
    for _, options in ipairs({{noFounder = true}, {noSite = true}, {temple = true}, {rocketry = true},
        {attack = true}, {larger = true},
        {unmet = 3}, {off = {"VICTORY_RELIGIOUS"}}, {mode = "siege"}, {mode = "moonshot"},
        {mode = "firaxis"}, {mode = "split", seat = 2}, {seat = 0}, {seat = 6}, {dvp = 19}, {shuffled = true},
        {missing = "report"}, {turns = 1}, {turns = 0}, {missing = "GetTurnsLeftOnCurrentCivic"},
        {closed = {MYSTICISM = true}}, {without = {FEUDALISM = true}}, {without = {THEOLOGY = true}}}) do
        seeks(ready, current, options)
    end
end

-- A first six-slot government without chasing its prerequisites. The chooser
-- may price Divine Right as one turn even when the listed base cost is 340.
do
    local ready = known("FEUDALISM", "CIVIL_SERVICE", "THEOLOGY")
    local options = {completed = true, under = "POLITICAL_PHILOSOPHY", prices = {DIVINE_RIGHT = 3}}
    local function selectCivic(overrides, has, now, want)
        local args = {}
        for k, v in pairs(options) do args[k] = v end
        for k, v in pairs(overrides) do args[k] = v end
        takes(now or "GUILDS", has or ready, want or now or "GUILDS", args)
    end
    selectCivic({}, ready, "GUILDS", "DIVINE_RIGHT")
    selectCivic({turns = 0}, ready, "THEOLOGY", "DIVINE_RIGHT")
    selectCivic({}, ready, "DIVINE_RIGHT")
    selectCivic({}, known("CIVIL_SERVICE", "THEOLOGY"))
    selectCivic({}, known("MERCENARIES", "MEDIEVAL_FAIRES"))
    local both = known("MERCENARIES", "MEDIEVAL_FAIRES", "CIVIL_SERVICE", "THEOLOGY")
    selectCivic({prices = {EXPLORATION = 1, DIVINE_RIGHT = 2}}, both, "GUILDS", "EXPLORATION")
    selectCivic({prices = {EXPLORATION = 1}}, both, "DIVINE_RIGHT")
    selectCivic({prices = {EXPLORATION = 1}}, known("MERCENARIES", "MEDIEVAL_FAIRES", "DIVINE_RIGHT"))
    for _, args in ipairs({{turns = 1}, {completed = false}, {otherFree = true}, {prices = {}}, {prices = {DIVINE_RIGHT = 4}},
        {prices = {DIVINE_RIGHT = 0}}, {prices = {DIVINE_RIGHT = -1}}, {prices = {DIVINE_RIGHT = "2"}},
        {under = "none"}, {under = "DIVINE_RIGHT"}, {under = "CLASS_STRUGGLE"}, {shuffled = true},
        {closed = {DIVINE_RIGHT = true}}, {mode = "siege"}, {mode = "firaxis"}, {seat = 0},
        {mode = "split", seat = 2}, {missing = "report"}, {missing = "CivicCompletedThisTurn"},
        {missing = "GetTurnsLeftOnCurrentCivic"}}) do selectCivic(args) end
end

-- With no cheap government on offer the game's own order stands up to Ideology.
for _, mode in ipairs({"moonshot", "tourist", "holy", "swing", "siege"}) do
    takes("MYSTICISM", known("FOREIGN_TRADE"), "MYSTICISM", {mode = mode})
    takes("OPERA_BALLET", known("THE_ENLIGHTENMENT"), "OPERA_BALLET", {mode = mode})
    takes(nil, known("MASS_MEDIA", "MOBILIZATION"), nil, {mode = mode})
end

-- With Ideology a rival takes Class Struggle, whatever the game picked.
local modern = known("IDEOLOGY")
for _, now in ipairs({"TOTALITARIANISM", "SUFFRAGE", "OPERA_BALLET"}) do takes(now, modern, "CLASS_STRUGGLE") end
takes(nil, modern, "CLASS_STRUGGLE")
takes("CLASS_STRUGGLE", modern, "CLASS_STRUGGLE")
for _, mode in ipairs({"tourist", "holy", "swing"}) do takes("TOTALITARIANISM", modern, "CLASS_STRUGGLE", {mode = mode}) end
-- Not one that lives by war.
takes("TOTALITARIANISM", modern, "TOTALITARIANISM", {mode = "siege"})

-- In the race for space it goes on to Synthetic Technocracy by the cheapest civic on the way.
local communist = known("CLASS_STRUGGLE")
takes("TOTALITARIANISM", communist, "COLD_WAR")
takes("COLD_WAR", communist, "COLD_WAR")
takes("DIGITAL_DEMOCRACY", known("CLASS_STRUGGLE", "GLOBALIZATION", "SOCIAL_MEDIA"), "SYNTHETIC_TECHNOCRACY")
takes("TOTALITARIANISM", communist, "PROFESSIONAL_SPORTS", {closed = {COLD_WAR = true}})
-- Equal costs: the first in the game's list.
takes("OPERA_BALLET", known("CLASS_STRUGGLE", "COLD_WAR", "PROFESSIONAL_SPORTS"), "RAPID_DEPLOYMENT")

-- After that no civic that would change its government again, as long as there is another.
local done = known("SYNTHETIC_TECHNOCRACY", "CLASS_STRUGGLE")
for _, now in ipairs({"DIGITAL_DEMOCRACY", "TOTALITARIANISM", "SUFFRAGE"}) do takes(now, done, "MILITARY_TRADITION") end
takes("DIGITAL_DEMOCRACY", done, "MILITARY_TRADITION", {under = "SYNTHETIC_TECHNOCRACY"})
-- Fallen back to an early government, or without one: the next modern one is welcome.
for _, under in ipairs({"POLITICAL_PHILOSOPHY", "DIVINE_RIGHT", "none"}) do
    takes("TOTALITARIANISM", done, "TOTALITARIANISM", {under = under})
    takes("DIGITAL_DEMOCRACY", communist, "COLD_WAR", {under = under})
end
takes("OPERA_BALLET", done, "OPERA_BALLET")
takes(nil, done, nil)
takes("TOTALITARIANISM", communist, "MILITARY_TRADITION", {mode = "tourist"})
takes("COLD_WAR", communist, "COLD_WAR", {mode = "tourist"})
local all = {}
for index, spec in ipairs(specs) do all[index] = spec[1] ~= "TOTALITARIANISM" end
takes("TOTALITARIANISM", all, "TOTALITARIANISM")
-- What the tree still hides is not on offer, although no table says why.
local ends = {}
for index, spec in ipairs(specs) do ends[index] = spec[3] ~= "ERA_FUTURE" and spec[1] ~= "TOTALITARIANISM" and spec[1] ~= "SOCIAL_MEDIA"
    and spec[1] ~= "NEAR_FUTURE_GOVERNANCE" end
takes("TOTALITARIANISM", ends, "SOCIAL_MEDIA")

-- Without a Science Victory there is no race for space, and Communism is enough.
takes("TOTALITARIANISM", communist, "MILITARY_TRADITION", {off = {"VICTORY_TECHNOLOGY"}})
-- Rules without the Information Era governments, or without Communism.
takes("COLD_WAR", communist, "COLD_WAR", {without = {SYNTHETIC_TECHNOCRACY = true, DIGITAL_DEMOCRACY = true}})
takes("TOTALITARIANISM", communist, "MILITARY_TRADITION", {without = {SYNTHETIC_TECHNOCRACY = true, DIGITAL_DEMOCRACY = true}})

-- The Tech and Civic Shuffle mode draws another tree.
for _, on in ipairs({true, 1, "1"}) do takes("TOTALITARIANISM", modern, "TOTALITARIANISM", {shuffled = on == true and 1 or on}) end
for _, off in ipairs({false, 0, "0"}) do takes("TOTALITARIANISM", modern, "CLASS_STRUGGLE", {shuffled = off}) end
-- Never the player's own seat or a city-state.
for _, seat in ipairs({0, 6}) do takes("TOTALITARIANISM", modern, "TOTALITARIANISM", {seat = seat}) end
-- Whatever is missing, nothing is ordered and nothing breaks.
for _, call in ipairs({"HasCivic", "GetProgressingCivic", "SetProgressingCivic", "CivicPrereqs", "Governments", "culture", "report"}) do
    takes("TOTALITARIANISM", modern, "TOTALITARIANISM", {missing = call})
end
print("ok: civic orders")
