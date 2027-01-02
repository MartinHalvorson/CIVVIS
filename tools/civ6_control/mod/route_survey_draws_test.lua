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
-- The seat's part of it, as it stands in CivvisSoloSeat.lua.
CivvisSolo = {}
local part = assert(io.open(here .. '/CivvisSoloSeat.lua', 'r'))
assert(loadstring(assert(part:read('*a'):match('%-%- BEGIN only for the built%-in engine[^\n]*\n(.-)\n\t%-%- ★ THE FIRST LOOK'))))()
part:close()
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
    local open = { seat = 0, turn = 88, panning = clock == 'pan', readFor = clock == 'slow' and .05 or nil }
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
        assert(menus - lastMenus <= (clock == 'slow' and 26 or 9), 'a draw read ' .. menus - lastMenus .. ' menus')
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

local closedMenus, compared, fewer = 0, 0, 0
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
    -- A slow computer with a still map: about a third of the draws.
    local usual = #draws
    got, draws = board(player, 'slow')
    assert(got == expected and #draws <= usual and (usual < 9 or #draws < usual / 2), 'slow: ' .. #draws .. ' draws, not ' .. usual)
    fewer = fewer + usual - #draws
    for _, pairs in ipairs(draws) do assert(pairs <= 528, 'a slow draw asked ' .. pairs .. ' pairs') end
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
assert(fewer > 60, 'a slow computer hardly saves a draw: ' .. fewer)

-- Without a Trader that could leave, a survey serves this turn's later looks and
-- the next two turns. With one, or with another city of ours, it is asked anew.
do
    wall, broken = 1000, nil
    local player = world(4, 6, 6)
    local traders, routes = 0, 0
    GameInfo = { Units = { [7] = { MakeTradeRoute = true }, [8] = {} } }
    local plain = player.GetCities
    player.GetUnits = function()
        local units = { { GetType = function() return 8 end } }
        for n = 1, traders do units[n + 1] = { GetType = function() return 7 end } end
        return { Members = function() return ipairs(units) end }
    end
    player.GetTrade = function() return { GetOutgoingRouteCapacity = function() return 3 end,
        GetInternationalYieldModifier = function() return 1 end } end
    local running = {}
    for _, city in player:GetCities():Members() do
        city.GetTrade = function() return { GetOutgoingRoutes = function() return running end } end
        break
    end
    local turn = 88
    -- What one look asks and learns.
    local function look()
        local open = { seat = 0, turn = turn, panning = false }
        ExposedMembers = { CivvisSoloOpen = open }
        local cities, answer = rows(player), nil
        asked = 0
        local done = CivvisTiles.openBoard(function()
            CivvisK.readAhead(player)
            answer = CivvisK.routeOptions(player, 0, cities, running)
        end, player, 0, turn)
        while not done do
            open.readSlice = nil
            CivvisTiles.pollBoard()
            done = CivvisTiles.openBoard(nil, player, 0, turn)
        end
        return asked, text(answer, cities)
    end
    CivvisSolo.survey = nil
    local first, told = look()
    assert(first > 0, 'the first look asks')
    for later = 0, 2 do
        turn = 88 + later
        local again, same = look()
        assert(again == 0 and same == told, 'turn ' .. turn .. ' asked ' .. again)
    end
    turn = 91
    assert(look() == first and look() == 0, 'the third turn asks again, once')
    traders = 1
    assert(look() == first and look() == first, 'a Trader that can leave gets the offers of the moment')
    running[1] = {}
    assert(look() == 0, 'one on its route does not')
    -- Asked from the Trader's city alone, the offers are for that look only. The last
    -- whole survey stays for the looks after it has left.
    running[1] = nil
    local whole = CivvisSolo.survey
    local home
    for _, city in plain(player):Members() do home = city; break end
    player.GetUnits = function() return { Members = function() return ipairs({ { GetType = function() return 7 end,
        GetX = function() return home:GetX() end, GetY = function() return home:GetY() end } }) end } end
    local part = look()
    assert(part > 0 and part < first and CivvisSolo.survey == whole, part .. ' of ' .. first)
    running[1] = {}
    assert(look() == 0 and CivvisSolo.survey == whole, 'the whole survey again')
    turn = whole.turn + 3
    assert(look() == first, 'too old: every city is asked')
    turn = turn - 1
    assert(look() == first, 'an earlier save asks again')
    local count = 0
    player.GetCities = function(self)
        local all, fewer = plain(self), {}
        for _, city in all:Members() do fewer[#fewer + 1] = city end
        fewer[#fewer] = nil
        return { Members = function() return ipairs(fewer) end, FindID = function(_, id) return all:FindID(id) end }
    end
    count = look()
    assert(count > 0 and count < first, 'a lost city asks again')
    player.GetUnits = function() error('no units') end
    assert(look() == count and look() == count, 'unknown Traders ask every time')
end

-- With a Trader that can leave, only the cities where Traders stand are asked. Where
-- they offer nothing, all are.
do
    GameInfo = { Units = { [7] = { MakeTradeRoute = true }, [8] = {}, [9] = { MakeTradeRoute = 1 } } }
    broken = nil
    local fewer, whole = 0, 0
    -- Nothing kept from an earlier look.
    local function fresh(player) CivvisSolo.survey = nil; return board(player) end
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
        local got = fresh(player)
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
        assert(fresh(player) == full and asked == pairsOfAll, 'a Trader between cities')
        units = { unit(8, 1, 1) }
        assert(fresh(player) == full and asked == pairsOfAll, 'no Trader')
        player.GetUnits = function() error('gone') end
        assert(fresh(player) == full and asked == pairsOfAll, 'unknown Traders')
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
