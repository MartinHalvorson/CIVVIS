-- Direct civic steering of the built subscriber Lua, using the players and
-- game events of workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()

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

local GS_ONLY = {
    [ID.ENVIRONMENTALISM] = true,
    [ID.SYNTHETIC_TECHNOCRACY] = true,
    [ID.NEAR_FUTURE_GOVERNANCE] = true,
    [ID.SMART_POWER_DOCTRINE] = true,
    [ID.GLOBAL_WARMING_MITIGATION] = true,
    [ID.CULTURAL_HEGEMONY] = true,
}

-- The live civic tree names civics by hash (CivilopediaPage_Civic.lua:16-19,
-- CivicsTree.lua:1584, :1619-1623), while PlayerCulture calls take Index.
local function hash(index) return -1000033 * index end
local function hashes(list)
    local out = {}
    for i, index in ipairs(list or {}) do out[i] = hash(index) end
    return out
end

local function buildTree(info, options)
    local rows, prereqs, nodes = {}, {}, {}
    local baseOnly = options.baseOnly == true
    for index, spec in ipairs(specs) do
        if not (baseOnly and GS_ONLY[index]) then
            local row = {Index = index, CivicType = "CIVIC_" .. spec[1], Cost = spec[2], EraType = spec[3]}
            rows[index], rows[row.CivicType], rows[hash(index)] = row, row, row
            nodes[#nodes + 1] = {CivicType = hash(index), PrereqCivicTypes = hashes(BEFORE[index])}
            if spec[3] ~= "ERA_FUTURE" then
                for _, pre in ipairs(BEFORE[index]) do
                    if not (baseOnly and GS_ONLY[pre]) then
                        prereqs[#prereqs + 1] = {Civic = row.CivicType, PrereqCivic = "CIVIC_" .. NAME[pre]}
                    end
                end
            end
        end
    end
    local function each(list) return function() local i = 0 return function() i = i + 1 return list[i] end end end
    info.Civics = setmetatable({}, {__index = rows, __call = each(rows)})
    if not options.missingPrereqs then info.CivicPrereqs = each(prereqs) end
    return nodes
end

local function closure(targets)
    local has = {}
    local function add(i)
        if has[i] then return end
        has[i] = true
        for _, pre in ipairs(BEFORE[i]) do add(pre) end
    end
    for _, t in ipairs(targets) do add(t) end
    return has
end

local function turn(now, has, options)
    options = options or {}
    local h = world(options.mode or "moonshot")
    for _, key in ipairs(options.off or {}) do h.off[key] = true end
    if options.shuffled ~= nil then
        local get = h.env.GameConfiguration.GetValue
        h.env.GameConfiguration.GetValue = function(key)
            if key == "GAMEMODE_TREE_RANDOMIZER" then return options.shuffled end
            return get(key)
        end
    end
    local nodes = buildTree(h.info, options)
    local own = {}
    for k, v in pairs(has or {}) do own[k] = v end
    local culture = {now = now, has = own, orders = 0}
    if options.turns then culture.GetTurnsLeft = constant(options.turns) end
    function culture:HasCivic(i) return self.has[i] == true end
    function culture:GetProgressingCivic() return self.now end
    function culture:CanProgress(i)
        if options.blocked and options.blocked[i] then return false end
        for _, pre in ipairs(BEFORE[i] or {}) do if not self.has[pre] then return false end end
        return not self.has[i]
    end
    local legal = culture.CanProgress
    function culture:SetProgressingCivic(i)
        assert(legal(self, i), "illegal civic order: " .. tostring(NAME[i]))
        assert(not self.has[i], "already completed civic: " .. tostring(NAME[i]))
        self.now, self.orders = i, self.orders + 1
    end
    if options.founder then
        h.faiths = {{Religion=1, Founder=3}, {Religion=2, Founder=1}}
        if options.science then h.p.properties.CivvisRivalsMemory1 = "moonshot|moonshot|0|0" end
        local city = h:addCity()
        if options.converted then city.GetReligion = constant({GetMajorityReligion = constant(1)}) end
        if options.temple then city.GetBuildings = constant({HasBuilding = function(_, i) return i == 4 end}) end
        if not options.noSite then h.p.districts = {{GetType = constant(2)}} end
        if options.attacked then
            table.insert(h.p.districts, {GetType = constant(3), GetDamage = constant(10)})
        end
    end
    if options.ui then
        -- Only the UI has a full, read-only culture object in this case.
        local shown = {HasCivic = culture.HasCivic, CanProgress = legal, has = own,
            GetTurnsLeft = culture.GetTurnsLeft, GetProgressingCivic = constant(options.shown or now)}
        if options.hidden then shown.IsCivicRevealed = constant(false) end
        if options.invalid then shown.CanProgress = constant(1) end
        if options.denied then culture.CanProgress = constant(false) end
        local ui = {IsHuman = constant(options.human or false), GetCulture = constant(shown)}
        local text = assert(report:match("(local function civicChoices%(id%).-\nend\n)"))
        local get = assert(loadstring(text .. "return civicChoices"))
        setfenv(get, setmetatable({Players = {[1] = ui}}, {__index = h.env}))
        h.env.ExposedMembers.CivvisRivalsCivicChoices = get()
    end
    if options.missing then culture[options.missing] = nil end
    local seat = options.seat or 1
    if options.missingCulture then
        h.players[seat].culture = nil
    else
        h.players[seat].culture = culture
    end
    if options.interface then
        local seen = setmetatable({IsCivicRevealed = function(_, i)
            if specs[i][3] ~= "ERA_FUTURE" then return true end
            for _, pre in ipairs(BEFORE[i]) do if culture.has[pre] then return true end end
            return false
        end}, {__index = culture})
        local env = setmetatable({
            Players = {[seat] = {GetCulture = constant(seen)}},
            GameInfo = h.info,
            Game = {GetCulture = constant({GetActiveCivicNodes = constant(nodes)})},
        }, {__index = h.env})
        local text = assert(report:match("(local function beyondCivics%(id%).-\nend\n)"))
        local run = assert(loadstring(text .. "return beyondCivics"))
        setfenv(run, env)
        h.env.ExposedMembers.CivvisRivalsBeyondCivics = options.interface == true and run() or options.interface
    end
    h:load()
    h:start(seat)
    return culture, h
end

-- Helper: simulate stepping through every civic a lane steers until it stops.
local function traceLane(mode, startHas, options)
    options = options or {}
    options.mode = mode
    local c, h = turn(-1, startHas or {}, options)
    local pureOff = {[ID.NAVAL_TRADITION] = true, [ID.OPERA_BALLET] = true, [ID.NUCLEAR_PROGRAM] = true}
    local distractors = {ID.NAVAL_TRADITION, ID.OPERA_BALLET, ID.NUCLEAR_PROGRAM, ID.GAMES_RECREATION}
    local picked, guard = {}, 0
    while guard < 80 do
        guard = guard + 1
        if c.now == -1 or c.has[c.now] then
            local pick = -1
            for _, d in ipairs(distractors) do
                if c:CanProgress(d) then pick = d break end
            end
            c.now = pick
            h.turn = h.turn + 1
            h:start(1)
            if c.now == -1 or (pureOff[pick] and c.now == pick) then break end
        end
        picked[#picked + 1] = NAME[c.now]
        c.has[c.now] = true
    end
    return picked, c
end

-- 1. Cheap Ancient Era civics stay the AI's own choice.
assert(turn(ID.CODE_OF_LAWS, {}).orders == 0, "Code of Laws stays the AI's choice")
assert(turn(ID.MYSTICISM, {true, false, true}).orders == 0, "Mysticism (50) stays the AI's choice")
assert(turn(ID.MILITARY_TRADITION, {true, true}).orders == 0, "Military Tradition (50) stays the AI's choice")
assert(turn(ID.EARLY_EMPIRE, {true, false, true}).orders == 0, "Early Empire (70) stays the AI's choice")
assert(turn(-1, {true}).orders == 0, "idle rival with cheap next step stays untouched")

-- 2. Steers off expensive dead-end civic onto cheapest available prereq (even when cheap!).
local c, h = turn(ID.THEOLOGY, closure({ID.EARLY_EMPIRE, ID.MYSTICISM, ID.DRAMA_POETRY}), {mode = "moonshot"})
assert(c.now == ID.CRAFTSMANSHIP and c.orders == 1, "off Theology (120) onto Craftsmanship (40) for Political Philosophy")
h.turn = h.turn + 1
h:start(1)
assert(c.orders == 1, "standing order is not re-issued")
c.has[ID.CRAFTSMANSHIP], c.now, h.turn = true, ID.THEOLOGY, h.turn + 1
h:start(1)
assert(c.now == ID.STATE_WORKFORCE, "then State Workforce (70)")
c.has[ID.STATE_WORKFORCE], c.now, h.turn = true, -1, h.turn + 1
h:start(1)
assert(c.now == ID.POLITICAL_PHILOSOPHY, "idle rival gets Political Philosophy (110)")

-- 3. Deterministic tie-break by lowest index when costs are equal.
local prePP = closure({ID.CODE_OF_LAWS})
-- Both Craftsmanship (index 2, cost 40) and Foreign Trade (index 3, cost 40) needed for Political Philosophy;
-- trigger steering via an expensive current civic not in Political Philosophy closure.
local tieHas = closure({ID.EARLY_EMPIRE, ID.DRAMA_POETRY, ID.MYSTICISM})
tieHas[ID.CRAFTSMANSHIP] = nil
assert(turn(ID.THEOLOGY, tieHas, {mode = "moonshot"}).now == ID.CRAFTSMANSHIP)
-- Already-needed civic stays untouched (0 orders).
assert(turn(ID.POLITICAL_PHILOSOPHY, closure({ID.EARLY_EMPIRE, ID.STATE_WORKFORCE}), {mode = "moonshot"}).orders == 0,
    "already progressing a needed civic is left alone")

-- 4. Lane-specific progression tests.
local hasAncient = closure({ID.EARLY_EMPIRE, ID.STATE_WORKFORCE})

-- Moonshot (Science): Political Philosophy -> Feudalism -> Enlightenment -> Ideology -> Class Struggle
-- -> Space Race -> Globalization -> Synthetic Technocracy.
local moonOrder, moonC = traceLane("moonshot", hasAncient)
local moonIdx = {}
for i, name in ipairs(moonOrder) do moonIdx[name] = i end
assert(moonIdx.POLITICAL_PHILOSOPHY == 1, "moonshot starts with Political Philosophy")
assert(moonIdx.FEUDALISM < moonIdx.THE_ENLIGHTENMENT, "moonshot takes Feudalism before Enlightenment")
assert(moonIdx.THE_ENLIGHTENMENT < moonIdx.IDEOLOGY, "moonshot takes Enlightenment before Ideology")
assert(moonIdx.IDEOLOGY < moonIdx.CLASS_STRUGGLE, "moonshot takes Class Struggle after Ideology")
assert(moonIdx.CLASS_STRUGGLE < moonIdx.SPACE_RACE, "moonshot takes Space Race after Class Struggle")
assert(moonIdx.SPACE_RACE < moonIdx.GLOBALIZATION, "moonshot takes Globalization after Space Race")
assert(moonIdx.GLOBALIZATION < moonIdx.SYNTHETIC_TECHNOCRACY, "moonshot finishes with Synthetic Technocracy")
assert(not moonC.has[ID.THEOLOGY] and not moonC.has[ID.MERCENARIES] and not moonC.has[ID.CONSERVATION],
    "moonshot skips religious, military and culture-only branches")
assert(not moonC.has[ID.GLOBAL_WARMING_MITIGATION], "moonshot never chases Future Era diplo civic")

-- Tourist (Culture): Political Philosophy -> Feudalism -> Humanism -> Natural History
-- -> Conservation -> Cultural Heritage -> Cold War -> Social Media -> Environmentalism.
local tourOrder, tourC = traceLane("tourist", hasAncient)
local tourIdx = {}
for i, name in ipairs(tourOrder) do tourIdx[name] = i end
assert(tourIdx.POLITICAL_PHILOSOPHY == 1, "tourist starts with Political Philosophy")
assert(tourIdx.FEUDALISM < tourIdx.HUMANISM, "tourist takes Feudalism before Humanism")
assert(tourIdx.HUMANISM < tourIdx.NATURAL_HISTORY, "tourist takes Natural History after Humanism")
assert(tourIdx.NATURAL_HISTORY < tourIdx.CONSERVATION, "tourist takes Conservation after Natural History")
assert(tourIdx.CONSERVATION < tourIdx.CULTURAL_HERITAGE, "tourist takes Cultural Heritage after Conservation")
assert(tourIdx.CULTURAL_HERITAGE < tourIdx.COLD_WAR, "tourist takes Cold War after Cultural Heritage")
assert(tourIdx.COLD_WAR < tourIdx.SOCIAL_MEDIA, "tourist takes Social Media after Cold War")
assert(tourIdx.SOCIAL_MEDIA < tourIdx.ENVIRONMENTALISM, "tourist finishes with Environmentalism")
assert(not tourC.has[ID.THEOLOGY] and not tourC.has[ID.CLASS_STRUGGLE] and not tourC.has[ID.SYNTHETIC_TECHNOCRACY],
    "tourist skips off-path religious and science-only civics")

-- Holy (Religion): Political Philosophy -> Theology -> Feudalism -> Reformed Church -> Enlightenment -> Ideology.
local holyOrder, holyC = traceLane("holy", hasAncient)
local holyIdx = {}
for i, name in ipairs(holyOrder) do holyIdx[name] = i end
assert(holyIdx.POLITICAL_PHILOSOPHY == 1, "holy starts with Political Philosophy")
assert(holyIdx.THEOLOGY < holyIdx.FEUDALISM, "holy beelines Theology (Temples/Apostles) before Feudalism")
assert(holyIdx.FEUDALISM < holyIdx.REFORMED_CHURCH, "holy takes Reformed Church (Theocracy) after Feudalism")
assert(holyIdx.REFORMED_CHURCH < holyIdx.THE_ENLIGHTENMENT, "holy takes Enlightenment after Reformed Church")
assert(holyIdx.THE_ENLIGHTENMENT < holyIdx.IDEOLOGY, "holy finishes with Ideology")
assert(not holyC.has[ID.MERCENARIES] and not holyC.has[ID.CONSERVATION], "holy skips off-path military/culture")

-- Siege (Domination): Political Philosophy -> Feudalism -> Mercenaries -> Nationalism -> Mobilization -> Totalitarianism.
local siegeOrder, siegeC = traceLane("siege", hasAncient)
local siegeIdx = {}
for i, name in ipairs(siegeOrder) do siegeIdx[name] = i end
assert(siegeIdx.POLITICAL_PHILOSOPHY == 1, "siege starts with Political Philosophy")
assert(siegeIdx.FEUDALISM < siegeIdx.MERCENARIES, "siege takes Mercenaries right after Feudalism")
assert(siegeIdx.MERCENARIES < siegeIdx.NATIONALISM, "siege takes Nationalism (Corps) after Mercenaries")
assert(siegeIdx.NATIONALISM < siegeIdx.MOBILIZATION, "siege takes Mobilization (Armies) after Nationalism")
assert(siegeIdx.MOBILIZATION < siegeIdx.TOTALITARIANISM, "siege finishes with Totalitarianism (Fascism)")
assert(not siegeC.has[ID.THEOLOGY] and not siegeC.has[ID.CONSERVATION] and not siegeC.has[ID.SPACE_RACE],
    "siege skips off-path religion/culture/space")

-- Swing (Diplomacy) static stages + Future Era Global Warming Mitigation via beyondCivics.
local swingOrder, swingC = traceLane("swing", hasAncient)
local swingIdx = {}
for i, name in ipairs(swingOrder) do swingIdx[name] = i end
assert(swingIdx.POLITICAL_PHILOSOPHY == 1, "swing starts with Political Philosophy")
assert(swingIdx.FEUDALISM < swingIdx.DIPLOMATIC_SERVICE, "swing takes Diplomatic Service after Feudalism")
assert(swingIdx.DIPLOMATIC_SERVICE < swingIdx.CIVIL_ENGINEERING, "swing takes Civil Engineering (Statue of Liberty)")
assert(swingIdx.CIVIL_ENGINEERING < swingIdx.IDEOLOGY, "swing takes Ideology after Civil Engineering")
assert(swingIdx.IDEOLOGY < swingIdx.SUFFRAGE, "swing takes Suffrage (Democracy) after Ideology")
assert(swingIdx.SUFFRAGE < swingIdx.GLOBALIZATION, "swing takes Globalization after Suffrage")
assert(swingIdx.GLOBALIZATION < swingIdx.NEAR_FUTURE_GOVERNANCE, "swing reaches Near Future Governance")
assert(not swingC.has[ID.GLOBAL_WARMING_MITIGATION], "without UI interface, Future Era civic is not ordered")

-- 5. Future Era (`beyondCivics`) for Diplomatic seat: hidden -> uncover -> follow randomized prereq -> stop.
local preFuture = closure({ID.NEAR_FUTURE_GOVERNANCE, ID.SUFFRAGE})
-- SMART_POWER_DOCTRINE needs SOCIAL_MEDIA; GLOBAL_WARMING_MITIGATION needs SMART_POWER_DOCTRINE & NEAR_FUTURE_GOVERNANCE.
-- With NEAR_FUTURE_GOVERNANCE done, GLOBAL_WARMING_MITIGATION is revealed, but SMART_POWER_DOCTRINE is still hidden
-- until SOCIAL_MEDIA is completed (because SOCIAL_MEDIA is its sole prereq!).
local futC, futH = turn(ID.CULTURAL_HEGEMONY, preFuture, {mode = "swing", interface = true})
-- GLOBAL_WARMING_MITIGATION is revealed (NEAR_FUTURE_GOVERNANCE is done), SMART_POWER_DOCTRINE is hidden ->
-- beyondCivics adds ERA_INFORMATION civics (SOCIAL_MEDIA needs PROFESSIONAL_SPORTS, which is cheaper/available first?
-- Wait: SOCIAL_MEDIA's prereq PROFESSIONAL_SPORTS is Atomic (2185) and SOCIAL_MEDIA is Information (2880);
-- need(SOCIAL_MEDIA) recurses through static/live nodes to PROFESSIONAL_SPORTS!).
assert(futC.now == ID.PROFESSIONAL_SPORTS, "hidden Future prereq uncovers through Information Era chain: " .. tostring(NAME[futC.now]))
futC.has[ID.PROFESSIONAL_SPORTS], futC.now, futH.turn = true, ID.CULTURAL_HEGEMONY, futH.turn + 1
futH:start(1)
assert(futC.now == ID.SOCIAL_MEDIA, "finish Social Media to uncover Smart Power Doctrine")
futC.has[ID.SOCIAL_MEDIA], futC.now, futH.turn = true, ID.CULTURAL_HEGEMONY, futH.turn + 1
futH:start(1)
assert(futC.now == ID.SMART_POWER_DOCTRINE, "Smart Power Doctrine uncovered: take it on the way to Global Warming Mitigation")
futC.has[ID.SMART_POWER_DOCTRINE], futC.now, futH.turn = true, ID.CULTURAL_HEGEMONY, futH.turn + 1
futH:start(1)
assert(futC.now == ID.GLOBAL_WARMING_MITIGATION, "take Global Warming Mitigation (+1 Diplomatic Victory Point)")
futC.has[ID.GLOBAL_WARMING_MITIGATION], futC.now, futH.turn = true, ID.CULTURAL_HEGEMONY, futH.turn + 1
futH:start(1)
assert(futC.now == ID.CULTURAL_HEGEMONY, "once Global Warming Mitigation is done, leave the rest alone")

-- Empty beyondCivics returns no order; non-swing lane ignores beyondCivics.
assert(turn(ID.CULTURAL_HEGEMONY, closure({ID.NEAR_FUTURE_GOVERNANCE, ID.SUFFRAGE, ID.SOCIAL_MEDIA, ID.SMART_POWER_DOCTRINE}),
    {mode = "swing", interface = function() return {} end}).orders == 0, "empty interface orders nothing")
assert(turn(ID.CULTURAL_HEGEMONY, closure({ID.SYNTHETIC_TECHNOCRACY, ID.CLASS_STRUGGLE, ID.NEAR_FUTURE_GOVERNANCE, ID.SMART_POWER_DOCTRINE}),
    {mode = "moonshot", interface = true}).orders == 0, "moonshot does not chase Global Warming Mitigation")

-- 6. Disabled victories: score fallback works and never chases disabled specialist civics.
local allOff = {"VICTORY_RELIGIOUS", "VICTORY_CULTURE", "VICTORY_TECHNOLOGY", "VICTORY_DIPLOMATIC", "VICTORY_CONQUEST"}
local scoreOrder, scoreC = traceLane("tourist", hasAncient, {off = allOff})
local scoreIdx = {}
for i, name in ipairs(scoreOrder) do scoreIdx[name] = i end
assert(scoreIdx.POLITICAL_PHILOSOPHY == 1 and scoreIdx.FEUDALISM and scoreIdx.THE_ENLIGHTENMENT
    and scoreIdx.IDEOLOGY and scoreIdx.GLOBALIZATION, "score fallback still hits core economic milestones")
assert(not scoreC.has[ID.THEOLOGY] and not scoreC.has[ID.CONSERVATION] and not scoreC.has[ID.MERCENARIES]
    and not scoreC.has[ID.SYNTHETIC_TECHNOCRACY], "score fallback skips specialist-only civics")

-- Disabling Culture Victory stops tourist mode from chasing Conservation/Cultural Heritage.
local noCult = turn(ID.NAVAL_TRADITION, closure({ID.HUMANISM, ID.MERCANTILISM, ID.COLONIALISM, ID.NATURAL_HISTORY}),
    {mode = "tourist", off = {"VICTORY_CULTURE"}})
assert(noCult.now ~= ID.CONSERVATION, "with Culture Victory disabled, does not chase Conservation")

-- 7. Base Game / Rise & Fall ruleset compatibility (GS-only civics absent from GameInfo.Civics).
local baseOrder, baseC = traceLane("moonshot", hasAncient, {baseOnly = true})
local baseIdx = {}
for i, name in ipairs(baseOrder) do baseIdx[name] = i end
assert(baseIdx.GLOBALIZATION and not baseIdx.SYNTHETIC_TECHNOCRACY, "Base/XP1 moonshot stops cleanly at Globalization")
assert(baseC.now == ID.OPERA_BALLET or baseC.now == ID.NAVAL_TRADITION or baseC.now == ID.NUCLEAR_PROGRAM or baseC.now == -1,
    "after Globalization in Base/XP1, rival is left alone")

local baseTourOrder = traceLane("tourist", hasAncient, {baseOnly = true})
local baseTourIdx = {}
for i, name in ipairs(baseTourOrder) do baseTourIdx[name] = i end
assert(baseTourIdx.SOCIAL_MEDIA and not baseTourIdx.ENVIRONMENTALISM, "Base/XP1 tourist stops cleanly at Social Media")

-- 8. Human and minor seats are never touched.
assert(turn(ID.NAVAL_TRADITION, hasAncient, {seat = 0}).orders == 0, "never for human seat")
assert(turn(ID.NAVAL_TRADITION, hasAncient, {seat = 6}).orders == 0, "never for city-state seat")

-- 9. Tech & Civic Shuffle mode skips civic steering completely.
for _, on in ipairs({true, 1, "1", "true"}) do
    assert(turn(ID.NAVAL_TRADITION, hasAncient, {shuffled = on}).orders == 0,
        "shuffled civic tree is left to the AI: " .. tostring(on))
end
for _, off in ipairs({false, 0, "0"}) do
    assert(turn(ID.NAVAL_TRADITION, hasAncient, {shuffled = off}).orders == 1,
        "ordinary civic tree is steered: " .. tostring(off))
end

-- 10. Unresearchable / blocked civic produces zero illegal orders.
assert(turn(ID.NAVAL_TRADITION, hasAncient, {blocked = {[ID.POLITICAL_PHILOSOPHY] = true}}).orders == 0,
    "blocked goal civic is never forced")

-- 11. Missing API methods / tables fail safely with zero errors.
for _, call in ipairs({"HasCivic", "CanProgress", "GetProgressingCivic", "SetProgressingCivic"}) do
    assert(turn(ID.NAVAL_TRADITION, hasAncient, {missing = call}).orders == 0,
        "without " .. call .. " nothing is ordered")
end
assert(turn(ID.NAVAL_TRADITION, hasAncient, {missingPrereqs = true}).orders == 0,
    "without GameInfo.CivicPrereqs nothing is ordered")
assert(turn(ID.NAVAL_TRADITION, hasAncient, {missingCulture = true}).orders == 0,
    "without player:GetCulture nothing is ordered")

-- The first government still comes first. A founder waiting for a Temple
-- can then set aside an unrelated cheap civic, even for a cheap prerequisite.
local government = closure({ID.POLITICAL_PHILOSOPHY})
local prepared = closure({ID.POLITICAL_PHILOSOPHY, ID.MYSTICISM, ID.DRAMA_POETRY})
local function founder(extra, now, has)
    local settings = {founder = true, mode = "holy", turns = 3}
    for k, v in pairs(extra) do settings[k] = v end
    return turn(now or ID.MILITARY_TRADITION, has or prepared, settings)
end
assert(founder({}, ID.NAVAL_TRADITION, hasAncient).now == ID.POLITICAL_PHILOSOPHY)
assert(founder({}, -1, government).now == ID.MYSTICISM)
assert(founder({}, nil, government).now == ID.MYSTICISM)
assert(founder({}, nil, closure({ID.POLITICAL_PHILOSOPHY, ID.MYSTICISM})).now == ID.DRAMA_POETRY)
assert(founder({}).now == ID.THEOLOGY)
assert(founder({}, ID.DRAMA_POETRY, government).orders == 0, "already on the path")
assert(founder({}, ID.THEOLOGY).orders == 0, "already progressing Theology")
for _, keep in ipairs({{turns=1}, {noSite=true}, {temple=true}, {attacked=true}, {shuffled=1},
        {founder=false}, {off={"VICTORY_RELIGIOUS"}}, {blocked={[ID.THEOLOGY]=true}}}) do
    assert(founder(keep).orders == 0, "founding alone must not override the current civic")
end
assert(founder({turns=1}, ID.RECORDED_HISTORY).orders == 0, "finish next turn's civic")
assert(founder({attacked=true}, ID.RECORDED_HISTORY).orders == 0, "leave an active defense alone")

-- If a query is UI-only, the existing planner can still choose a legal
-- civic. Only the gameplay culture object can apply it, at most once.
for _, missing in ipairs({"HasCivic", "GetProgressingCivic", "CanProgress"}) do
    local c = founder({ui=true, missing=missing})
    assert(c.orders == 1 and c.now == ID.THEOLOGY, "UI supplies " .. missing)
    assert(founder({ui=true, missing=missing, turns=1}).orders == 0, "one turn left in UI")
    assert(founder({ui=true, missing=missing, blocked={[ID.THEOLOGY]=true}}).orders == 0, "UI says no")
    assert(founder({ui=true, missing=missing, human=true}).orders == 0, "UI reports a human")
end
assert(founder({ui=true, missing="CanProgress", shown=ID.RECORDED_HISTORY}).orders == 0, "stale UI")
assert(founder({ui=true, missing="CanProgress", hidden=true}).orders == 0, "hidden in the UI")
assert(founder({ui=true, missing="CanProgress", invalid=true}).orders == 0, "missing a true permission")
assert(founder({ui=true, missing="GetProgressingCivic", denied=true}).orders == 0, "gameplay veto")
assert(founder({turns=false}, ID.RECORDED_HISTORY).orders == 0, "unknown finish time")
local afterTheology = closure({ID.POLITICAL_PHILOSOPHY, ID.THEOLOGY, ID.DEFENSIVE_TACTICS})
for _, ui in ipairs({false, true}) do
    local noTimer = {ui=ui, missing="GetTurnsLeft"}
    assert(founder(noTimer, ID.GAMES_RECREATION, hasAncient).now == ID.POLITICAL_PHILOSOPHY,
        "no timer needed for the first government")
    assert(founder(noTimer, ID.NAVAL_TRADITION, afterTheology).now == ID.FEUDALISM,
        "use the normal path after Theology")
    assert(founder(noTimer, -1).now == ID.THEOLOGY, "an idle slot needs no timer")
    assert(founder(noTimer).orders == (ui and 1 or 0), "only switch if the UI knows the time left")
end
assert(founder({ui=true, missing="SetProgressingCivic"}).orders == 0, "the UI cannot write")
-- The UI bridge is for this detour only. Platforms with the native
-- eligibility check keep the existing planner for all other choices.
local viaUI = {ui=true, missing="CanProgress"}
assert(turn(ID.NAVAL_TRADITION, hasAncient, viaUI).orders == 0, "no general UI steering")
assert(founder(viaUI, ID.NAVAL_TRADITION, hasAncient).orders == 0, "before the first government")
assert(founder(viaUI, ID.NAVAL_TRADITION, closure({ID.POLITICAL_PHILOSOPHY, ID.THEOLOGY})).orders == 0,
    "the UI stops after Theology")
assert(turn(ID.NAVAL_TRADITION, hasAncient, {ui=true}).now == ID.POLITICAL_PHILOSOPHY, "native path")
assert(founder({ui=true, missing="CanProgress", mode="moonshot", science=true},
    ID.NAVAL_TRADITION).orders == 0, "no Temple request on the science path")
assert(founder({ui=true, missing="CanProgress", mode="moonshot", science=true,
    converted=true}).now == ID.THEOLOGY, "Temple needed to defend against conversion")
assert(founder({ui=true, missing="CanProgress", temple=true},
    ID.NAVAL_TRADITION).orders == 0, "founder already has a Temple")
assert(founder({ui=true, missing="CanProgress", noSite=true},
    ID.NAVAL_TRADITION).orders == 0, "no Holy Site")
assert(founder({ui=true, missing="CanProgress", attacked=true},
    ID.NAVAL_TRADITION).orders == 0, "defending the city")

-- A founder may need to defend a religion while pursuing a different win.
local other, defender = founder({mode="moonshot", science=true, converted=true})
assert(defender:active(1, "DENY_FAITH") and defender:active(1, "CAMPUS"))
assert(other.orders == 1 and other.now == ID.THEOLOGY, "protect a founder on the science path")
assert(defender.p.properties.CivvisRivalsMemory1:match("^moonshot|moonshot|"), "keep the science plan")
assert(founder({mode="moonshot", science=true}).orders == 0, "no defense request")
assert(founder({mode="moonshot", science=true, converted=true, temple=true}).orders == 0, "replacement Temple")
assert(founder({mode="moonshot", science=true, converted=true, noSite=true}).orders == 0, "no Holy Site")
other.has[ID.THEOLOGY], other.now = true, ID.RECORDED_HISTORY
defender:next()
assert(other.orders == 2 and other.now == ID.GAMES_RECREATION, "return to the science plan after Theology")

print("AI fix civic orders passed")
