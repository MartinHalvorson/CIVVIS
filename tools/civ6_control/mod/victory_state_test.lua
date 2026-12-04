-- Execute the shipped victory callback with a mocked host, including an export failure.
local file = assert(io.open("tools/civ6_control/mod/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local callback = assert(source:match("(local function onTeamVictory.-)\nlocal function onPlayerDefeat"));
for _, fail in ipairs({false, true}) do
    local rows, exported = {}, false;
    local env = setmetatable({
        pcall = pcall, tostring = tostring,
        -- The ladder's config: no Hotseat key (one_more_turn_test.lua has a hotseat seat's).
        cfg = {}, CivvisSeat = {},
        try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v; end return fallback; end,
        Game = {GetLocalPlayer = function() return 0; end, GetCurrentGameTurn = function() return 251; end},
        Players = {[0] = {GetTeam = function() return 0; end, GetScore = function() return 672; end}},
        GameInfo = {Victories = {[0] = {VictoryType = "VICTORY_SCORE"}}},
        CivvisQueue = {resetTimescale = function() end},
        turnsPlayed = 250,
        exportState = function(_, pid, turn, frame, kind, terminalSnapshot)
            assert(pid == 0 and turn == 251 and frame == 0);
            assert(kind == nil and terminalSnapshot == true);
            if fail then error("export unavailable"); end
            exported = true;
            rows[#rows + 1] = {"state", {terminal_snapshot = terminalSnapshot}};
        end,
        emit = function(kind, row) rows[#rows + 1] = {kind, row}; end,
    }, {__index = _G});
    local chunk = assert(loadstring(callback .. "\nonTeamVictory(0, 0, 1);", "victory"));
    setfenv(chunk, env); chunk();
    local final = rows[#rows];
    assert(final[1] == "victory" and final[2].won == true and final[2].turn == 251);
    assert(final[2].victory_type == "VICTORY_SCORE" and final[2].turns_played == 250);
    assert(exported == not fail);
    if fail then assert(rows[1][1] == "final_state_error");
    else assert(rows[1][1] == "state" and rows[1][2].terminal_snapshot == true); end
end
print("victory state callback passed");
