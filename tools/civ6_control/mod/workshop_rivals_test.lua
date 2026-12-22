-- Run from the repository root under lua5.1. Exercise the subscriber payload,
-- including the actual SQL -> game event mapping, without the desktop app.
local function source(name)
    if built then return built[name] end -- Python's embedded Lua has no popen
    local file = assert(io.popen("PYTHONPATH=tools python3 -B -c 'from civ6_control.rivals import files; print(files()[\"" .. name .. "\"])'"))
    local text = file:read("*a")
    file:close()
    assert(#text > 500, "empty Rivals build: " .. name)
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
    return setmetatable({Add = function(fn) callbacks[#callbacks+1] = fn end},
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
    return {Members=function() return ipairs(items) end}
end
local function player(id, human, minor)
    local p = {id=id, properties={}, cities={}, units={}, districts={}, met={}, atWar={}, stats={}, tech={}, culture={}}
    p.GetID, p.IsHuman, p.IsMajor, p.IsAlive = constant(id), constant(human), constant(not minor), constant(true)
    function p:GetCities() return group(self.cities) end
    function p:GetDistricts() return group(self.districts) end
    function p:GetUnits() return group(self.units) end
    function p:GetDiplomacy() return self end
    function p:HasMet(other) return self.met[other] end
    function p:IsAtWarWith(other) return self.atWar[other] end
    function p:GetProperty(k) return self.properties[k] end
    function p:SetProperty(k,v) assert(not human and not minor) self.properties[k] = v end
    function p:GetStats() return self.stats end
    function p:GetTechs() return self.tech end
    function p:GetCulture() return self.culture end
    return p
end

local function world(mode, multiplayer, hotseat)
    local h = {turn=1, mode=mode, off={}, faiths={}, properties={}, open=false, blocked={}, scans=0}
    local players, majors, configs = {}, {}, {}
    for id = 0, 6 do
        players[id] = player(id, id == 0, id == 6)
        if id < 6 then majors[#majors+1] = players[id] end
        configs[id] = {GetLeaderTypeName=constant("L"..id), GetCivilizationTypeName=constant("C"..id),
            GetCivilizationDescription=constant("Known empire "..id), GetLeaderName=constant("Leader "..id)}
    end
    local gc = {IsAnyMultiplayer=constant(multiplayer), IsHotseat=constant(hotseat),
        GetStartTurn=constant(1), GetGameSpeedType=constant(1)}
    function gc.GetValue(key)
        if key == "CIVVIS_LINEUP" then return h.mode end
        if key == "CIVVIS_OPEN_BOOK" then return h.open end
        return 0
    end
    local info = {
        Units={UNIT_SETTLER={Hash=123}, [2]={UnitType="UNIT_SETTLER"}, [3]={UnitType="UNIT_GREAT_PROPHET"}},
        Districts={[1]={DistrictType="DISTRICT_SEOWON"},[2]={DistrictType="DISTRICT_LAVRA"},
            [3]={DistrictType="DISTRICT_CITY_CENTER",CityCenter=true}},
        DistrictReplaces=rows({{CivUniqueDistrictType="DISTRICT_SEOWON",ReplacesDistrictType="DISTRICT_CAMPUS"},
            {CivUniqueDistrictType="DISTRICT_LAVRA",ReplacesDistrictType="DISTRICT_HOLY_SITE"}}),
        Buildings={BUILDING_TEMPLE={Index=1},BUILDING_STATUE_LIBERTY={Index=2}},
        BuildingReplaces=rows({{CivUniqueBuildingType="BUILDING_PRASAT",ReplacesBuildingType="BUILDING_TEMPLE"}}),
        Technologies={TECH_ROCKETRY={Index=7}}, Civics={}, Projects={PROJECT_LAUNCH_MOON_LANDING={Index=9}},
        GameSpeeds={[1]={CostMultiplier=100}}, Maps={[1]={MapSizeType="SMALL"}},
        Map_GreatPersonClasses=rows({{MapSizeType="SMALL",GreatPersonClassType="GREAT_PERSON_CLASS_PROPHET",MaxWorldInstances=2}}),
        LeaderTraits=rows({{LeaderType="L1",TraitType="BLOCK"}}), CivilizationTraits=rows({}),
        ExcludedGreatPersonClasses=rows(h.blocked),
        Religions={[0]={Pantheon=true},[1]={Pantheon=false},[2]={Pantheon=false}},
        Victories=setmetatable({}, {__index=function() return {} end}),
    }
    info.Buildings.BUILDING_PRASAT = {Index=4}
    local game = {GetCurrentGameTurn=function() return h.turn end, IsVictoryEnabled=function(key) return not h.off[key] end,
        GetReligion=function() return {GetReligions=function() return h.faiths end} end,
        GetLocalPlayer=constant(0)}
    function game:SetProperty(key,value) h.properties[key]=value end
    function game:GetProperty(key) return h.properties[key] end
    local env = setmetatable({Players=players, PlayerConfigurations=configs, PlayerManager={GetAliveMajors=constant(majors)},
        GameInfo=info, GameConfiguration=gc, Game=game, GlobalParameters={}, DefenseTypes={DISTRICT_GARRISON=0},
        ExposedMembers={}, Map={GetMapSize=constant(1), GetPlot=function() return {IsCoastalLand=constant(true)} end},
        print=function(...) error(table.concat({...}," ")) end}, {__index=_G})
    h.env, h.p, h.players, h.info = env, players[1], players, info
    function h:load()
        env.GameEvents={CivvisRivalsActive=signal(), PlayerTurnStartComplete=signal(), BuildingConstructed=signal()}
        local run = assert(loadstring(script .. "\nreturn plan, conditions, observe, windows, reference", "CivvisRivals.lua"))
        setfenv(run,env)
        self.plan, self.conditions, self.observe, self.windows, self.reference = run()
    end
    function h:active(id, key)
        local enabled = env.GameEvents.CivvisRivalsActive(id, assert(ids[key], key))
        if enabled then reached[key] = true end
        return enabled
    end
    function h:start(id) env.GameEvents.PlayerTurnStartComplete(id) end
    function h:next() self.turn = self.turn + 1 self:start(1) end
    function h:addCity(queue)
        local city = {GetPopulation=constant(3), GetX=constant(1), GetY=constant(1),
              GetBuildQueue=constant({GetCurrentProductionTypeHash=constant(queue)})}
        table.insert(self.p.cities,city)
        return city
    end
    h:load()
    return h
end

local h = world()
assert(#h.conditions == count)
for i,key in ipairs(h.conditions) do assert(ids[key] == i) end
for _, id in ipairs({0,6,9}) do
    h:start(id)
    for key in pairs(ids) do assert(not h:active(id,key), "human, minor or unknown") end
end
assert(not h:active(1,"GUARD"))
assert(not h.env.GameEvents.CivvisRivalsActive(1,999))
local seen = {}
for id=1,5 do
    h:start(id)
    local active = 0
    for key in pairs(ids) do
        if h:active(id,key) then
            assert(not seen[key], "duplicate opening "..key)
            seen[key], active = true, active+1
        end
    end
    assert(active==1, "one primary objective before founding")
end
assert(seen.FOUND and seen.STAGE and seen.ENVOYS and seen.CAMPUS and seen.MUSTER)
assert(not world("holy",true,false):active(1,"FOUND"), "never network play")
assert(world("holy",true,true):active(1,"FOUND"), "local Hot Seat AI")
assert(world("holy"):active(1,"FOUND"))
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
assert(holy:active(1,"SPREAD") and holy:active(1,"DENY_FAITH"))
assert(holy.observe(1,2).sites==1)

local moon = world("moonshot")
moon:addCity()
assert(moon:active(1,"EXPAND"))
moon:addCity()
moon:next()
assert(not moon:active(1,"EXPAND") and moon:active(1,"CAMPUS"))
moon:addCity(123)
moon.p.districts={{GetType=constant(1)},{GetType=constant(1)}}
moon:next()
assert(moon:active(1,"INDUSTRY") and not moon:active(1,"EXPAND"))
moon.p.tech.HasTech=function(_,i) return i==7 end
moon:next()
assert(moon:active(1,"LAUNCH"))
moon.p.districts[3]={GetType=constant(3),GetDamage=constant(30)}
moon:next()
assert(moon:active(1,"GUARD") and not moon:active(1,"LAUNCH"))
moon.p.districts[3]=nil
moon:load()
moon:next()
assert(moon:active(1,"GUARD"),"memory survives loading")
moon.turn=moon.turn+3
assert(moon:active(1,"LAUNCH") and not moon:active(1,"GUARD"))

local swing=world("swing")
swing:addCity() swing:addCity() swing:addCity()
swing.p.stats.GetDiplomaticVictoryPoints=constant(16)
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
    for i=1,8 do row:addCity().GetBuildQueue=constant(queue) end
    row.p.districts={{GetType=constant(1)},{GetType=constant(1)}}
    assert(row:active(1,"EXPAND"),"settlement can pay beyond the opening and city target")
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
for mask=0,31 do
    for _, mode in ipairs({"mixed","jack","holy","tourist","moonshot","swing","siege"}) do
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
            assert(total==(mask==0 and 0 or 1))
            assert(row:active(seat,"SCORE")== (mask==0))
        end
    end
end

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
    row:addCity()
    row:next()
    assert(not row:active(1,"EXPAND"),"four-city core")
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
    turn.turn=45
    assert(turn:active(1,"EXPAND"))
    turn:next()
    assert(not turn:active(1,"EXPAND"),"90 standard turns are 45 online")
end
checkPhases()
for key in pairs(ids) do assert(reached[key],"unreachable priority "..key) end

-- Use the actual UI script in a second sandbox, with the same shared bridge
-- as the game, and deliberately deny its access to an unmet player's history.
local function screen()
    local row=world("tourist")
    local buttons, controls, chart = {}, {}, {}
    for id in source("CivvisReport.xml"):gmatch('ID="(%w+)"') do
        local c={hidden=true}
        function c:SetHide(b) self.hidden=b end
        function c:IsHidden() return self.hidden end
        function c:SetText(t) self.text=t end
        function c:SetToolTipString(t) self.tip=t end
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
            t[id].SetToolTipString=function() end
        end
    end
    controls.ClockRows.CalculateSize=function() end
    function ctx:LookUpControl(path)
        assert(path=="/InGame/ReportsList/GlobalReportsStack")
        return {CalculateSize=function() end}
    end
    function ctx:SetInputHandler(fn) self.input=fn end
    local events={LocalPlayerChanged=signal(),LocalPlayerTurnEnd=signal(),LoadGameViewStateDone=signal()}
    local lua={PartialScreenHooks_OpenReportsList=signal(),PartialScreenHooks_CloseAllExcept=signal(),
        PartialScreenHooks_CloseReportsList=signal()}
    local ui=setmetatable({ContextPtr=ctx,Controls=controls,Events=events,LuaEvents=lua,Mouse={eLClick=1},
        Locale={Lookup=function(s) return s end},KeyEvents={KeyUp=1},Keys={VK_ESCAPE=27}}, {__index=row.env})
    setfenv(assert(loadstring(report,"CivvisReport.lua")),ui)()
    assert(row.env.ExposedMembers.CivvisRivalsObserve)
    assert(controls.RivalsButton.parent)
    row.players[0].met[1]=true
    row.players[2].GetProperty=function() error("unmet rival's private report") end
    row:start(1)
    buttons.RivalsButton()
    assert(not ctx.hidden and not controls.Report.hidden, "report and add-in context must both be visible")
    assert(controls.Page.text=="1  /  6" and controls.Title.text=="Victory pace","no spoilers by default")
    assert(controls.Connection.text=="TouristTrap   /   Waiting", "planning alone is not a game query")
    assert(not row:active(0,"STAGE") and not row:active(1,"CAMPUS"))
    buttons.Close()
    assert(ctx.hidden and controls.Report.hidden)
    buttons.RivalsButton()
    assert(not ctx.hidden and not controls.Report.hidden)
    assert(controls.Connection.text:find("Waiting"), "no human or rejected priority can confirm the install")
    assert(row:active(1,"STAGE"))
    buttons.Close()
    buttons.RivalsButton()
    assert(controls.Connection.text=="TouristTrap   /   Connected")
    assert(controls.Connection.tip:find("turn 1") and not controls.Connection.tip:find("empire"))
    for _,key in ipairs(keys) do row.off[key]=key~="VICTORY_DIPLOMATIC" end
    buttons.RivalsButton()
    assert(controls.Connection.tip:find("Culture victory is disabled"))
    assert(controls.Status.text:find("Diplomacy only"))
    local dip=row.windows.continents6_diplomacy.swing
    assert(#chart==5 and chart[2].Range.text=="Disabled" and chart[2].Band.hidden)
    assert(chart[4].Range.text=="T"..(2*dip.early).." - "..(2*dip.late) and not chart[4].Band.hidden)
    row.info.GameSpeeds[1].CostMultiplier=50
    buttons.RivalsButton()
    assert(chart[4].Range.text=="T"..dip.early.." - "..dip.late,"pace at Online speed")
    row.off.VICTORY_DIPLOMATIC,row.off.VICTORY_CONQUEST=true,false
    buttons.RivalsButton()
    if not row.windows.continents6_domination.siege then
        assert(chart[5].Range.text=="Too few wins" and chart[5].Band.hidden)
        assert(chart[4].Band.hidden and chart[4].Range.text=="Disabled")
    end
    row.off={}
    buttons.Previous()
    assert(controls.Title.text=="SiegeTheDay")
    buttons.Close()
    row.open=true
    buttons.RivalsButton()
    assert(controls.Title.text=="Known empire 1" and controls.History.text:find("Build theaters"))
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
    assert(controls.Page.text=="1  /  6")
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
    assert(controls.Connection.text=="Mixed rivals   /   Check setup")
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
print("CIVVIS Rivals: verified the subscriber scripts, 32 victory masks, 7 lineups and local report.")
