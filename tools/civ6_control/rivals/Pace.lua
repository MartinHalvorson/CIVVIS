-- EXPERIMENT, never merged: which of the open changes each computer seat plays. The
-- build writes the deal in (`rivals.files`). Without one every seat plays all of them.
--   s #9150 Settlers and Traders, g #9176 second government, c #9202 siege units,
--   w #9201 early Writing, r #9207 the conqueror's research
local deal = nil
local function plays(id, change)
    return not deal or assert(deal[id], "no hand was dealt to seat " .. tostring(id)):find(change, 1, true) ~= nil
end

-- Both the AI and the optional reference chart use the same comparison.
-- These are CIVVIS tournament results, never predictions about the player.
local lanes = {"holy", "tourist", "moonshot", "swing", "siege"}
local victories = {
    holy = "VICTORY_RELIGIOUS", tourist = "VICTORY_CULTURE",
    moonshot = "VICTORY_TECHNOLOGY", swing = "VICTORY_DIPLOMATIC",
    siege = "VICTORY_CONQUEST",
}
local function enabledVictories()
    local enabled = {}
    for _, lane in ipairs(lanes) do
        local key = victories[lane]
        enabled[lane] = GameInfo.Victories[key] ~= nil and Game.IsVictoryEnabled(key)
    end
    return enabled
end

local function duelTable()
    local majors = PlayerManager.GetWasEverAliveMajors or PlayerManager.GetAliveMajors
    return #majors() == 2
end

local single = {
    holy = "continents6_religion", tourist = "continents6_culture",
    moonshot = "continents6_science", swing = "continents6_diplomacy",
    siege = "continents6_domination",
}
local function reference(duel, enabled)
    if duel then
        return enabled.holy and "pangaea2" or "pangaea2_no_religion"
    end
    local count, only = 0, nil
    for _, key in ipairs(lanes) do
        if enabled[key] then count, only = count + 1, key end
    end
    if count == 1 then return single[only], only end
    if not enabled.swing then
        return enabled.holy and "continents6_no_diplo" or "continents6_no_diplo_religion"
    end
    return "continents6"
end
