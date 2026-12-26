-- Numbers for the Workshop's generated WebAssembly code, in ordinary Lua 5.1.
-- An i32 is an unsigned number. An i64 is two of them, low word first, as two
-- arguments or two results. A float is a Lua number. What is short enough
-- stands in the generated code itself. These are the rest.
do
    local floor, abs, huge, sqrt = math.floor, math.abs, math.huge, math.sqrt
    local W, SIGN, EXACT = 4294967296, 2147483648, 9007199254740992
    for n = 0, 64 do P[n] = 2 ^ n end

    -- One byte of each operand at a time, from a table of 65536 answers.
    -- Keep the natural index x * 256 + y. Only the zero pair lies
    -- outside Lua's array part, and no lookup has to add one.
    local band8 = {[0] = 0}
    for n = 1, 8 do
        local half, size, wider = 2 ^ (n - 1), 2 ^ n, {}
        for x = 0, size - 1 do
            for y = 0, size - 1 do
                wider[x * size + y] = band8[floor(x / 2) * half + floor(y / 2)] * 2 + (x % 2) * (y % 2)
            end
        end
        band8 = wider
    end
    local function band(x, y)
        if x == 0 or y == 0 then return 0 end
        local a, b = x % 256, y % 256
        if y == b or x == a then return band8[a * 256 + b] end
        local c, d = x % 65536, y % 65536
        local e, f = x % 16777216, y % 16777216
        return band8[a * 256 + b] + band8[(c - a) + (d - b) / 256] * 256
            + band8[(e - c) / 256 + (f - d) / 65536] * 65536
            + band8[(x - e) / 65536 + (y - f) / 16777216] * 16777216
    end
    N.band = band
    -- Common in either half of a wide integer or a sparse mask.
    function N.bor(a, b)
        if a == 0 then return b end
        if b == 0 then return a end
        return a + b - band(a, b)
    end
    function N.bxor(a, b)
        if a == 0 then return b end
        if b == 0 then return a end
        if a == b then return 0 end
        return a + b - 2 * band(a, b)
    end

    -- 32-bit integers

    local function signed(x) if x >= SIGN then return x - W end return x end
    local function mul(a, b)
        local p = a * b
        if p < EXACT then return p % W end
        local l = a % 65536
        return (l * b + (a - l) * (b % 65536)) % W
    end
    N.mul = mul
    function N.shr_s(a, b)
        a = signed(a)
        local k = P[b % 32]
        return (a - a % k) / k % W
    end
    function N.rotl(a, b)
        b = b % 32
        local q = P[32 - b]
        local l = a % q
        return l * P[b] + (a - l) / q
    end
    function N.rotr(a, b) return N.rotl(a, 32 - b % 32) end
    function N.extend8(x) return x >= 128 and x + 4294967040 or x end
    function N.extend16(x) return x >= 32768 and x + 4294901760 or x end
    local function nonzero(low, high)
        if low == 0 and (high or 0) == 0 then error("integer divide by zero") end
    end
    function N.div_u(a, b)
        nonzero(b)
        return (a - a % b) / b
    end
    function N.rem_u(a, b)
        nonzero(b)
        return a % b
    end
    function N.div_s(a, b)
        nonzero(b)
        if a == SIGN and b == W - 1 then error("integer overflow") end
        a, b = signed(a), signed(b)
        local x, y = abs(a), abs(b)
        local q = (x - x % y) / y
        if (a < 0) ~= (b < 0) then q = -q end
        return q % W
    end
    function N.rem_s(a, b)
        nonzero(b)
        a = signed(a)
        local r = abs(a) % abs(signed(b))
        return (a < 0 and -r or r) % W
    end

    local zeros, ones = {[0] = 8}, {[0] = 0}
    for n = 1, 255 do
        ones[n] = ones[floor(n / 2)] + n % 2
        zeros[n] = n % 2 == 0 and 1 + zeros[n / 2] or 0
    end
    local function clz(a)
        local n = 0
        if a < 65536 then n, a = 16, a * 65536 end
        if a < 16777216 then n, a = n + 8, a * 256 end
        if a < 268435456 then n, a = n + 4, a * 16 end
        if a < 1073741824 then n, a = n + 2, a * 4 end
        if a >= SIGN then return n end
        return a == 0 and 32 or n + 1
    end
    local function ctz(a)
        if a % 256 ~= 0 then return zeros[a % 256] end
        if a % 65536 ~= 0 then return 8 + zeros[a % 65536 / 256] end
        if a % 16777216 ~= 0 then return 16 + zeros[a % 16777216 / 65536] end
        return 24 + zeros[a / 16777216]
    end
    local function popcnt(a)
        return ones[a % 256] + ones[floor(a / 256) % 256]
            + ones[floor(a / 65536) % 256] + ones[floor(a / 16777216)]
    end
    N.clz, N.ctz, N.popcnt = clz, ctz, popcnt

    -- 64-bit integers

    function N.clz64(l, h) if h == 0 then return 32 + clz(l) end return clz(h) end
    function N.ctz64(l, h) if l == 0 then return 32 + ctz(h) end return ctz(l) end
    function N.popcnt64(l, h) return popcnt(l) + popcnt(h) end
    local function mul64(al, ah, bl, bh)
        if ah == 0 and bh == 0 then
            local p = al * bl
            if p < EXACT then
                local l = p % W
                return l, (p - l) / W
            end
        end
        -- Three partial products below 2^53 and what they carry.
        local x, y = al % 65536, bl % 65536
        local u, v = (al - x) / 65536, (bl - y) / 65536
        local p = x * y + (x * v + y * u) * 65536
        local l = p % W
        local h = u * v + (p - l) / W
        if ah ~= 0 then h = h + mul(ah, bl) end
        if bh ~= 0 then h = h + mul(al, bh) end
        return l, h % W
    end
    N.mul64 = mul64
    function N.shl64(l, h, n)
        n = n % 64
        if n >= 32 then return 0, l * P[n - 32] % W end
        local q = P[32 - n]
        local low = l % q
        return low * P[n], (h % q) * P[n] + (l - low) / q
    end
    function N.shr_u64(l, h, n)
        n = n % 64
        if n >= 32 then
            local q = P[n - 32]
            return (h - h % q) / q, 0
        end
        local q = P[n]
        local low = h % q
        return (l - l % q) / q + low * P[32 - n], (h - low) / q
    end
    function N.shr_s64(l, h, n)
        n = n % 64
        local top = signed(h)
        if n >= 32 then
            local q = P[n - 32]
            return (top - top % q) / q % W, h >= SIGN and W - 1 or 0
        end
        local q = P[n]
        local low = top % q
        return (l - l % q) / q + low * P[32 - n], (top - low) / q % W
    end
    local function rotl64(l, h, n)
        n = n % 64
        if n >= 32 then l, h, n = h, l, n - 32 end
        local p, q = P[n], P[32 - n]
        local a, b = l % q, h % q
        return a * p + (h - b) / q, b * p + (l - a) / q
    end
    N.rotl64 = rotl64
    function N.rotr64(l, h, n) return rotl64(l, h, 64 - n % 64) end
    local function neg64(l, h)
        if l == 0 then return 0, (W - h) % W end
        return W - l, W - 1 - h
    end
    -- Quotient and remainder of unsigned numbers, two words each.
    local function divide(al, ah, bl, bh)
        nonzero(bl, bh)
        if bh == 0 then
            if ah == 0 then
                local r = al % bl
                return (al - r) / bl, 0, r, 0
            end
            -- Long division in base 65536: no partial dividend passes 2^48.
            local r = ah % bl
            local high = (ah - r) / bl
            local l = al % 65536
            local t = r * 65536 + (al - l) / 65536
            r = t % bl
            local middle = (t - r) / bl
            t = r * 65536 + l
            r = t % bl
            return middle * 65536 + (t - r) / bl, high, r, 0
        end
        -- The quotient fits 32 bits, so a double misses it by one at most.
        -- Start below it: one too many could leave the 64 bits.
        local q = floor((ah * W + al) / (bh * W + bl)) - 1
        if q < 0 then q = 0 end
        local pl, ph = mul64(q, 0, bl, bh)
        local l, h = al - pl, ah - ph
        if l < 0 then l, h = l + W, h - 1 end
        while h > bh or (h == bh and l >= bl) do
            q, l, h = q + 1, l - bl, h - bh
            if l < 0 then l, h = l + W, h - 1 end
        end
        return q, 0, l, h
    end
    function N.div_u64(al, ah, bl, bh)
        local l, h = divide(al, ah, bl, bh)
        return l, h
    end
    function N.rem_u64(al, ah, bl, bh)
        local _, _, l, h = divide(al, ah, bl, bh)
        return l, h
    end
    function N.div_s64(al, ah, bl, bh)
        local flip = (ah >= SIGN) ~= (bh >= SIGN)
        if ah >= SIGN then al, ah = neg64(al, ah) end
        if bh >= SIGN then bl, bh = neg64(bl, bh) end
        local l, h = divide(al, ah, bl, bh)
        if flip then return neg64(l, h) end
        if h >= SIGN then error("integer overflow") end
        return l, h
    end
    function N.rem_s64(al, ah, bl, bh)
        local minus = ah >= SIGN
        if minus then al, ah = neg64(al, ah) end
        if bh >= SIGN then bl, bh = neg64(bl, bh) end
        local _, _, l, h = divide(al, ah, bl, bh)
        if minus then return neg64(l, h) end
        return l, h
    end

    -- Floats. Lua shows neither a NaN's payload nor its sign, so every NaN
    -- leaves here as the positive quiet one.

    local function minus(x) return x < 0 or (x == 0 and 1 / x < 0) end
    N.f64_abs, N.f64_ceil, N.f64_floor, N.f64_sqrt = abs, math.ceil, floor, sqrt
    function N.f64_trunc(x) if x < 0 then return -floor(-x) end return floor(x) end
    function N.f64_nearest(x)
        local a = abs(x)
        if x == 0 or x ~= x or a >= 4503599627370496 then return x end
        a = (a + 4503599627370496) - 4503599627370496
        return x < 0 and -a or a
    end
    function N.f64_min(a, b)
        if a ~= a or a < b or (a == 0 and b == 0 and minus(a)) then return a end
        return b
    end
    function N.f64_max(a, b)
        if a ~= a or a > b or (a == 0 and b == 0 and not minus(a)) then return a end
        return b
    end
    function N.f64_copysign(a, b) return minus(b) and -abs(a) or abs(a) end
    -- Of two constants. The Lua compiler would fold them, and it takes the
    -- two zeros for one.
    function N.f64_neg(x) return -x end
    function N.f64_add(a, b) return a + b end
    function N.f64_sub(a, b) return a - b end
    function N.f64_mul(a, b) return a * b end
    function N.f64_div(a, b) return a / b end

    local frexp = math.frexp or function(x)
        -- Not every sandbox has it. Powers of two scale without rounding.
        local e, step = 0, 512
        if x >= 1 then x, e = x / 2, 1 end
        while step >= 1 do
            if x >= 2 ^ (step - 1) then x, e = x / 2 ^ step, e + step
            elseif x < 2 ^ -step then x, e = x * 2 ^ step, e - step end
            step = step / 2
        end
        return x, e
    end
    -- To single precision: half to even, subnormals and overflow included.
    -- Adding and taking off a power of two rounds at the wanted bit.
    local LIMIT = 2 ^ 128
    local function f32(x)
        if x == 0 or x ~= x then return x end
        local a = abs(x)
        if a >= LIMIT then return x < 0 and -huge or huge end
        local _, e = frexp(a)
        local bias = 2 ^ ((e > -126 and e or -125) + 28)
        a = (a + bias) - bias
        if a >= LIMIT then a = huge end
        return x < 0 and -a or a
    end
    N.f32 = f32
    function N.bits32(x)
        if x ~= x then return 2143289344 end
        local sign, a = minus(x) and SIGN or 0, abs(x)
        if a >= LIMIT then return sign + 2139095040 end
        if a < 2 ^ -126 then return sign + a * 2 ^ 149 end
        local fraction, e = frexp(a)
        return sign + (e + 125) * 8388608 + fraction * 16777216
    end
    function N.f32_bits(x)
        local sign = x >= SIGN
        if sign then x = x - SIGN end
        local m = x % 8388608
        local e = (x - m) / 8388608
        local v
        if e == 0 then v = m * 2 ^ -149
        elseif e == 255 then v = m == 0 and huge or 0 / 0
        else v = (m + 8388608) * 2 ^ (e - 150) end
        if sign then return -v end
        return v
    end
    local M20, M52, TINY = 1048576, 4503599627370496, 2 ^ -1074
    local scale = {}
    for e = 1, 2046 do scale[e] = 2 ^ (e - 1075) end
    function N.f64(l, h)
        if h == 0 and l == 0 then return 0 end
        local sign = h >= SIGN
        if sign then h = h - SIGN end
        local m = h % M20
        local e = (h - m) / M20
        local v
        if e == 0 then v = (m * W + l) * TINY
        elseif e == 2047 then v = m == 0 and l == 0 and huge or 0 / 0
        else v = (M52 + m * W + l) * scale[e] end
        if sign then return -v end
        return v
    end
    function N.bits64(x)
        if x == 0 then return 0, 1 / x < 0 and SIGN or 0 end
        if x ~= x then return 0, 2146959360 end
        local sign = 0
        if x < 0 then sign, x = SIGN, -x end
        if x == huge then return 0, sign + 2146435072 end
        if x < 2 ^ -1022 then
            x = x / TINY
        else
            local fraction, e = frexp(x)
            x, sign = fraction * EXACT, sign + (e + 1021) * M20
        end
        local l = x % W
        return l, sign + (x - l) / W
    end

    -- Between integers and floats

    function N.f64_convert_i64_s(l, h) return signed(h) * W + l end
    -- One rounding only. From 2^53 on, what a double has no room for becomes
    -- a sticky bit far below the last bit of the result.
    local function single(l, h)
        if h >= 2097152 and l % 4096 ~= 0 then l = l - l % 4096 + 2048 end
        return f32(h * W + l)
    end
    N.f32_convert_i64_u = single
    function N.f32_convert_i64_s(l, h)
        if h >= SIGN then return -single(neg64(l, h)) end
        return single(l, h)
    end
    local function converter(wide, sign, sat)
        local limit = wide and (sign and 2 ^ 63 or 2 ^ 64) or (sign and SIGN or W)
        local least = sign and -limit or 0
        return function(x)
            local n
            if x ~= x then
                if not sat then error("invalid conversion to integer") end
                n = 0
            else
                n = x < 0 and -floor(-x) or floor(x)
                if n < least or n >= limit then
                    if not sat then error("integer overflow") end
                    if n >= limit then
                        if not wide then return limit - 1 end
                        return W - 1, sign and SIGN - 1 or W - 1
                    end
                    n = least
                end
            end
            if not wide then return n % W end
            local a = abs(n)
            local l = a % W
            if n < 0 then return neg64(l, (a - l) / W) end
            return l, (a - l) / W
        end
    end
    for _, size in ipairs({"i32_", "i64_"}) do
        for _, op in ipairs({"trunc_", "trunc_sat_"}) do
            for _, side in ipairs({"_u", "_s"}) do
                local f = converter(size == "i64_", side == "_s", op == "trunc_sat_")
                N[size .. op .. "f32" .. side], N[size .. op .. "f64" .. side] = f, f
            end
        end
    end
end
