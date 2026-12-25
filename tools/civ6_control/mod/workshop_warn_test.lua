-- What the built subscriber Lua tells a person when somebody else comes close to winning (Warn.lua), and that each notice comes once.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
file:close()
local script, report = assert(loadstring(setup .. "\nreturn script, report"))()
local reads = assert(report:match("(local function read%(.-\nend\n)"))
local sides = assert(report:match("(local function side%(player%).-\nend\n)"))
local finds = assert(report:match("(local warnings\ndo\n.-\nfunction warnings%(id%).-\nend\nend\n)"))
local tells = assert(script:match("(    local function warn%(player%).-\n    end\n)"))
local key = assert(script:match('local warnedKey = "([%w]+)"'))

local function constant(value) return function() return value end end
local ISLAM, TAOISM, PANTHEON = 1, 2, 3
local info = {
    Notifications = {CIVVIS_NOTICE_RELIGION = {Hash = 11}, CIVVIS_NOTICE_SPACE = {Hash = 12}, CIVVIS_NOTICE_VOTES = {Hash = 13}},
    Religions = {[1] = {ReligionType = "RELIGION_ISLAM"}, [2] = {ReligionType = "RELIGION_TAOISM"}, [3] = {ReligionType = "RELIGION_PANTHEON", Pantheon = true}},
    Projects = {PROJECT_LAUNCH_EARTH_SATELLITE = {Index = 1}, PROJECT_LAUNCH_MOON_LANDING = {Index = 2}, PROJECT_LAUNCH_MARS_BASE = {Index = 3}, PROJECT_LAUNCH_EXOPLANET_EXPEDITION = {Index = 4}},
}
-- Six civilizations: the person is 0. `faith[id]` is the religion that leads there, `mine` those of the person's cities.
local function world(more)
    local h = {faith = {}, mine = {}, met = {true, true, true, true, true}, done = {}, off = {}, votes = {}, count = 6, sent = {}, kept = {}, team = {}, founders = {{Religion = ISLAM, Founder = 2}}}
    for name, value in pairs(more or {}) do h[name] = value end
    local players, majors = {}, {}
    for id = 0, h.count - 1 do
        local cities = {}
        for n, faith in ipairs(id == 0 and h.mine or {}) do cities[n] = {GetReligion = constant({GetMajorityReligion = constant(faith)})} end
        players[id] = {GetID = constant(id), IsMajor = constant(true), IsAlive = constant(true), GetTeam = function() return h.team[id] or id end,
            GetDiplomacy = constant({HasMet = function(_, other) return h.met[other] == true end}),
            GetCities = constant({Members = function() return ipairs(cities) end}),
            GetReligion = constant({GetReligionInMajorityOfCities = function() return h.faith[id] or -1 end}),
            GetStats = constant({GetNumProjectsAdvanced = function(_, index) return (h.done[id] or 0) >= index and 1 or 0 end,
                GetScienceVictoryPointsTotalNeeded = constant(50), GetScienceVictoryPoints = constant(26), GetScienceVictoryPointsPerTurn = constant(5),
                GetDiplomaticVictoryPoints = function() return h.votes[id] or 0 end}),
            GetProperty = function(_, name) return h.kept[name] end, SetProperty = function(_, name, value) h.kept[name] = value end}
        majors[#majors+1] = players[id]
    end
    local env = setmetatable({Players = players, GameInfo = h.info or info, GlobalParameters = h.rules or {DIPLOMATIC_VICTORY_POINTS_REQUIRED = "20"},
        PlayerManager = {GetAliveMajors = function() return majors end}, Locale = {Lookup = function(text) return text end}, ExposedMembers = {},
        PlayerConfigurations = setmetatable({}, {__index = function(_, id) return {GetCivilizationShortDescription = constant(({[0] = "Rome", "Greece", "Arabia", "Korea", "Kongo", "Norway"})[id])} end}),
        Game = {IsVictoryEnabled = function(name) return not h.off[name] end, GetReligion = function() return {GetReligions = function() return h.founders end, GetName = function(_, faith) return ({"Islam", "Taoism"})[faith] end} end},
        NotificationManager = {SendNotification = function(who, kind, title, text) h.sent[#h.sent+1] = {who = who, kind = kind, title = title, text = text} end}}, {__index = _G})
    local warnings = setfenv(assert(loadstring(reads .. sides .. finds .. "return warnings", "=Warn.lua")), env)()
    env.ExposedMembers.CivvisRivalsWarnings = warnings
    h.tell = setfenv(assert(loadstring('local warnedKey = "' .. key .. '"\n' .. tells .. "return warn", "=CivvisRivals.lua")), env)()
    function h:turn() self.sent = {} self.tell(players[0]) return self.sent end
    return h
end
local function only(h, title, ...)
    local sent = h:turn()
    assert(#sent == 1 and sent[1].title == title and sent[1].who == 0, sent[1] and sent[1].title or "nothing")
    assert(sent[1].kind == (title:find("Religio") and 11 or title:find("S[pc][ai][ce]") and 12 or 13), title)
    for _, words in ipairs({...}) do assert(sent[1].text:find(words, 1, true), sent[1].text .. " / " .. words) end
    assert(#h:turn() == 0, "once is enough")
end

assert(#world():turn() == 0, "nobody is close")
-- A foreign religion: one city short of leading here, then leading here, then everywhere but here.
local h = world({mine = {ISLAM, TAOISM, -1, -1}, faith = {[2] = ISLAM}})
assert(#h:turn() == 0, "one city of four")
only(world({mine = {ISLAM, ISLAM, -1, -1}, faith = {[2] = ISLAM}}), "Foreign Religion Spreads", "Islam leads in 2 of your 4 cities", "Arabia")
only(world({mine = {ISLAM, ISLAM, -1}, faith = {[0] = ISLAM, [2] = ISLAM, [3] = ISLAM}}), "Foreign Religion Dominant", "3 of 6", "Arabia wins")
only(world({mine = {-1, -1, -1}, faith = {ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}}), "Foreign Religion Dominant", "every civilization but yours", "Arabia wins")
only(world({mine = {ISLAM, -1, -1}, faith = {ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}}), "Foreign Religious Victory Imminent", "in 1 of your 3 cities", "One more, and Arabia wins")
only(world({mine = {ISLAM}, faith = {[0] = ISLAM, ISLAM, ISLAM, ISLAM, ISLAM}}), "Foreign Religious Victory Imminent", "every civilization but Norway")
-- Between two players the other one's religion is there from its founding.
only(world({count = 2, mine = {-1}, faith = {ISLAM}, founders = {{Religion = ISLAM, Founder = 1}}}), "Foreign Religion Dominant", "every civilization but yours", "Greece wins")
-- The own religion, a teammate's, a pantheon and a victory that is off are no danger.
assert(#world({mine = {ISLAM}, faith = {[0] = ISLAM}, founders = {{Religion = ISLAM, Founder = 0}}}):turn() == 0)
assert(#world({mine = {ISLAM}, faith = {[0] = ISLAM}, team = {[0] = 7, [2] = 7}}):turn() == 0)
assert(#world({mine = {PANTHEON}, faith = {[0] = PANTHEON}, founders = {{Religion = PANTHEON, Founder = 2}}}):turn() == 0)
assert(#world({mine = {ISLAM}, faith = {[0] = ISLAM}, off = {VICTORY_RELIGIOUS = true}}):turn() == 0)
-- Nobody hears the name of a civilization they have not met, nor of its launches.
local stranger = world({mine = {ISLAM}, faith = {[0] = ISLAM, [2] = ISLAM}, met = {}, done = {[2] = 4}, votes = {[2] = 19}})
local sent = stranger:turn()
assert(#sent == 1 and sent[1].text:find("its founder wins", 1, true) and not sent[1].text:find("Arabia", 1, true))
-- The space race: two launches from the end, one, and on the way with the turns that are left.
assert(#world({done = {[3] = 1}}):turn() == 0)
only(world({done = {[3] = 2}}), "Foreign Space Race", "Korea needs two more launches")
only(world({done = {[3] = 3}}), "Foreign Space Race", "Korea needs only one more launch")
only(world({done = {[3] = 4}}), "Foreign Science Victory Imminent", "that takes 5 turns", "Korea has sent")
h = world({done = {[3] = 2}})
h:turn()
h.done[3] = 4
assert(h:turn()[1].title == "Foreign Science Victory Imminent", "every step is told")
assert(#world({done = {[3] = 4}, off = {VICTORY_TECHNOLOGY = true}}):turn() == 0)
-- Under the earlier rules Mars takes three launches and there is no voyage.
local early = {Notifications = info.Notifications, Religions = info.Religions, Projects = {PROJECT_LAUNCH_EARTH_SATELLITE = {Index = 1}, PROJECT_LAUNCH_MOON_LANDING = {Index = 2},
    PROJECT_LAUNCH_MARS_REACTOR = {Index = 3}, PROJECT_LAUNCH_MARS_HABITATION = {Index = 4}, PROJECT_LAUNCH_MARS_HYDROPONICS = {Index = 5}}}
assert(#world({info = early, rules = {}, done = {[3] = 2}}):turn() == 0)
only(world({info = early, rules = {}, done = {[3] = 4}}), "Foreign Space Race", "only one more launch")
-- Votes.
assert(#world({votes = {[4] = 15}}):turn() == 0)
only(world({votes = {[4] = 16}}), "Foreign Diplomatic Victory Imminent", "Kongo has 16 of the 20 points")
assert(#world({votes = {[4] = 16}, rules = {}}):turn() == 0)
print("workshop_warn_test: ok")
