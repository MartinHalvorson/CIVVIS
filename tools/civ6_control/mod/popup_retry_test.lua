local here = arg[0]:match("(.*)/[^/]*$") or "."
local function host(name, fading, closeAt, setup)
    local h={hidden=false, closes=0, logs={}}
    h.exposed={}
    local env=setmetatable({CivvisControlConfig={AnnouncementSeconds=.25,DialogueSeconds=.25},
                            ExposedMembers=h.exposed}, {__index=_G})
    env.include=function() end
    env.OnClose=function() h.closes=h.closes+1;if closeAt and h.closes>=closeAt then h.hidden=true end end
    env.OnShow=function() end
    env.Controls={BlackFadeAnim={IsStopped=function() return not fading end}}
    env.ContextPtr={
        GetID=function() return name end, IsHidden=function() return h.hidden end,
        SetUpdate=function(_,f) h.tick=f end, SetShowHandler=function(_,f) h.show=f end,
    }
    env.Automation={Log=function(line) h.logs[#h.logs+1]=line end}
    env.LuaEvents={}
    if setup then setup(env, h) end
    local chunk=assert(loadfile(here.."/CivvisControlAutoClose.lua"));setfenv(chunk,env);chunk()
    return h
end
local stuck=host("NaturalWonderPopup",false,25)
for i=1,48 do if not stuck.hidden then stuck.tick(.25) end end
assert(stuck.hidden, "popup recovering after twenty failed closes must close within twelve seconds")
local fade=host("DiplomacyActionView",true)
for i=1,7 do fade.tick(.25) end
assert(fade.closes==0, "normal opening fade needs its grace period")
for i=1,8 do fade.tick(.25) end
assert(fade.closes>0, "a permanently running fade must not prevent native close attempts")
local before=fade.closes;fade.show()
for i=1,7 do fade.tick(.25) end
assert(fade.closes==before, "fresh popup must get a fresh fade deadline")
for i=1,120 do fade.tick(.25) end
assert(fade.closes>before+20, "persistent popup must keep retrying complete close cycles")

-- Base/Assets/UI/DiplomacyActionView.lua:2102-2123,2781-2816 initializes
-- once per view, before applying a statement. The leader may load later.
local function diplomacy(env, h)
    h.answers, h.shows = 0, 0
    env.OnShow = function() h.shows = h.shows + 1 end
    env.ContextPtr:SetShowHandler(env.OnShow)
    env.LuaEvents.DiplomacyActionView_HideIngameUI = { Add = function(f) h.onInitView = f end }
    env.Game = { GetLocalPlayer = function() return 0 end }
    env.GetStatementMood = function(_, mood) return mood end
    env.ApplyStatement = function() end
    env.DefaultHandlers = {
        ApplyStatement = env.ApplyStatement,
        ExtractStatement = function()
            return {Selections = {{Key = "CHOICE_POSITIVE", Text = "LOC_DIPLO_CHOICE_FIRST_MEET_VISIT"}}}
        end,
        RemoveInvalidSelections = function() end,
    }
    env.StatementHandlers = {DEFAULT = env.DefaultHandlers}
    env.OnSelectConversationDiplomacyStatement = function(choice)
        assert(choice == "CHOICE_POSITIVE")
        h.answers = h.answers + 1
    end
    -- Expansion2's LateInitialize replaces the show handler after the shim loads.
    h.lateInit = function() env.ContextPtr:SetShowHandler(env.OnShow) end
    h.open = function(firstMeet)
        if h.onInitView then h.onInitView() end
        if firstMeet then
            env.DefaultHandlers.ApplyStatement(env.DefaultHandlers, "FIRST_MEET_VISIT_RECIPIENT",
                "NONE", 0, {FromPlayer = 1, FromPlayerMood = 0, Initiator = 1})
        end
        h.hidden = false
        h.show()
    end
end
local function count(h, field)
    local n = 0
    for _, line in ipairs(h.logs) do if line:find(field, 1, true) then n = n + 1 end end
    return n
end
local leader = host("DiplomacyActionView", false, nil, diplomacy)
leader.lateInit()
for i=1,8 do
    leader.open()
    leader.tick(.25)
    leader.hidden = true -- async hide, so no hidden update before the next leader
end
assert(leader.shows == 8 and leader.closes == 8, "each leader must show and close once")
assert(count(leader, '"kind":"autoclose_desktop"') == 0, "different leaders must not pool retries")
leader.open(true)
leader.tick(.25)
assert(leader.answers == 1, "showing the leader must preserve the prepared first-meet response")
leader.hidden = true
leader.open()
for i=1,20 do leader.tick(.25) end
assert(count(leader, '"kind":"autoclose_desktop"') == 5, "one stuck leader still requests help every four attempts")
assert(count(leader, '"kind":"autoclose_stuck"') == 1, "one stuck leader still reports twenty failed attempts")
local base = host("DiplomacyActionView", false, nil, diplomacy)
base.open(true)
base.tick(.25)
assert(base.shows == 1 and base.answers == 1, "the base show handler must preserve a prepared response too")

-- The operator's Pause: a held game's screens are the operator's to close.
for _, name in ipairs({"DiplomacyActionView", "TradeOverview", "NaturalWonderPopup"}) do
    local held=host(name,false,1)
    held.exposed.CivvisOperatorHold=true
    for i=1,400 do held.tick(.25) end
    assert(held.closes==0 and not held.hidden, name.." stays up while the operator holds the game")
    held.exposed.CivvisOperatorHold=false
    for i=1,12 do if not held.hidden then held.tick(.25) end end
    assert(held.closes>0 and held.hidden, name.." closes on its own clock after the resume")
end
print("bounded popup recovery checks passed")
