-- The watched table (src/strategies.rs, table). Only deployment players
-- enter. The highest rated take the first seats. Rotate one
-- other opponent, or two from five seats up.
--
-- Match the site's deal for a given seed without taking a random number
-- from Civ VI. Lua 5.1 numbers lose precision above 2^53. Four little-endian
-- 16-bit digits suffice for the wrapping arithmetic of foundation/src/rng.rs.
-- This runs once per table, never in the turn loop.
local function tableDraw(seed)
    local base = 65536
    local function add(x, y)
        local z, carry = {}, 0
        for i=1,4 do
            local n = x[i] + y[i] + carry
            z[i], carry = n % base, math.floor(n / base)
        end
        return z
    end
    local function multiply(x, y)
        local z, carry = {}, 0
        for i=1,4 do
            for j=1,i do carry = carry + x[j] * y[i+1-j] end
            z[i], carry = carry % base, math.floor(carry / base)
        end
        return z
    end
    local function xor(x, y)
        local z = {}
        for i=1,4 do
            local a, b, n, bit = x[i], y[i], 0, 1
            for j=1,16 do
                if a%2 ~= b%2 then n = n + bit end
                a, b, bit = math.floor(a/2), math.floor(b/2), 2*bit
            end
            z[i] = n
        end
        return z
    end
    local function shift(x, bits, wrap)
        local step, mult = math.floor(bits / 16), 2^(bits % 16)
        local function part(i)
            return x[wrap and (i-1)%4+1 or i] or 0
        end
        local z = {}
        for i=1,4 do
            z[i] = (part(i-step) * mult) % base + math.floor(part(i-step-1) * mult / base)
        end
        return z
    end
    local sm = xor({seed % base, math.floor(seed/base) % base, 0, 0}, {0xd0a1,0xea75,0xe0f5,0x7ab1})
    local function nextWord()
        sm = add(sm, {0x7c15,0x7f4a,0x79b9,0x9e37})
        local z = multiply(xor(sm, shift(sm,-30)), {0xe5b9,0x1ce4,0x476d,0xbf58})
        z = multiply(xor(z, shift(z,-27)), {0x11eb,0x1331,0x49bb,0x94d0})
        return xor(z, shift(z,-31))
    end
    local a, b, c, d = nextWord(), nextWord(), nextWord(), nextWord()
    return function(size)
        local word = add(shift(add(a,d),23,true),a)
        local t = shift(b,17)
        c, d = xor(c,a), xor(d,b)
        b, a = xor(b,c), xor(a,d)
        c, d = xor(c,t), shift(d,45,true)
        local n = 0
        for i=4,1,-1 do n = (n*base + word[i]) % size end
        return n + 1
    end
end

local siteKey = "CivvisRivalsSite1"
local function siteTable(config, order, excluded, saved)
    local ranked, valid, dealt = {}, {}, {}
    for _, key in ipairs(siteRanks) do
        if key == "jack" or key == "forward" or key == "foundry" or config.enabled[key] then
            ranked[#ranked+1], valid[key] = key, true
        end
    end
    -- Ratings can change with a Workshop update. Keep the original draw
    -- across eliminations, liberation and a handoff to or from the app.
    if type(saved) == "string" then
        for seat, key in saved:gmatch("(%d+)=(%a+)") do
            if valid[key] then dealt[tonumber(seat)] = key end
        end
    end
    local draw = tableDraw(config.seed)
    local hand = {}
    for i=1,#order do hand[i] = ranked[(i-1) % #ranked + 1] end
    if #order >= 2 and #order <= #ranked then
        local fixed = #order - (#order >= 5 and 2 or 1)
        local waiting = {}
        for i=fixed+1,#ranked do waiting[#waiting+1] = ranked[i] end
        for i=fixed+1,#order do hand[i] = table.remove(waiting, draw(#waiting)) end
    end
    for i=#hand,2,-1 do
        local j = draw(i)
        hand[i], hand[j] = hand[j], hand[i]
    end
    for i, id in ipairs(order) do dealt[id] = dealt[id] or hand[i] end
    for _, id in ipairs(order) do
        if dealt[id] == "holy" and excluded(id) then
            dealt[id] = "jack"
            for _, other in ipairs(order) do
                if dealt[other] ~= "holy" and not excluded(other) then
                    dealt[id], dealt[other] = dealt[other], "holy"
                    break
                end
            end
        end
    end
    local rows = {}
    for i, id in ipairs(order) do rows[i] = id .. "=" .. dealt[id] end
    return dealt, table.concat(rows, ",")
end
