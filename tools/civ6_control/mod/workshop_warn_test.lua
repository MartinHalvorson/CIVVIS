-- What the built subscriber Lua tells a person when somebody else comes close to winning (Warn.lua), and that each notice comes once.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local script, report
if built then script, report = built["CivvisRivals.lua"], built["CivvisReport.lua"]
else
    local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
    local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
    file:close()
    script, report = assert(loadstring(setup .. "\nreturn script, report"))()
end
local reads = assert(report:match("(local function read%(.-\nend\n)"))
local sides = assert(report:match("(local function side%(player%).-\nend\n)"))
local finds = assert(report:match("(local warnings\ndo\n.-\nfunction warnings%(id, told%).-\nend\nend\n)"))
local tells = assert(script:match("(    local function warn%(player%).-\n    end\n)"))
local key = assert(script:match('local warnedKey = "([%w]+)"'))

local function constant(value) return function() return value end end
local ISLAM, TAOISM, PANTHEON = 1, 2, 3
local info = {
    Notifications = {CIVVIS_NOTICE_RELIGION = {Hash = 11}, CIVVIS_NOTICE_SPACE = {Hash = 12}, CIVVIS_NOTICE_VOTES = {Hash = 13}},
    Religions = {[1] = {ReligionType = "RELIGION_ISLAM"}, [2] = {ReligionType = "RELIGION_TAOISM"}, [3] = {ReligionType = "RELIGION_PANTHEON", Pantheon = true}},
    Projects = {PROJECT_LAUNCH_EARTH_SATELLITE = {Index = 1}, PROJECT_LAUNCH_MOON_LANDING = {Index = 2}, PROJECT_LAUNCH_MARS_BASE = {Index = 3}, PROJECT_LAUNCH_EXOPLANET_EXPEDITION = {Index = 4}},
}
-- Six civilizations: the person is 0. `faith[id]` is the religion that leads there, `mine` those of the person's cities, and
-- `souls` how many of the ten people of each follow it. City n of the person lies at (n, 0), the capital of rival r at (r, 9).
-- `panel` is what the person sees. Two of our kind at a time are one too many (Warn.lua says why).
local function world(more)
    local h = {faith = {}, mine = {}, met = {true, true, true, true, true}, done = {}, off = {}, votes = {}, seen = {}, souls = {}, panel = {}, count = 6, sent = {}, kept = {}, team = {}, founders = {{Religion = ISLAM, Founder = 2}}}
    for name, value in pairs(more or {}) do h[name] = value end
    local players, majors = {}, {}
    for id = 0, h.count - 1 do
        local cities = {}
        for n in ipairs(id == 0 and h.mine or {}) do
            cities[n] = {GetX = constant(n), GetY = constant(0), GetPopulation = constant(10), GetReligion = constant({GetMajorityReligion = function() return h.mine[n] end,
                GetReligionsInCity = function() return {{Religion = TAOISM, Followers = 9}, {Religion = ISLAM, Followers = h.souls[n]}} end})}
        end
        players[id] = {GetID = constant(id), IsMajor = constant(true), IsAlive = constant(true), GetTeam = function() return h.team[id] or id end,
            GetDiplomacy = constant({HasMet = function(_, other) return h.met[other] == true end}),
            GetCities = constant({Members = function() return ipairs(cities) end, GetCapitalCity = function() return not h.homeless and {GetX = constant(id), GetY = constant(9)} or nil end}),
            GetReligion = constant({GetReligionInMajorityOfCities = function() return h.faith[id] or -1 end}),
            GetStats = constant({GetNumProjectsAdvanced = function(_, index) return (h.done[id] or 0) >= index and 1 or 0 end,
                GetScienceVictoryPointsTotalNeeded = constant(50), GetScienceVictoryPoints = function() return h.flown or 26 end, GetScienceVictoryPointsPerTurn = constant(5),
                GetDiplomaticVictoryPoints = function() return h.votes[id] or 0 end}),
            GetProperty = function(_, name) return h.kept[name] end, SetProperty = function(_, name, value) h.kept[name] = value end}
        majors[#majors+1] = players[id]
    end
    local env = setmetatable({Players = players, GameInfo = h.info or info, GlobalParameters = h.rules or {DIPLOMATIC_VICTORY_POINTS_REQUIRED = "20"},
        PlayerManager = {GetAliveMajors = function() return majors end}, PlayersVisibility = {[0] = {IsRevealed = function(_, x, y) assert(y == 9) return h.seen[x] == true end}}, Locale = {Lookup = function(text) return text end}, ExposedMembers = {},
        PlayerConfigurations = setmetatable({}, {__index = function(_, id) return {GetCivilizationShortDescription = constant(({[0] = "Rome", "Greece", "Arabia", "Korea", "Kongo", "Norway"})[id])} end}),
        Game = {IsVictoryEnabled = function(name) return not h.off[name] end, GetReligion = function() return {GetReligions = function() return h.founders end, GetName = function(_, faith) return ({"Islam", "Taoism"})[faith] end} end},
        NotificationManager = {
            SendNotification = function(who, kind, title, text, x, y)
                for _, old in ipairs(h.panel) do assert(old.gone or old.kind ~= kind, "two of a kind: " .. title) end
                h.sent[#h.sent+1] = {who = who, kind = kind, title = title, text = text, x = x, y = y}
                h.panel[#h.panel+1] = h.sent[#h.sent]
            end,
            GetList = function(who) local list = {} for n, one in ipairs(h.panel) do if not one.gone then list[#list+1] = n end end assert(who == 0) return list end,
            Find = function(_, n) local one = h.panel[n] return {GetTypeName = constant(({[11] = "CIVVIS_NOTICE_RELIGION", [12] = "CIVVIS_NOTICE_SPACE", [13] = "CIVVIS_NOTICE_VOTES", [14] = "NOTIFICATION_TECH_DISCOVERED"})[one.kind])} end,
            Dismiss = function(_, n) h.panel[n].gone = true end}}, {__index = _G})
    local warnings = setfenv(assert(loadstring(reads .. sides .. finds .. "return warnings", "=Warn.lua")), env)()
    env.ExposedMembers.CivvisRivalsWarnings = warnings
    h.tell = setfenv(assert(loadstring('local warnedKey = "' .. key .. '"\n' .. tells .. "return warn", "=CivvisRivals.lua")), env)()
    function h:turn() self.sent = {} self.tell(players[0]) return self.sent end
    -- What the panel still lists, by title.
    function h:listed() local all = {} for _, one in ipairs(self.panel) do if not one.gone then all[#all+1] = one.title end end table.sort(all) return table.concat(all, ", ") end
    return h
end
local function only(h, title, ...)
    local sent = h:turn()
    assert(#sent == 1 and sent[1].title == title and sent[1].who == 0, sent[1] and sent[1].title or "nothing")
    assert(sent[1].kind == (title:find("Islam") and 11 or title:find("Korea") and 12 or 13), title)
    for _, words in ipairs({...}) do assert(sent[1].text:find(words, 1, true), sent[1].text .. " / " .. words) end
    assert(#h:turn() == 0, "once is enough")
end

assert(#world():turn() == 0, "nobody is close")
-- A foreign religion: one city short of leading here, then leading here, then everywhere but here.
local h = world({mine = {ISLAM, TAOISM, -1, -1}, faith = {[2] = ISLAM}})
assert(#h:turn() == 0, "one city of four")
only(world({mine = {ISLAM, ISLAM, -1, -1}, faith = {[2] = ISLAM}}), "Islam Spreads in Your Cities", "in 2 of your 4.", "Arabia")
only(world({mine = {ISLAM, ISLAM, -1}, faith = {[0] = ISLAM, [2] = ISLAM, [3] = ISLAM}}), "Islam Leads in Your Civilization", "3 of 6", "Arabia wins")
only(world({mine = {-1, -1, -1}, faith = {ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}}), "Islam Leads Everywhere but in Your Cities", "more than half of your cities", "Arabia wins")
only(world({mine = {ISLAM, -1, -1}, faith = {ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}}), "Islam Needs One More of Your Cities", "in 1 of your 3 cities", "One more, and Arabia wins")
only(world({mine = {ISLAM}, faith = {[0] = ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}}), "Islam Nears a Religious Victory", "every civilization but Norway")
only(world({mine = {ISLAM}, faith = {[0] = ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}, met = {true, true, true, true}}), "Islam Nears a Religious Victory", "every civilization but one you have not met")
-- Between two players the other one's religion is there from its founding.
only(world({count = 2, mine = {-1}, faith = {ISLAM}, founders = {{Religion = ISLAM, Founder = 1}}}), "Islam Leads Everywhere but in Your Cities", "Greece wins")
-- Long before that a person hears that it leads in a third of the civilizations, and again at two thirds.
local two, four = {[2] = ISLAM, [3] = ISLAM}, {ISLAM, ISLAM, ISLAM, ISLAM}
only(world({mine = {-1, -1}, faith = two}), "Islam Leads in 2 of 6 Civilizations", "Arabia wins the game", "within a few turns")
only(world({mine = {}, faith = two, met = {}}), "Islam Leads in 2 of 6 Civilizations", "its founder wins the game")
only(world({mine = {-1}, faith = four}), "Islam Leads in 4 of 6 Civilizations")
only(world({count = 12, mine = {-1}, faith = four}), "Islam Leads in 4 of 12 Civilizations")
assert(#world({count = 7, mine = {-1}, faith = two}):turn() == 0, "two of seven are not a third")
assert(#world({count = 3, mine = {-1}, faith = {[2] = ISLAM}}):turn() == 0, "its own civilization alone")
h = world({mine = {-1}, faith = {[2] = ISLAM}})
local function hears(title)
    local sent = h:turn()
    assert((sent[1] and sent[1].title) == title and #sent == (title and 1 or 0), sent[1] and sent[1].title or "nothing")
    assert(not title or #h:turn() == 0, "once is enough")
end
hears(nil)
h.faith[3] = ISLAM hears("Islam Leads in 2 of 6 Civilizations")
h.faith[4] = ISLAM hears(nil)
h.faith[1] = ISLAM hears("Islam Leads in 4 of 6 Civilizations")
h.faith[1], h.faith[4] = nil, nil hears(nil)
h.faith[1], h.faith[4] = ISLAM, ISLAM hears(nil)
h.faith[5] = ISLAM hears("Islam Leads Everywhere but in Your Cities")
-- Two thirds at once say all there is to say of a third.
h = world({mine = {-1}, faith = {ISLAM, ISLAM, ISLAM, ISLAM}})
hears("Islam Leads in 4 of 6 Civilizations")
h.faith[1] = nil hears(nil)
-- So does the notice that it leads here, which names the number. Later the world is told of again.
h = world({mine = {ISLAM}, faith = {[0] = ISLAM, [2] = ISLAM}})
hears("Islam Leads in Your Civilization")
h.mine[1], h.faith[0], h.faith[3] = -1, nil, ISLAM hears(nil)
h.mine[1], h.faith[0], h.faith[4] = ISLAM, ISLAM, ISLAM hears("Islam Leads in 4 of 6 Civilizations")
h = world({count = 12, mine = {ISLAM}, faith = {[0] = ISLAM, [2] = ISLAM}})
hears("Islam Leads in Your Civilization")
h.faith[3], h.faith[4] = ISLAM, ISLAM hears("Islam Leads in 4 of 12 Civilizations")
-- The person's own cities come first, and the world a turn later.
h = world({mine = {ISLAM, -1}, faith = two})
assert(h:turn()[1].title == "Islam Spreads in Your Cities" and h:turn()[1].title == "Islam Leads in 2 of 6 Civilizations" and #h:turn() == 0)
assert(h:listed() == "Islam Leads in 2 of 6 Civilizations", h:listed())
-- The own religion, a teammate's, a pantheon and a victory that is off are no danger.
assert(#world({mine = {ISLAM}, faith = {[0] = ISLAM}, founders = {{Religion = ISLAM, Founder = 0}}}):turn() == 0)
assert(#world({mine = {ISLAM}, faith = {[0] = ISLAM}, team = {[0] = 7, [2] = 7}}):turn() == 0)
assert(#world({mine = {PANTHEON}, faith = {[0] = PANTHEON}, founders = {{Religion = PANTHEON, Founder = 2}}}):turn() == 0)
assert(#world({mine = {ISLAM}, faith = {[0] = ISLAM}, off = {VICTORY_RELIGIOUS = true}}):turn() == 0)
assert(#world({mine = {-1}, faith = {[0] = ISLAM, [2] = ISLAM}, founders = {{Religion = ISLAM, Founder = 0}}}):turn() == 0)
assert(#world({mine = {-1}, faith = two, team = {[0] = 7, [2] = 7}}):turn() == 0)
assert(#world({mine = {-1}, faith = {[2] = PANTHEON, [3] = PANTHEON}, founders = {{Religion = PANTHEON, Founder = 2}}}):turn() == 0)
assert(#world({mine = {-1}, faith = two, off = {VICTORY_RELIGIOUS = true}}):turn() == 0)
-- Nobody hears the name of a civilization they have not met, nor of its launches.
local stranger = world({mine = {ISLAM}, faith = {[0] = ISLAM, [2] = ISLAM}, met = {}, done = {[2] = 4}, votes = {[2] = 19}})
local sent = stranger:turn()
assert(#sent == 1 and sent[1].text:find("its founder wins", 1, true) and not sent[1].text:find("Arabia", 1, true))
-- The space race: two launches from the end, one, and on the way with the turns that are left.
assert(#world({done = {[3] = 1}}):turn() == 0)
only(world({done = {[3] = 2}}), "Korea Nears a Science Victory", "Korea needs two more launches")
only(world({done = {[3] = 3}}), "Korea Needs One More Launch", "Korea needs only one more launch")
only(world({done = {[3] = 4}}), "Korea Has Sent Its Expedition", "that takes 5 turns", "Korea has sent")
only(world({done = {[3] = 4}, flown = 45}), "Korea Has Sent Its Expedition", "that takes 1 turn.")
h = world({done = {[3] = 2}})
h:turn()
h.done[3] = 4
assert(h:turn()[1].title == "Korea Has Sent Its Expedition", "every step is told")
assert(#world({done = {[3] = 4}, off = {VICTORY_TECHNOLOGY = true}}):turn() == 0)
-- Under the earlier rules Mars takes three launches and there is no voyage.
local early = {Notifications = info.Notifications, Religions = info.Religions, Projects = {PROJECT_LAUNCH_EARTH_SATELLITE = {Index = 1}, PROJECT_LAUNCH_MOON_LANDING = {Index = 2},
    PROJECT_LAUNCH_MARS_REACTOR = {Index = 3}, PROJECT_LAUNCH_MARS_HABITATION = {Index = 4}, PROJECT_LAUNCH_MARS_HYDROPONICS = {Index = 5}}}
assert(#world({info = early, rules = {}, done = {[3] = 2}}):turn() == 0)
only(world({info = early, rules = {}, done = {[3] = 4}}), "Korea Needs One More Launch", "only one more launch")
-- Votes.
assert(#world({votes = {[4] = 15}}):turn() == 0)
only(world({votes = {[4] = 16}}), "Kongo Nears a Diplomatic Victory", "Kongo has 16 of the 20 points")
assert(#world({votes = {[4] = 16}, rules = {}}):turn() == 0)
-- A click shows the city that decides: the nearest to turning, or else where the religion leads by least.
local function spot(more) local sent = world(more):turn() assert(#sent == 1) return tostring(sent[1].x) .. "," .. tostring(sent[1].y) end
local all = {ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}
assert(spot({mine = {ISLAM, -1, -1}, souls = {9, 2, 4}, faith = all}) == "3,0")
assert(spot({mine = {ISLAM, -1, -1}, souls = {9, 5, 4}, faith = all}) == "2,0")
assert(spot({mine = {-1, -1}, faith = all}) == "1,0", "nobody follows it yet")
assert(spot({mine = {ISLAM, ISLAM, -1}, souls = {9, 6, 4}, faith = {[0] = ISLAM, [2] = ISLAM}}) == "2,0")
assert(spot({mine = {}, faith = all}) == "nil,nil", "no city")
assert(spot({mine = {-1}, faith = two, seen = {[2] = true}}) == "2,9", "the holy city's civilization")
assert(spot({mine = {-1}, faith = two, seen = {[3] = true}}) == "nil,nil")
assert(spot({mine = {-1}, faith = two, seen = {[2] = true}, met = {}}) == "nil,nil")
-- Or the rival's capital, if the person has seen that place.
assert(spot({done = {[3] = 3}, seen = {[3] = true}}) == "3,9")
assert(spot({done = {[3] = 3}, seen = {[4] = true}}) == "nil,nil")
assert(spot({done = {[3] = 3}, seen = {[3] = true}, homeless = true}) == "nil,nil")
assert(spot({votes = {[4] = 17}, seen = {[4] = true}}) == "4,9")
assert(spot({mine = {ISLAM}, faith = {[0] = ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}, seen = {[5] = true}}) == "5,9")
assert(spot({mine = {ISLAM}, faith = {[0] = ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}, seen = {[5] = true}, met = {true, true}}) == "nil,nil", "not of one it has not met")
-- Of each kind the most urgent comes first and the next a turn later, in place of the one before. Nothing is lost, and what
-- is out of date by then is not told.
h = world({done = {[1] = 2, [3] = 3, [4] = 4, [5] = 2}, votes = {[1] = 17, [2] = 19}, mine = {ISLAM}, faith = {[0] = ISLAM}})
h.panel[1] = {kind = 14, title = "Discovered Pottery"}
assert(#h:turn() == 3 and h:listed() == "Arabia Nears a Diplomatic Victory, Discovered Pottery, Islam Leads in Your Civilization, Kongo Has Sent Its Expedition", h:listed())
h.done[5] = 3
assert(#h:turn() == 2 and h:listed() == "Discovered Pottery, Greece Nears a Diplomatic Victory, Islam Leads in Your Civilization, Korea Needs One More Launch", h:listed())
assert(#h:turn() == 1 and h.sent[1].title == "Norway Needs One More Launch")
assert(#h:turn() == 1 and h.sent[1].title == "Greece Nears a Science Victory")
assert(#h:turn() == 0 and h:listed() == "Discovered Pottery, Greece Nears a Diplomatic Victory, Greece Nears a Science Victory, Islam Leads in Your Civilization", h:listed())
h = world({mine = {TAOISM, TAOISM, ISLAM}, faith = {[0] = TAOISM, [2] = ISLAM, [3] = TAOISM}, founders = {{Religion = ISLAM, Founder = 2}, {Religion = TAOISM, Founder = 3}}})
assert(#h:turn() == 1 and h.sent[1].title == "Taoism Leads in Your Civilization")
assert(#h:turn() == 1 and h.sent[1].title == "Islam Spreads in Your Cities" and #h:turn() == 0)
h = world({mine = {ISLAM, ISLAM, -1, -1}, souls = {9, 9, 3, 4}, faith = {[2] = ISLAM}})
assert(h:turn()[1].x == 4)
h.mine[4], h.faith[0] = ISLAM, ISLAM
assert(#h:turn() == 1 and h:listed() == "Islam Leads in Your Civilization" and h.sent[1].x == 4, h:listed())
-- Era-limiting mods (e.g. Real Era Stop) delete late Space Race projects; do not emit false launch alarms.
assert(#world({info = {Notifications = info.Notifications, Religions = info.Religions, Projects = {}}, done = {}}):turn() == 0,
    "no space warnings when space projects are removed")
assert(#world({info = {Notifications = info.Notifications, Religions = info.Religions,
    Projects = {PROJECT_LAUNCH_EARTH_SATELLITE = {Index = 1}, PROJECT_LAUNCH_MOON_LANDING = {Index = 2}}}, done = {}}):turn() == 0,
    "no space warnings when fewer than three space projects exist")
print("workshop_warn_test: ok")
