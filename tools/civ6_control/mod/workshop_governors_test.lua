-- The Governor panel in the actual subscriber payload. The game's list
-- answers in hashes, its operations take indexes. Never give a title.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"))
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()
local panel = assert(report:match("^(.-)\nlocal books = {"))
local function game(mode, network)
    local h = world(mode, network, false)
    local env = h.env
    h:addCity()
    local g = {spent = 0, titles = 1, held = false, requests = {}, earned = {}}
    h.p.GetGovernors = constant(g)
    h.info.Modifiers.CONNOISSEUR_CULTURE_CITIZEN = {}
    h.info.Modifiers.RESEARCHER_SCIENCE_CITIZEN = {}
    h.info.Governors = {GOVERNOR_THE_EDUCATOR = {Index = 0, Hash = 91}}
    h.info.GovernorPromotions = {GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR = {Index = 1, Hash = 92},
        GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER = {Index = 2, Hash = 93}}
    function g:GetGovernorPoints() return self.titles end
    function g:GetGovernorPointsSpent() return self.spent end
    function g:HasGovernor(hash) assert(hash == 91) return self.held end
    function g:CanAppoint() return self.titles > self.spent end
    function g:CanEverAppointGovernor(hash) return hash == 91 end
    function g:CanEarnPromotion(hash, what)
        assert(hash == 91 and (what == 92 or what == 93))
        return self.held and not self.earned[what] and self:CanAppoint()
    end
    env.Game.IsAllowStrategicCommands = function(id) return id == 1 end
    env.PlayerOperations = {PARAM_GOVERNOR_TYPE = "who", PARAM_GOVERNOR_PROMOTION_TYPE = "what",
        APPOINT_GOVERNOR = 5, PROMOTE_GOVERNOR = 6}
    env.UI = {RequestPlayerOperation = function(id, op, params)
        assert(id == 1 and params.who == 0)
        assert((op == 5 and not g.held and not params.what) or (op == 6 and g.held and params.what))
        g.requests[#g.requests+1] = params.what or "appoint"
    end}
    setfenv(assert(loadstring(panel)), env)()
    return h, g, env.ExposedMembers.CivvisRivalsTitle
end

local h, g, title = game("tourist")
assert(title)
h:active(1, "STAGE")
assert(#g.requests == 0, "asking for priorities cannot spend a title")
h:start(1)
assert(#g.requests == 1 and g.requests[1] == "appoint")
g.held, g.spent = true, 1
h:next()
assert(#g.requests == 1, "no free promotion")
g.titles = 3
h:next()
assert(#g.requests == 2 and g.requests[2] == 1, "one request even with two titles")
g.earned[92], g.spent = true, 2
h:load()
h:next()
assert(#g.requests == 3 and g.requests[3] == 2, "read the host after a reload")
g.earned[93], g.spent, g.titles = true, 3, 4
h:next()
assert(#g.requests == 3, "leave later titles to the game")

for _, change in ipairs({
    function(w) w.info.Modifiers = {} end, -- Rise and Fall
    function(w) w.info.Governors = nil end,
    function(w) w.env.GameConfiguration.GetValue = constant(true) end, -- Secret Societies
    function(w) w.env.UI = nil end,
    function(w) w.env.Game.IsAllowStrategicCommands = constant(false) end,
    function(w) w.env.ExposedMembers.CivvisAiFixRest = ",2,3," end, -- the app has seat one
    function(w) w.p.IsHuman = constant(true) end,
    function(w) w.p.GetGovernors = nil end,
    function(_, v) v.GetGovernorPoints = nil end,
    function(_, v) v.GetGovernorPointsSpent = nil end,
    function(_, v) v.HasGovernor = nil end,
    function(_, v) v.CanEverAppointGovernor = constant(false) end,
    function(_, v) v.CanAppoint = constant(false) end,
    function(_, v) v.spent, v.titles = 1, 2 end, -- someone else got the opening
    function(_, v) v.held, v.CanEarnPromotion = true, constant(false) end,
}) do
    local w, v, ask = game("mixed")
    change(w, v)
    ask(1)
    assert(#v.requests == 0)
end
local _, v, ask = game("mixed")
ask(1, "GUARD")
ask(1, "SCREEN")
assert(#v.requests == 0)
for _, mode in ipairs({"mixed", "firaxis"}) do
    local _, _, call = game(mode, mode == "mixed")
    assert(call == nil, "network and original AI stay untouched")
end
print("Workshop Governor opening passed")
