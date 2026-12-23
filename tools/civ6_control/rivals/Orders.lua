-- Bids for the building a finished district is waiting for (orders.py). Every
-- city's behavior tree asks here once a turn, for every seat in the game. The game
-- does not say which city or whose, so the seat is the one whose turn it is, and a
-- bid is open to any of its cities: the auction finds the one that can build it.
local turnOf, standing = nil, {}

-- As many bids as there are cities that could start the building now (`lacks` in
-- Observe.lua). One that has been answered no longer counts, and one that nobody
-- answered lapses with its contract.
local function bid(name)
    local id = turnOf
    if not id or not eligible(Players[id]) then return false end
    local choice, turn = current(id), Game.GetCurrentGameTurn()
    local lacks = choice and choice.lacks and choice.lacks[name] or 0
    local key = id .. name
    local open = standing[key] or {lacks = 0}
    standing[key] = open
    for _ = lacks, open.lacks - 1 do table.remove(open, 1) end
    open.lacks = lacks
    while open[1] and turn - open[1] >= bidStands do table.remove(open, 1) end
    if #open >= lacks then return false end
    open[#open+1] = turn
    return true
end

local function takeBids()
    GameEvents.PlayerTurnStarted.Add(function(id) turnOf = id end)
    for name in pairs(bids) do
        GameEvents["CivvisRivalsBid_" .. name].Add(function()
            local ok, yes = pcall(bid, name)
            return ok and yes
        end)
    end
end
