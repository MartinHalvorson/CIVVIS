-- Every name a script of the CIVVIS AI fix item reads from outside itself is one that Civ VI or Lua defines.
-- A wrong one passes the compiler and every test that does not run its line, and then fails in the game on the turn it
-- is first needed. On 2026-12-25 a rule for policy cards called a helper that only another rule brought along: no rival
-- with a Stock Exchange chose a card again, and a trial had played 27 games before anybody saw it.
-- The names come from the compiled code, so every line counts. The scripts of the engine's seats (CivvisSolo*) share names
-- with one another and belong to the app: they have tests of their own. Run from the repository root under Lua 5.1.
local scripts, count = {}, 0
local payload = built or dofile("tools/civ6_control/mod_test_payload.lua")("rivals")
for name, text in pairs(payload) do
    if name:match("%.lua$") and not name:match("^CivvisSolo") then scripts[name], count = text, count + 1 end
end
-- Only the build with the planner packs this one (solo.py, ICONS).
if not scripts["CivvisMapIcons.lua"] then
    local file = assert(io.open("tools/civ6_control/mod/CivvisMapIcons.lua"))
    scripts["CivvisMapIcons.lua"], count = file:read("*a"), count + 1
    file:close()
end

local function set(words)
    local names = {}
    for word in words:gmatch("%S+") do names[word] = true end
    return names
end
-- Not `_G`, `io`, `os` or `debug`: Civ VI's scripts have none of them.
local lua = set([[assert error getmetatable ipairs loadstring math next pairs pcall print rawequal rawget rawset select setmetatable
    string table tonumber tostring type unpack xpcall include]])
-- All of these are used by Civ VI's own scripts, but for ExposedMembers, which it keeps for mods.
local game = set([[Automation CityManager CityCommandResults CityOperationResults CityOperationTypes CityProductionDirectives
    ContextPtr Controls DB DealAgreementTypes DealDirection DealItemTypes DealManager DealProposalAction DealValidationResult
    DefenseTypes DiplomacyManager DirectionTypes Events ExposedMembers Game GameCapabilities GameConfiguration GameEvents GameInfo GlobalParameters
    ImprovementBuilder InstanceManager KeyEvents Keys Locale LuaEvents Map MapLayers MilitaryFormationTypes Mouse
    NotificationManager PlayerConfigurations PlayerManager PlayerOperations Players PlayersVisibility TerrainManager UI UnitManager UnitOperationResults
    UnitOperationTypes Units WarTypes YieldTypes]])
-- The game's trade screen takes one of our files in, so that file knows the names of the screen (DiplomacyDealView.lua).
local tradeScreen = set("OnDiplomacyIncomingDeal ProposeWorkingDeal RequestEqualizeWorkingDeal SetLeaderDialog ms_bIsDemand")
-- Quick Deals' automator is wrapped via ReplaceUIScript only when Quick Deals is enabled, so our wrapper reads its helpers.
local quickDealsScreen = set([[AddAIOfferedItemsToDeal AddHumanOfferedItemsToDeal GetPlayerGoldInDeal GetPlayerOfferInDeal
    HasJobRunning UpdatePlayerGoldInDeal]])
-- TechFilterFunctions.lua:21 loads this extension in TechTree.lua (1971,2081).
local techTree = set("BuildTree HasCapability")
-- ToolTipHelper.lua includes this extension in ProductionPanel.lua (1568,2976).
local productionPanel = set("OnLocalPlayerChanged")
-- MapSearchPanel.lua:1289 runs the extension in the UI, where a pending
-- popup takes precedence over a text field (TunerUtilities.lua:187).
local mapSearch = set("UIManager")
-- MapLabelManager.lua:521,643 draws Gathering Storm labels for a revealed plot.
-- UnitFlagManager.lua:560 handles changes in fog for the same overlay.
-- Simple UI Adjustments uses the same extension in PlotInfo_Citizens.lua.
-- Its two optional handlers must exist before a preview can be restored.
local mapLabels = set([[OnPlotVisibilityChanged UnitFlag RevealedState
    ShowCitizens HideCitizens InterfaceModeTypes UILens]])

-- CivvisMapIcons.lua includes the game's icon manager and wraps its handlers.
local mapIcons = set([[ClearImprovementRecommendations ClearSettlementRecommendations GetNonEmptyAt OnLocalPlayerChanged
    OnPlotVisibilityChanged OnResourceChanged OnResourceRemovedFromMap OnResourceVisibilityChanged PlayerVisibilityManager
    Rebuild UnloadResourceIconAt VisibilityLayerTypes]])

