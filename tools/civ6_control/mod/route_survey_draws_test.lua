-- The embedded seat asks for its trade routes over several draws.
--
-- In a Large game at turn 88 a rival asked about up to 1,356 pairs of cities in
-- one update, 60 to 139 ms, in every look at the board. The answers must be the
-- ones a single update gave: same rows, same order, same empty menus. What the
-- cities can build and buy is read ahead of the board in the same way.
local here = arg[0]:match('(.*)/[^/]*$') or '.'
local function stub()
    return setmetatable({}, { __index = function() return stub() end,
        __call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
CivvisControlConfig = {}
Automation = { Log = function() end }
local say = print
print = function() end
assert(loadfile(here .. '/CivvisControlAgent.lua'))()
YieldTypes = { FOOD = 0, PRODUCTION = 1, GOLD = 2, SCIENCE = 3, CULTURE = 4, FAITH = 5 }

-- A world of players and cities whose answers depend on the pair alone.
local asked, broken, wall
local menus = 0
CivvisMenus.buildable = function(city) menus, wall = menus + 1, wall + 0.002; return 'build ' .. city:GetID() end
CivvisMenus.purchasable = function() menus, wall = menus + 1, wall + 0.002; error('no answer') end
local function world(seed, players, towns)
    math.randomseed(seed)
    local w = { list = {}, may = {}, pays = {} }
    for id = 0, players - 1 do
        local cities = {}
        for n = 1, id == 0 and towns or math.random(0, towns) do
            local x, y = math.random(0, 80), math.random(0, 50)
            local cid = n * 65536 + math.random(0, 3)
            cities[n] = { GetID = function() return cid end, GetX = function() return x end, GetY = function() return y end,
                GetTrade = function() return { GetOutgoingRoutes = function() return {} end } end }
        end
        w.list[id + 1] = { GetID = function() return id end,
            GetCities = function() return { Members = function() return ipairs(cities) end,
                FindID = function(_, cid) for _, c in ipairs(cities) do if c:GetID() == cid then return c end end end } end,
            GetTrade = function() return { GetOutgoingRouteCapacity = function() return 1 end,
                GetInternationalYieldModifier = function(_, i) return i == 2 and 1.5 or 1 end } end }
    end
    local function key(...) return table.concat({ ... }, '/') end
    local function draw(t, k, fn) if t[k] == nil then t[k] = fn() end return t[k] end
    local closed = math.random(1, towns) * 65536
    Game = { GetPlayers = function() return w.list end, GetLocalPlayer = function() return 0 end,
        GetCurrentGameTurn = function() return 88 end,
        GetTradeManager = function() return {
            CanStartRoute = function(_, pid, from, other, to)
                asked, wall = asked + 1, wall + 0.0001
                if broken and other == broken then error('no answer') end
                return draw(w.may, key(from, other, to), function()
                    return from - from % 65536 ~= closed and math.random() < 0.2 end)
            end,
            CalculateOriginYieldsFromPotentialRoute = function(_, pid, from, other, to)
                return draw(w.pays, key(from, other, to), function()
                    return { math.random(0, 4), 0, math.random(0, 9), math.random(0, 2), 0, 0 } end) end,
            CalculateOriginYieldsFromPath = function() return { 0, 0, 1, 0, 0, 0 } end,
            CalculateOriginYieldsFromModifiers = function() end,
        } end }
    PlayersVisibility = { [0] = { IsRevealed = function(_, x) return x % 7 ~= 0 end } }
    return w.list[1]
end
local function rows(player)
    local out = {}
    for _, city in player:GetCities():Members() do out[#out + 1] = { id = city:GetID() } end
    return out
end
local function text(options, cities)
    local out = {}
    for _, o in ipairs(options or {}) do
        local pays = {}
        for name, value in pairs(o.yields) do pays[#pays + 1] = name .. value end
        table.sort(pays)
        assert(o.total == nil)
        out[#out + 1] = table.concat({ o.origin, o.origin_x, o.origin_y, o.dest_player, o.dest, o.dest_x, o.dest_y,
            table.concat(pays, ',') }, ' ')
    end
    for _, city in ipairs(cities) do out[#out + 1] = city.id .. ' ' .. tostring(city.no_trade_route) end
    return options == nil and 'nil' or table.concat(out, '\n')
end

-- The survey as it was, in one update (main at 2026-12-29), for comparison.
local function before(player, pid, cities)
    local trade, manager, out = player:GetTrade(), Game.GetTradeManager(), {}
    local names = { food = 0, production = 1, gold = 2, science = 3, culture = 4, faith = 5 }
    for _, origin in player:GetCities():Members() do
        local id, options, denied, complete = origin:GetID(), {}, false, true
        for _, other in ipairs(Game.GetPlayers()) do
            local otherId = other:GetID()
            local ok = pcall(function()
                for _, city in other:GetCities():Members() do
                    local cid = city:GetID()
                    local pair = otherId ~= pid or cid ~= id
                    local offered = pair and manager:CanStartRoute(pid, id, otherId, cid)
                    if pair then
                        if offered ~= false then complete = false
                        elseif not denied then
                            denied = otherId == pid or PlayersVisibility[pid]:IsRevealed(city:GetX(), city:GetY())
                        end
                    end
                    if offered then
                        local a = manager:CalculateOriginYieldsFromPotentialRoute(pid, id, otherId, cid)
                        local b = manager:CalculateOriginYieldsFromPath(pid, id, otherId, cid)
                        local yields, total = {}, 0
                        for name, i in pairs(names) do
                            yields[name] = (a[i + 1] + b[i + 1]) * (otherId ~= pid and trade:GetInternationalYieldModifier(i) or 1)
                            total = total + yields[name]
                        end
                        options[#options + 1] = { origin = id, origin_x = origin:GetX(), origin_y = origin:GetY(),
                            dest = cid, dest_player = otherId, dest_x = city:GetX(), dest_y = city:GetY(),
                            yields = yields, total = total }
                    end
                end
            end)
            if not ok then complete = false end
        end
        for _, row in ipairs(cities) do if row.id == id and denied and complete then row.no_trade_route = true end end
        table.sort(options, function(a, b) return a.total > b.total end)
        for i = 1, math.min(12, #options) do options[i].total = nil; out[#out + 1] = options[i] end
    end
    return #out > 0 and out or nil
end

-- One board of the embedded seat: what it reads, and the pairs of each draw.
local function board(player, clock)
    local open = { seat = 0, turn = 88, panning = clock == 'pan' }
    if clock == 'tail' then
        -- A post-order terrain scan has already used 14 ms of this draw.
        open.polling, open.readSlice = true, wall - .014
    end
    ExposedMembers = { CivvisSoloOpen = open }
    CivvisControlConfig.SoloEmbedded = true
    DB = { Query = function() if clock == false then error('no such table') end
        if clock == 'frozen' then return { { seconds = 1000 } } end
        return { { seconds = wall } } end }
    CivvisClock.now = function() return 5 end
    local cities, answer, inBoard, draws = rows(player), nil, nil, {}
    asked, menus = 0, 0
    local function start()
        CivvisK.readAhead(player)
        local had, read = asked, menus
        answer = CivvisK.routeOptions(player, 0, cities, {})
        for _, city in player:GetCities():Members() do
            assert(CivvisMenus.read(city, 'buildable') == 'build ' .. city:GetID())
            assert(CivvisMenus.read(city, 'purchasable') == nil, 'a menu that failed stays unknown')
        end
        inBoard = asked - had + menus - read
    end
    local done, last, lastMenus = CivvisTiles.openBoard(start, player, 0, 88), 0, 0
    while true do
        draws[#draws + 1], last = asked - last, asked
        assert(menus - lastMenus <= 9, 'a draw read ' .. menus - lastMenus .. ' menus')
        lastMenus = menus
        if done then break end
        assert(answer == nil and #draws < 500)
        open.readSlice = nil
        if #draws == 1 and not open.polling then
            assert(not CivvisTiles.pollBoard(), 'published before the first poll')
        end
        assert(CivvisTiles.pollBoard(), 'skipped a later draw')
        done = CivvisTiles.openBoard(nil, player, 0, 88)
    end
    assert(CivvisTiles.reading == nil, 'the answers do not outlive their board')
    return text(answer, cities), draws, inBoard
end

local closedMenus, compared = 0, 0
for seed = 1, 60 do
    broken = seed % 5 == 0 and 2 or nil
    wall = 1000
    local player = world(seed, 4 + seed % 7, 2 + seed % 9)
    asked = 0
    local cities = rows(player)
    local expected = text(before(player, 0, cities), cities)
    local again = rows(player)
    CivvisTiles.reading = nil
    assert(text(CivvisK.routeOptions(player, 0, again, {}), again) == expected, 'in one update, seed ' .. seed)
    local got, draws, inBoard = board(player)
    assert(got == expected, 'over several draws, seed ' .. seed)
    assert(inBoard == 0, 'the board does not ask a second time')
    for _, pairs in ipairs(draws) do assert(pairs <= 176, 'a draw asked ' .. pairs .. ' pairs') end
    if expected:find(' true', 1, true) then closedMenus = closedMenus + 1 end
    got, draws = board(player, 'pan')
    assert(got == expected)
    for _, pairs in ipairs(draws) do assert(pairs <= 96, 'panning: ' .. pairs) end
    got, draws = board(player, 'tail')
    assert(got == expected and draws[1] <= 32, 'terrain and routes share the draw')
    -- Without a clock that moves inside an update, count.
    got, draws = board(player, false)
    assert(got == expected)
    for _, pairs in ipairs(draws) do assert(pairs <= 96) end
    got, draws = board(player, 'frozen')
    assert(got == expected)
    for _, pairs in ipairs(draws) do assert(pairs <= 96, 'frozen clock: ' .. pairs) end
    compared = compared + 1
end
assert(compared == 60 and closedMenus > 5, 'the comparison met empty menus: ' .. closedMenus)

-- With a Trader that can leave, only the cities where Traders stand are asked. Where
-- they offer nothing, all are.
do
    GameInfo = { Units = { [7] = { MakeTradeRoute = true }, [8] = {}, [9] = { MakeTradeRoute = 1 } } }
    broken = nil
    local fewer, whole = 0, 0
    for seed = 1, 60 do
        wall = 1000
        local player = world(seed, 4 + seed % 7, 3 + seed % 8)
        local towns, stand = {}, {}
        for _, city in player:GetCities():Members() do towns[#towns + 1] = city end
        local function unit(kind, x, y) return { GetType = function() return kind end, GetX = function() return x end, GetY = function() return y end } end
        local units = { unit(8, towns[1]:GetX(), towns[1]:GetY()) }
        for n = 1, 1 + seed % 2 do
            local city = towns[1 + (seed + n) % #towns]
            units[#units + 1] = unit(n == 1 and 7 or 9, city:GetX(), city:GetY())
            for _, town in ipairs(towns) do
                if town:GetX() == city:GetX() and town:GetY() == city:GetY() then stand[town:GetID()] = true end
            end
        end
        player.GetUnits = function() return { Members = function() return ipairs(units) end } end
        local cities = rows(player)
        local all, pairsOfAll = before(player, 0, cities) or {}, asked
        asked = 0
        before(player, 0, rows(player))
        pairsOfAll = asked
        local want, first = {}, {}
        for _, row in ipairs(all) do if stand[row.origin] then want[#want + 1] = row end end
        local part = #want > 0
        if part then
            for _, city in ipairs(cities) do if not stand[city.id] then city.no_trade_route = nil end end
        else
            want = all
        end
        local got = board(player)
        assert(got == text(#want > 0 and want or nil, cities), 'the routes of the moment, seed ' .. seed)
        if part then
            assert(asked * #towns <= pairsOfAll * (1 + seed % 2), asked .. ' of ' .. pairsOfAll)
            fewer = fewer + 1
        else
            assert(asked == pairsOfAll)
            whole = whole + 1
        end
        -- Every Trader on its way, none in a city, or units that cannot be read: as before.
        local full = text(#all > 0 and all or nil, (function() local c = rows(player); before(player, 0, c); return c end)())
        units = { unit(7, -5, -5) }
        assert(board(player) == full and asked == pairsOfAll, 'a Trader between cities')
        units = { unit(8, 1, 1) }
        assert(board(player) == full and asked == pairsOfAll, 'no Trader')
        player.GetUnits = function() error('gone') end
        assert(board(player) == full and asked == pairsOfAll, 'unknown Traders')
    end
    assert(fewer > 30 and whole > 0, fewer .. ' and ' .. whole)
    assert(CivvisK.departures({ GetUnits = function() return { Members = function() return ipairs({
        { GetType = function() return 7 end, GetX = function() return 1 end, GetY = function() return 2 end } }) end } end }, 1) == nil,
        'the only one is on its route')
end

-- A large world takes several draws, and its board comes in a draw of its own.
wall, broken = 1000, nil
local big = world(7, 12, 12)
local _, draws = board(big)
assert(#draws >= 4 and draws[#draws] == 0, #draws .. ' draws')

-- With every slot in use, or no thread, nothing is asked ahead of the board.
local trade = big.GetTrade
big.GetTrade = function() local t = trade(); t.GetOutgoingRouteCapacity = function() return 0 end return t end
local none, idle = board(big)
assert(none == 'nil' and asked == 0 and idle[#idle] == 0 and menus == 24)
big.GetTrade = trade
CivvisTiles.reading, asked = nil, 0
CivvisK.readAhead(big)
assert(asked == 0)
for _, city in big:GetCities():Members() do
    assert(CivvisMenus.read(city, 'buildable') == 'build ' .. city:GetID(), 'no board is being read')
end

-- A reading that fails costs the routes, never the turn.
local members = big.GetCities
big.GetCities = function() error('gone') end
assert(CivvisK.routeSurvey(big, 0) == nil)
big.GetCities = members
local manager = Game.GetTradeManager
Game.GetTradeManager = function() return nil end
assert(CivvisK.routeSurvey(big, 0) == nil)
Game.GetTradeManager = manager
say('route survey: ' .. compared .. ' worlds the same in one update and over several draws')
