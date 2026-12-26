-- Numeric instructions for the Workshop's generated WebAssembly code. The
-- surrounding chunk provides local N = {}. All i32 values are unsigned.
-- i64s below 2^53 are numbers. Other i64s hold {low word, high word}.
-- Keep that representation canonical even when a large result becomes small.
do
    local floor, abs, huge, frexp, ldexp = math.floor, math.abs, math.huge, math.frexp, math.ldexp
    -- Some Lua sandboxes omit the exponent helpers. Here frexp only
    -- sees positive finite numbers, and ldexp's exponents fit binary64.
    if not frexp then
        frexp = function(x)
            local lo, hi = -1074, 1024
            while lo + 1 < hi do
                local mid = floor((lo + hi) / 2)
                if x < 2 ^ mid then hi = mid else lo = mid end
            end
            return x / (2 ^ lo) * 0.5, hi
        end
    end
    if not ldexp then ldexp = function(x, exponent) return x * 2 ^ exponent end end
    local type = type
    local W, SIGN, EXACT = 4294967296, 2147483648, 9007199254740992
    -- The pair representing a wide integer is immutable. Consecutive
    -- operations often recreate it while searching a memory buffer.
    -- A collision replaces only this reference. Other slots and seats
    -- keep their original value until they are done with it.
    local wide = {}
    local function i64(lo, hi)
        if hi < 2097152 then return hi * W + lo end
        -- The sum stays exact in binary64. A prime table size lets the high
        -- bits affect the slot, including words differing by a power of two.
        local key = (lo * 17 + hi * 91) % 16381
        local value = wide[key]
        if value and value[1] == lo and value[2] == hi then return value end
        value = {lo, hi}
        wide[key] = value
        return value
    end
    local function low(v)
        if type(v) == "number" then return v % W end
        return v[1]
    end
    local function high(v)
        if type(v) == "number" then return floor(v / W) end
        return v[2]
    end
    local function words(v)
        if type(v) == "number" then
            if v < W then return v, 0 end
            return v % W, floor(v / W)
        end
        return v[1], v[2]
    end
    N.i64, N.lo, N.hi, N.words = i64, low, high, words
    local function signed(x)
        if x >= SIGN then return x - W end
        return x
    end
    local function trunc(x)
        if x < 0 then return -floor(-x) end
        return floor(x)
    end
    local function neg64(x)
        local l, h = words(x)
        if l == 0 then return i64(0, (-h) % W) end
        return i64(W - l, W - 1 - h)
    end

    function N.i32_eqz(a) return a == 0 and 1 or 0 end
    function N.i32_eq(a, b) return a == b and 1 or 0 end
    function N.i32_ne(a, b) return a ~= b and 1 or 0 end
    function N.i32_lt_u(a, b) return a < b and 1 or 0 end
    function N.i32_le_u(a, b) return a <= b and 1 or 0 end
    function N.i32_gt_u(a, b) return a > b and 1 or 0 end
    function N.i32_ge_u(a, b) return a >= b and 1 or 0 end
    function N.i32_lt_s(a, b) return signed(a) < signed(b) and 1 or 0 end
    function N.i32_le_s(a, b) return signed(a) <= signed(b) and 1 or 0 end
    function N.i32_gt_s(a, b) return signed(a) > signed(b) and 1 or 0 end
    function N.i32_ge_s(a, b) return signed(a) >= signed(b) and 1 or 0 end
    local function eq64(a, b)
        if a == b then return true end
        return type(a) == "table" and type(b) == "table" and a[1] == b[1] and a[2] == b[2]
    end
    local function lt64(a, b, sign)
        if type(a) == "number" and type(b) == "number" then return a < b end
        local al, ah = words(a)
        local bl, bh = words(b)
        if ah == bh then return al < bl end
        if sign then return signed(ah) < signed(bh) end
        return ah < bh
    end
    N.i64_eqz = N.i32_eqz
    function N.i64_eq(a, b) return eq64(a, b) and 1 or 0 end
    function N.i64_ne(a, b) return eq64(a, b) and 0 or 1 end
    function N.i64_lt_u(a, b) return lt64(a, b) and 1 or 0 end
    function N.i64_le_u(a, b) return lt64(b, a) and 0 or 1 end
    function N.i64_gt_u(a, b) return lt64(b, a) and 1 or 0 end
    function N.i64_ge_u(a, b) return lt64(a, b) and 0 or 1 end
    function N.i64_lt_s(a, b) return lt64(a, b, true) and 1 or 0 end
    function N.i64_le_s(a, b) return lt64(b, a, true) and 0 or 1 end
    function N.i64_gt_s(a, b) return lt64(b, a, true) and 1 or 0 end
    function N.i64_ge_s(a, b) return lt64(a, b, true) and 0 or 1 end

    function N.i32_add(a, b) return (a + b) % W end
    function N.i32_sub(a, b) return (a - b) % W end
    -- Each partial product has at most 48 bits. Ignore the contribution
    -- of the high halfwords multiplied together, which starts at bit 32.
    local function mul32(a, b)
        local p = a * b
        if p < EXACT then return p % W end
        return ((a % 65536) * b + (a - a % 65536) * (b % 65536)) % W
    end
    N.i32_mul = mul32
    function N.i32_div_u(a, b)
        if b == 0 then error("integer divide by zero") end
        return floor(a / b)
    end
    function N.i32_div_s(a, b)
        if b == 0 then error("integer divide by zero") end
        if a == SIGN and b == W - 1 then error("integer overflow") end
        return trunc(signed(a) / signed(b)) % W
    end
    function N.i32_rem_u(a, b)
        if b == 0 then error("integer divide by zero") end
        return a % b
    end
    function N.i32_rem_s(a, b)
        if b == 0 then error("integer divide by zero") end
        local x, y = signed(a), signed(b)
        return (x - trunc(x / y) * y) % W
    end
    function N.i64_add(a, b)
        if type(a) == "number" and type(b) == "number" and a + b < EXACT then return a + b end
        local al, ah = words(a)
        local bl, bh = words(b)
        local l = al + bl
        if l >= W then l, ah = l - W, ah + 1 end
        return i64(l, (ah + bh) % W)
    end
    function N.i64_sub(a, b)
        if type(a) == "number" and type(b) == "number" and a >= b then return a - b end
        local al, ah = words(a)
        local bl, bh = words(b)
        local l = al - bl
        if l < 0 then l, ah = l + W, ah - 1 end
        return i64(l, (ah - bh) % W)
    end
    function N.i64_mul(a, b)
        if type(a) == "number" and type(b) == "number" and a * b < EXACT then return a * b end
        local al, ah = words(a)
        local bl, bh = words(b)
        local x, y = al % 65536, bl % 65536
        local u, v = floor(al / 65536), floor(bl / 65536)
        local p = x * y + (x * v + y * u) * 65536
        return i64(p % W, (u * v + floor(p / W) + mul32(al, bh) + mul32(bl, ah)) % W)
    end

    -- AND on four byte pairs. The operands supply both the sum and the
    -- carry, hence OR and XOR.
    local band, masks, powers, ones, zeros = {[0] = 0}, {}, {}, {[0] = 0}, {[0] = 8}
    for n = 0, 32 do powers[n], masks[2 ^ n - 1] = 2 ^ n, 2 ^ n end
    for n = 1, 255 do
        ones[n] = ones[floor(n / 2)] + n % 2
        zeros[n] = n % 2 == 0 and 1 + zeros[n / 2] or 0
    end
    for x = 0, 255 do
        for y = 0, 255 do
            band[x * 256 + y] = 2 * band[floor(x / 2) * 256 + floor(y / 2)] + x % 2 * (y % 2)
        end
    end
    -- Word-at-a-time searches repeatedly mask the quote byte (0x22)
    -- and the high bit (0x80) in all four bytes. Two 16-bit lookups
    -- avoid splitting the word four times for these common masks.
    local quote, highMask = {}, {}
    for x = 0, 65535 do
        local lo = x % 256
        local hi = (x - lo) / 256
        quote[x] = band[lo * 256 + 34] + band[hi * 256 + 34] * 256
        highMask[x] = band[lo * 256 + 128] + band[hi * 256 + 128] * 256
    end
    local function and32(x, y)
        if y == 0 or x == 0 then return 0 end
        if y == 572662306 then
            local lo = x % 65536
            return quote[lo] + quote[(x-lo)/65536]*65536
        elseif y == 2155905152 then
            local lo = x % 65536
            return highMask[lo] + highMask[(x-lo)/65536]*65536
        end
        if masks[y] then return x % masks[y] end
        if masks[x] then return y % masks[x] end
        local a, b = x % 256, y % 256
        local out = band[a * 256 + b]
        x, y = (x - a) / 256, (y - b) / 256
        a, b = x % 256, y % 256
        out = out + band[a * 256 + b] * 256
        x, y = (x - a) / 256, (y - b) / 256
        a, b = x % 256, y % 256
        return out + band[a * 256 + b] * 65536 + band[(x - a) + (y - b) / 256] * 16777216
    end
    local function or32(a, b) return a + b - and32(a, b) end
    local function xor32(a, b) return a + b - 2 * and32(a, b) end
    N.i32_and, N.i32_or, N.i32_xor = and32, or32, xor32
    local function logic64(op, a, b)
        local al, ah = words(a)
        local bl, bh = words(b)
        if ah == 0 and bh == 0 then return op(al, bl) end
        return i64(op(al, bl), op(ah, bh))
    end
    function N.i64_and(a, b) return logic64(and32, a, b) end
    function N.i64_or(a, b) return logic64(or32, a, b) end
    function N.i64_xor(a, b) return logic64(xor32, a, b) end
    local function clz(a)
        if a == 0 then return 32 end
        local _, e = frexp(a)
        return 32 - e
    end
    local function ctz(a)
        if a % 256 ~= 0 then return zeros[a % 256] end
        if a % 65536 ~= 0 then return 8 + zeros[floor(a / 256) % 256] end
        if a % 16777216 ~= 0 then return 16 + zeros[floor(a / 65536) % 256] end
        return 24 + zeros[floor(a / 16777216)]
    end
    local function popcnt(a)
        return ones[a % 256] + ones[floor(a / 256) % 256]
            + ones[floor(a / 65536) % 256] + ones[floor(a / 16777216)]
    end
    N.i32_clz, N.i32_ctz, N.i32_popcnt = clz, ctz, popcnt
    function N.i64_clz(a)
        local l, h = words(a)
        if h == 0 then return 32 + clz(l) end
        return clz(h)
    end
    function N.i64_ctz(a)
        local l, h = words(a)
        if l == 0 then return 32 + ctz(h) end
        return ctz(l)
    end
    function N.i64_popcnt(a)
        local l, h = words(a)
        return popcnt(l) + popcnt(h)
    end

    function N.i32_shl(a, b) return a * powers[b % 32] % W end
    function N.i32_shr_u(a, b) return floor(a / powers[b % 32]) end
    function N.i32_shr_s(a, b) return floor(signed(a) / powers[b % 32]) % W end
    function N.i32_rotl(a, b)
        local n = b % 32
        return a * powers[n] % W + floor(a / powers[32 - n])
    end
    function N.i32_rotr(a, b)
        local n = b % 32
        return floor(a / powers[n]) + a * powers[32 - n] % W
    end
    local function left(l, h, n)
        if n >= 32 then return 0, l * powers[n - 32] % W end
        return l * powers[n] % W, h * powers[n] % W + floor(l / powers[32 - n])
    end
    function N.i64_shl(a, b)
        local l, h = words(a)
        return i64(left(l, h, low(b) % 64))
    end
    local function right(a, n, sign)
        local l, h = words(a)
        local top = sign and signed(h) or h
        if n >= 32 then return i64(floor(top / powers[n - 32]) % W, top < 0 and W - 1 or 0) end
        return i64(floor(l / powers[n]) + h * powers[32 - n] % W, floor(top / powers[n]) % W)
    end
    function N.i64_shr_u(a, b) return right(a, low(b) % 64, false) end
    function N.i64_shr_s(a, b) return right(a, low(b) % 64, true) end
    local function rotate(a, n)
        local l, h = words(a)
        if n >= 32 then l, h, n = h, l, n - 32 end
        local p, q = powers[n], powers[32 - n]
        return i64(l * p % W + floor(h / q), h * p % W + floor(l / q))
    end
    function N.i64_rotl(a, b) return rotate(a, low(b) % 64) end
    function N.i64_rotr(a, b) return rotate(a, (-low(b)) % 64) end

    N.i32_wrap_i64 = low
    function N.i64_extend_i32_u(x) return x end
    function N.i64_extend_i32_s(x)
        if x >= SIGN then return i64(x, W - 1) end
        return x
    end
    local function extend(x, range)
        x = x % range
        if x >= range / 2 then return x + (W - range) end
        return x
    end
    function N.i32_extend8_s(x) return extend(x, 256) end
    function N.i32_extend16_s(x) return extend(x, 65536) end
    function N.i64_extend8_s(x) return N.i64_extend_i32_s(extend(low(x), 256)) end
    function N.i64_extend16_s(x) return N.i64_extend_i32_s(extend(low(x), 65536)) end
    function N.i64_extend32_s(x) return N.i64_extend_i32_s(low(x)) end
    -- Divide a pair of words by short divisors one word at a time.
    -- For a larger divisor the quotient fits in 43 bits and we can
    -- subtract shifted pairs without ever rounding an intermediate.
    local function divide(a, b)
        if b == 0 then error("integer divide by zero") end
        if type(a) == "number" then
            if type(b) == "table" then return 0, a end
            return floor(a / b), a % b
        end
        local l, h = a[1], a[2]
        if type(b) == "number" and b <= 2 ^ 37 then
            if b <= 2097152 then
                local rest = (h % b) * W + l
                return i64(floor(rest / b), floor(h / b)), rest % b
            end
            -- Split the low word into two 16-bit digits so the running
            -- remainder still fits in an exact double after each shift.
            local m = (h % b) * 65536 + floor(l / 65536)
            local rest = (m % b) * 65536 + l % 65536
            return floor(h / b) * W + floor(m / b) * 65536 + floor(rest / b), rest % b
        end
        local dl, dh = words(b)
        local shift = N.i64_clz(b) - clz(h)
        if shift < 0 then return 0, a end
        dl, dh = left(dl, dh, shift)
        local q = 0
        for _ = shift, 0, -1 do
            q = q * 2
            if h > dh or (h == dh and l >= dl) then
                q, h, l = q + 1, h - dh, l - dl
                if l < 0 then l, h = l + W, h - 1 end
            end
            dl, dh = floor(dl / 2) + dh % 2 * SIGN, floor(dh / 2)
        end
        return q, i64(l, h)
    end
    function N.i64_div_u(a, b) return (divide(a, b)) end
    function N.i64_rem_u(a, b)
        local _, r = divide(a, b)
        return r
    end
    function N.i64_div_s(a, b)
        local x, y = high(a) >= SIGN, high(b) >= SIGN
        local q = divide(x and neg64(a) or a, y and neg64(b) or b)
        if x ~= y then return neg64(q) end
        if high(q) >= SIGN then error("integer overflow") end
        return q
    end
    function N.i64_rem_s(a, b)
        local x = high(a) >= SIGN
        local _, r = divide(x and neg64(a) or a, high(b) >= SIGN and neg64(b) or b)
        return x and neg64(r) or r
    end

    -- Round to binary32 by adding an exact power of two whose double
    -- spacing matches the required float spacing, then removing it.
    -- The addition rounds halfway cases to even. Subnormals have one
    -- fixed spacing. Treat zeros separately to retain their sign.
    local FLOAT_LIMIT, MIN_BIAS = 2 ^ 128, 2 ^ -97
    local function f32(x)
        if x == 0 or x ~= x then return x end
        local a = abs(x)
        if a >= FLOAT_LIMIT then return x < 0 and -huge or huge end
        local _, e = frexp(a)
        local bias = e > -126 and ldexp(1, e + 28) or MIN_BIAS
        local rounded = (a + bias) - bias
        if rounded >= FLOAT_LIMIT then rounded = huge end
        return x < 0 and -rounded or rounded
    end
    N.f32, N.f32_demote_f64 = f32, f32
    function N.f64_promote_f32(x) return x end
    local function negative(x)
        return x < 0 or (x == 0 and 1 / x < 0)
    end
    local function nearest(x)
        local a = abs(x)
        if a >= 4503599627370496 or x == 0 or x ~= x then return x end
        local n = (a + 4503599627370496) - 4503599627370496
        return x < 0 and -n or n
    end
    local function minimum(a, b)
        if a ~= a or a < b or (a == 0 and b == 0 and negative(a)) then return a end
        return b
    end
    local function maximum(a, b)
        if a ~= a or a > b or (a == 0 and b == 0 and not negative(a)) then return a end
        return b
    end
    local function copySign(a, b)
        -- Lua cannot inspect a NaN's sign. Match the positive canonical
        -- NaN used below if a NaN supplies the sign.
        return negative(b) and -abs(a) or abs(a)
    end
    local function negate(x) return -x end
    for _, fmt in ipairs({"f32_", "f64_"}) do
        N[fmt .. "eq"], N[fmt .. "ne"] = N.i32_eq, N.i32_ne
        N[fmt .. "lt"], N[fmt .. "gt"] = N.i32_lt_u, N.i32_gt_u
        N[fmt .. "le"], N[fmt .. "ge"] = N.i32_le_u, N.i32_ge_u
        N[fmt .. "abs"], N[fmt .. "neg"] = abs, negate
        N[fmt .. "ceil"], N[fmt .. "floor"] = math.ceil, floor
        N[fmt .. "trunc"], N[fmt .. "nearest"] = trunc, nearest
        N[fmt .. "min"], N[fmt .. "max"], N[fmt .. "copysign"] = minimum, maximum, copySign
    end
    function N.f32_add(a, b) return f32(a + b) end
    function N.f32_sub(a, b) return f32(a - b) end
    function N.f32_mul(a, b) return f32(a * b) end
    function N.f32_div(a, b) return f32(a / b) end
    function N.f32_sqrt(a) return f32(math.sqrt(a)) end
    function N.f64_add(a, b) return a + b end
    function N.f64_sub(a, b) return a - b end
    function N.f64_mul(a, b) return a * b end
    function N.f64_div(a, b) return a / b end
    N.f64_sqrt = math.sqrt

    -- Ordinary Lua numbers cannot expose a NaN payload. Return a quiet
    -- canonical NaN when an arithmetic NaN is observed as an integer.
    local M23, M20, M52, TINY = 8388608, 1048576, 4503599627370496, 2 ^ -1074
    function N.i32_reinterpret_f32(x)
        if x ~= x then return 2143289344 end
        local sign = negative(x) and SIGN or 0
        local a = abs(x)
        if a >= FLOAT_LIMIT then return sign + 255 * M23 end
        if a < 2 ^ -126 then return sign + ((a * 2 ^ 149 + M52) - M52) end
        local fraction, exponent = frexp(a)
        -- Rounding the significand to 2^24 carries into the next exponent.
        local mantissa = (fraction * 16777216 + M52) - M52
        return sign + (exponent + 125) * M23 + mantissa
    end
    function N.f32_reinterpret_i32(x)
        local e, m = floor(x / M23) % 256, x % M23
        local v
        if e == 255 then v = m == 0 and huge or 0 / 0
        elseif e == 0 then v = m * 2 ^ -149
        else v = ldexp(m + M23, e - 150) end
        return x >= SIGN and -v or v
    end
    function N.i64_reinterpret_f64(x)
        if x ~= x then return {0, 2146959360} end
        local sign = negative(x) and SIGN or 0
        local a = abs(x)
        if a == huge then return {0, sign + 2047 * M20} end
        local bits
        if a < 2 ^ -1022 then
            bits = a / TINY
        else
            local fraction, exponent = frexp(a)
            sign = sign + (exponent + 1021) * M20
            bits = fraction * EXACT
        end
        return i64(bits % W, sign + floor(bits / W))
    end
    function N.f64_reinterpret_i64(x)
        local l, h = words(x)
        local e, m = floor(h / M20) % 2048, (h % M20) * W + l
        local v
        if e == 2047 then v = m == 0 and huge or 0 / 0
        elseif e == 0 then v = m * TINY
        else v = ldexp(m + M52, e - 1075) end
        return h >= SIGN and -v or v
    end

    -- Keep a sticky bit when the integer would need more than 53 bits.
    -- Going through the nearest double first can create a false midpoint
    -- for single precision, e.g. at 2^63 + 2^39 + 1.
    local function toFloat(a)
        if type(a) == "number" then return f32(a) end
        local l, h = a[1], a[2]
        local sticky = l % 65536 ~= 0 and 32768 or 0
        return f32(h * W + floor(l / 65536) * 65536 + sticky)
    end
    local function toDouble(a)
        if type(a) == "number" then return a end
        return a[2] * W + a[1]
    end
    N.f32_convert_i32_u, N.f64_convert_i32_s = f32, signed
    function N.f32_convert_i32_s(a) return f32(signed(a)) end
    function N.f64_convert_i32_u(a) return a end
    N.f32_convert_i64_u, N.f64_convert_i64_u = toFloat, toDouble
    function N.f32_convert_i64_s(a)
        if high(a) >= SIGN then return -toFloat(neg64(a)) end
        return toFloat(a)
    end
    function N.f64_convert_i64_s(a)
        if high(a) >= SIGN then return -toDouble(neg64(a)) end
        return toDouble(a)
    end

    local function converter(wide, sign, sat)
        local range = wide and 2 ^ 64 or W
        local limit = sign and range / 2 or range
        local lower = sign and -limit or 0
        local least = sign and (wide and {0, SIGN} or SIGN) or 0
        local most = wide and {W - 1, sign and SIGN - 1 or W - 1} or limit - 1
        return function(x)
            if x ~= x then
                if sat then return 0 end
                error("invalid conversion to integer")
            end
            local n = trunc(x)
            if n < lower or n >= limit then
                if sat then return n < lower and least or most end
                error("integer overflow")
            end
            if not wide then return n % W end
            local magnitude = abs(n)
            if magnitude >= EXACT then magnitude = i64(magnitude % W, floor(magnitude / W)) end
            return n < 0 and neg64(magnitude) or magnitude
        end
    end
    for _, dest in ipairs({"i32_", "i64_"}) do
        for _, op in ipairs({"trunc_", "trunc_sat_"}) do
            for _, side in ipairs({"_u", "_s"}) do
                local convert = converter(dest == "i64_", side == "_s", op == "trunc_sat_")
                N[dest .. op .. "f32" .. side], N[dest .. op .. "f64" .. side] = convert, convert
            end
        end
    end
end