-- The names a compiled chunk reads and those it defines: the instructions GETGLOBAL (5) and SETGLOBAL (7) of Lua 5.1.
local function names(source, label)
    local code = string.dump(assert(loadstring(source, "=" .. label)))
    local int, size, order, number = code:byte(8), code:byte(9), code:byte(10), code:byte(11)
    local at, reads, writes = 13, {}, {}
    local function whole(bytes)
        local value = 0
        for i = bytes, 1, -1 do value = value * 256 + code:byte(at + i - 1) end
        at = at + bytes
        return value
    end
    local function text()
        local length = whole(size)
        at = at + length
        return length > 0 and code:sub(at - length, at - 2) or nil
    end
    local function chunk()
        text() whole(int) whole(int)
        at = at + 4
        local orders, constants, lines = {}, {}, {}
        for i = 1, whole(int) do orders[i] = whole(order) end
        for i = 0, whole(int) - 1 do
            local kind = whole(1)
            if kind == 1 then at = at + 1 elseif kind == 3 then at = at + number elseif kind == 4 then constants[i] = text() end
        end
        for _ = 1, whole(int) do chunk() end
        for i = 1, whole(int) do lines[i] = whole(int) end
        for _ = 1, whole(int) do text() whole(int) whole(int) end
        for _ = 1, whole(int) do text() end
        for i, one in ipairs(orders) do
            local name = constants[math.floor(one / 16384)]
            if one % 64 == 5 then reads[name] = reads[name] or lines[i] elseif one % 64 == 7 then writes[name] = true end
        end
    end
    chunk()
    assert(at == #code + 1, "this is not the bytecode of Lua 5.1")
    return reads, writes
end
local function unknown(source, label)
    local reads, writes = names(source, label)
    local found = {}
    local screen = label:match("^DiplomacyDealView_") and tradeScreen
        or label == "TechFilterFunctions_Civvis.lua" and techTree
        or label == "MapSearchPanel_Civvis.lua" and mapSearch
        or label == "ToolTipLoader_CivvisProduction.lua" and productionPanel
        or label == "ToolTipLoader_CivvisMap.lua" and mapLabels
        or label == "CivvisMapIcons.lua" and mapIcons
        or (label == "CivvisRivalsQuickDeals.lua" and quickDealsScreen or {})
    for name, line in pairs(reads) do
        if not screen[name] and not writes[name] and not lua[name] and not game[name] then found[#found+1] = name .. " (" .. label .. ":" .. line .. ")" end
    end
    table.sort(found)
    return table.concat(found, ", ")
end

-- The check sees what it is meant to see, also in a function nobody calls.
assert(unknown("local a = 1\nlocal function idle() return weight(a) end\nkept = 2\nreturn kept, Game", "x") == "weight (x:2)")
assert(unknown("return UIManager:GetPopupStack()", "MapSearchPanel_Civvis.lua") == "")
assert(unknown("return UIManager:GetPopupStack()", "x") == "UIManager (x:1)")

assert(count >= 2 and scripts["CivvisRivals.lua"] and scripts["CivvisReport.lua"], "expected the scripts of the item")
-- Its script asks Observe.lua only who plays for whom. The look at the board, which needs the table of victories, is there
-- but never taken.
local bonuses = assert(scripts["CivvisBonuses.lua"])
local _, looks = bonuses:gsub("%f[%w]observe%(", "")
assert(looks == 1 and bonuses:find("local function observe(", 1, true), "the bonuses look at the board now: give them Pace.lua")
scripts["CivvisBonuses.lua"] = "local victories\n" .. bonuses

local wrong = {}
for name, text in pairs(scripts) do
    local found = unknown(text, name)
    if found ~= "" then wrong[#wrong+1] = found end
end
table.sort(wrong)
assert(#wrong == 0, "nobody defines " .. table.concat(wrong, ", "))

-- The offline whole-game check (rivals/play.lua, `workshop.py verify --play`) needs Civ VI's own files, so GitHub cannot run
-- it. On 2026-12-26 the interface script began to ask for ContextPtr, which that check did not have. It stopped every game
-- on the first line, and nobody saw it. So each name the two scripts read is one play.lua has, or stands here: the scripts
-- ask whether it is there first, or read it in a trade with a person, which that check never holds.
local absent = set("CityProductionDirectives DealAgreementTypes DealValidationResult GameCapabilities LuaEvents PlayerOperations UI")
if not built then
    local file = assert(io.open("tools/civ6_control/rivals/play.lua"))
    local offline = "\n" .. file:read("*a")
    file:close()
    local gone = {}
    for _, name in ipairs({"CivvisRivals.lua", "CivvisReport.lua"}) do
        -- It plays without the report's own page (rivals/play.py).
        local reads, writes = names((scripts[name]:gsub("\nlocal books = {.*", "")), name)
        for word, line in pairs(reads) do
            if not writes[word] and not lua[word] and not absent[word] and not offline:find("%f[%w]" .. word .. "%s*=[^=]") then
                gone[#gone+1] = word .. " (" .. name .. ":" .. line .. ")"
            end
        end
    end
    table.sort(gone)
    assert(#gone == 0, "the offline whole-game check has no " .. table.concat(gone, ", "))
end

-- Civ VI drops a script without a word when its main function holds too many local variables: with 194 one ran, with 196 it
-- did not (2026-12-25), though Lua 5.1 takes 200. Every script keeps room for ten more.
local function room(source, label) return loadstring(source .. "\n" .. ("local spare\n"):rep(10), "=" .. label) ~= nil end
assert(room(("local a\n"):rep(190), "x") and not room(("local a\n"):rep(191), "x"))
local full = {}
for name, text in pairs(scripts) do
    if not room(text, name) then full[#full+1] = name end
end
table.sort(full)
assert(#full == 0, "too many local variables, give a part its own do ... end: " .. table.concat(full, ", "))
print("every name in " .. count .. " scripts exists, and Civ VI takes them all")
