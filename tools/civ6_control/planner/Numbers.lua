-- Numbers for the Workshop's generated WebAssembly code, in ordinary Lua 5.1.
-- An i32 is an unsigned number. An i64 is two of them, low word first, as two
-- arguments or two results. A float is a Lua number. What is short enough
-- stands in the generated code itself. These are the rest.
do
    local floor, abs, huge, sqrt = math.floor, math.abs, math.huge, math.sqrt
    for n = 0, 64 do P[n] = 2 ^ n end
    for n = 0, 3 do W[n] = 256 ^ n end

    -- O[a * 256 + b] is a AND b for two bytes. The other bit operations follow:
    -- a OR b is a + b less that, a XOR b is a + b less twice that. Only the
    -- zero pair lies outside of the table's array part.
    -- Start with x=0. Setting the next bit of x copies the lower rows
    -- and adds that bit only in columns where y has it too.
    for y = 0, 255 do O[y] = 0 end
    for n = 0, 7 do
        local bit = 2 ^ n
        local row = bit * 256
        for start = 0, row - 1, 2 * bit do
            for i = start, start + bit - 1 do
                O[row + i] = O[i]
                O[row + i + bit] = O[i + bit] + bit
            end
        end
    end
    -- The two halves of an i64 arrive separately. Many upper words are
    -- zero, equal, or all ones after sign extension. Handle those before
    -- splitting a full word into four pairs of bytes.
    -- O[256*xByte + yByte] gives one byte of AND. For the full word,
    -- form 256*x + y from successively longer low portions of x and y.
    -- Subtracting consecutive sums cancels both lower portions, including
    -- any carry. Even the last sum is below 2^41, exact in a Lua number.
    -- For AND and OR, compute the shared bits a half word at a time.
    -- If either input fits in 16 bits the high bytes have no bits in
    -- common. Keep the lookup table in a register for repeated reads.
    function N.band(x, y)
        if x == 0 or y == 0 then return 0 end
        if x == y then return x end
        if x < 256 then return O[x * 256 + y % 256] end
        if y < 256 then return O[x % 256 * 256 + y] end
        local bytes = O
        local z = x * 256
        local a = z % 65536 + y % 256
        local b = z % 16777216 + y % 65536
        local low = bytes[a] + bytes[(b - a) / 256] * 256
        if x < 65536 or y < 65536 then return low end
        local c = z % 4294967296 + y % 16777216
        return low
            + bytes[(c - b) / 65536] * 65536
            + bytes[(z + y - c) / 16777216] * 16777216
    end
    -- (x OR y) AND 0x80808080. Only the top bit of each byte is
    -- needed. Keep the full numeric result even outside a branch.
    function N.byte_high_bits(x, y)
        local r = 0
        if x >= 2147483648 or y >= 2147483648 then r = 2147483648 end
        if x % 16777216 >= 8388608 or y % 16777216 >= 8388608 then r = r + 8388608 end
        if x % 65536 >= 32768 or y % 65536 >= 32768 then r = r + 32768 end
        if x % 256 >= 128 or y % 256 >= 128 then r = r + 128 end
        return r
    end
    -- ~x AND (x - 0x0101010101010101) AND 0x8080808080808080.
    -- A byte's bit is set exactly when subtracting the low bytes up to
    -- and including that byte needs a borrow. This includes a 1 which
    -- becomes 255 because a lower byte already borrowed from it.
    function N.zero_byte_mask(l, h)
        local lo, hi, borrow = 0, 0, 0
        if l < 16843009 then lo = 2147483648; borrow = 1 end
        if l % 16777216 < 65793 then lo = lo + 8388608 end
        if l % 65536 < 257 then lo = lo + 32768 end
        if l % 256 == 0 then lo = lo + 128 end
        if h < 16843009 + borrow then hi = 2147483648 end
        if h % 16777216 < 65793 + borrow then hi = hi + 8388608 end
        if h % 65536 < 257 + borrow then hi = hi + 32768 end
        if h % 256 <= borrow then hi = hi + 128 end
        return lo, hi
    end
    -- One word of zero_byte_mask after an XOR. A byte of a XOR b
    -- borrows on subtracting one if the two bytes agree. With an
    -- incoming borrow they can also differ in bit zero.
    -- Compare whole bytes in place, removing that bit only when needed.
    function N.match_word(a, b, lower)
        if not (a and b) then error("planner memory out of bounds") end
        if a == b then return 2155905152 end
        local x, y = a % 256, b % 256
        local mask = 0
        if x == y or lower >= 2147483648 and x - x % 2 == y - y % 2 then mask = 128 end
        local s, t = a % 65536, b % 65536
        x, y = s - x, t - y
        if x == y or mask >= 128 and x - x % 512 == y - y % 512 then mask = mask + 32768 end
        local u, v = a % 16777216, b % 16777216
        x, y = u - s, v - t
        if x == y or mask >= 32768 and x - x % 131072 == y - y % 131072 then mask = mask + 8388608 end
        x, y = a - u, b - v
        if x == y or mask >= 8388608 and x - x % 33554432 == y - y % 33554432 then
            mask = mask + 2147483648
        end
        return mask
    end
    function N.bor(x, y)
        if y == 0 then return x end
        if x == 0 then return y end
        if y < 256 then return x + y - O[x % 256 * 256 + y] end
        if x < 256 then return x + y - O[x * 256 + y % 256] end
        local bytes = O
        local z = x * 256
        local a = z % 65536 + y % 256
        local b = z % 16777216 + y % 65536
        local low = bytes[a] + bytes[(b - a) / 256] * 256
        if x < 65536 or y < 65536 then return x + y - low end
        local c = z % 4294967296 + y % 16777216
        return x + y - (low
            + bytes[(c - b) / 65536] * 65536
            + bytes[(z + y - c) / 16777216] * 16777216)
    end
    -- Only the zero test of (a XOR b) OR (c XOR d). Evaluate both
    -- pairs even if the first differs. An out-of-bounds load gives nil.
    function N.diff(a, b, c, d)
        if not (a and b and c and d) then error("planner memory out of bounds") end
        return a == b and c == d and 0 or 1
    end
    function N.bxor(x, y)
        if x == 0 then return y end
        if y == 0 then return x end
        if x == y then return 0 end
        if x < 256 then return x + y - 2 * O[x * 256 + y % 256] end
        if y < 256 then return x + y - 2 * O[x % 256 * 256 + y] end
        if y == 4294967295 then return 4294967295 - x end
        if x == 4294967295 then return 4294967295 - y end
        local bytes = O
        local z = x * 256
        local a = z % 65536 + y % 256
        local b = z % 16777216 + y % 65536
        local c = z % 4294967296 + y % 16777216
        return x + y - (bytes[a] + bytes[(b - a) / 256] * 256
            + bytes[(c - b) / 65536] * 65536
            + bytes[(z + y - c) / 16777216] * 16777216) * 2
    end

    -- Lookup indices often take just a few bits of a pair of XORed
    -- words. For a byte mask only the low bytes can affect the result.
    -- O gives byte AND, so a + b - 2 * (a AND b) is their byte XOR.
    function N.masked_xor(mask, x, y)
        if mask < 256 then
            local a, b = x % 256, y % 256
            return O[mask * 256 + a + b - 2 * O[a * 256 + b]]
        end
        return N.band(mask, N.bxor(x, y))
    end

    -- 32-bit integers

    local function signed(x) if x >= 2147483648 then return x - 4294967296 end return x end
    local function mul(a, b)
        local p = a * b
        if p < 9007199254740992 then return p % 4294967296 end
        local l = a % 65536
        return (l * b + (a - l) * (b % 65536)) % 4294967296
    end
    N.mul = mul
    function N.shr_s(a, b)
        a = signed(a)
        local k = P[b % 32]
        return (a - a % k) / k % 4294967296
    end
    function N.rotl(a, b)
        b = b % 32
        local q = P[32 - b]
        local l = a % q
        return l * P[b] + (a - l) / q
    end
    function N.rotr(a, b) return N.rotl(a, 32 - b % 32) end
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
        if a == 2147483648 and b == 4294967296 - 1 then error("integer overflow") end
        a, b = signed(a), signed(b)
        local x, y = abs(a), abs(b)
        local q = (x - x % y) / y
        if (a < 0) ~= (b < 0) then q = -q end
        return q % 4294967296
    end
    function N.rem_s(a, b)
        nonzero(b)
        a = signed(a)
        local r = abs(a) % abs(signed(b))
        return (a < 0 and -r or r) % 4294967296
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
        if a >= 2147483648 then return n end
        return a == 0 and 32 or n + 1
    end
    local function ctz(a)
        local b0 = a % 256
        if b0 ~= 0 then return zeros[b0] end
        local b1 = a % 65536
        if b1 ~= 0 then return 8 + zeros[b1 / 256] end
        local b2 = a % 16777216
        if b2 ~= 0 then return 16 + zeros[b2 / 65536] end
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
        -- The planner often multiplies a byte by a full-width constant.
        -- Below 2^21 both word products fit, even after adding the carry:
        -- al*bh + floor(al*bl/2^32) is at most al*2^32, below 2^53.
        if ah == 0 and al < 2097152 then
            local p = al * bl
            local l = p % 4294967296
            return l, (al * bh + (p - l) / 4294967296) % 4294967296
        end
        -- Both words of the other factor can be small even for a
        -- full-width multiplicand. If bl+bh <= 2^21, the low product
        -- fits, and the high sum including the carry is bounded by
        -- (2^32-1)*(bl+bh) + bl <= 2^53. All integers are exact.
        if bl + bh <= 2097152 then
            local p = al * bl
            local l = p % 4294967296
            return l, (al * bh + ah * bl + (p - l) / 4294967296) % 4294967296
        end
        -- Split the low words into 16-bit halves. The lower three
        -- terms of their product fit exactly in p (less than 2^49).
        local x, y = al % 65536, bl % 65536
        local u, v = al - x, bl - y
        local p = x * bl + u * y
        local l = p % 4294967296
        -- u*v and the carry p-l are multiples of 2^32. Their sum is
        -- exact even at full width. For each cross product we only need
        -- the low word, so reuse the same split and reduce h once.
        local h = (u * v + (p - l)) / 4294967296
        if ah == 0 and bh == 0 then return l, h end
        return l, (h + ah * y + (ah % 65536) * v + bh * x + (bh % 65536) * u) % 4294967296
    end
    N.mul64 = mul64

    -- A roster usually fits in a byte. Share the first 256 products
    -- across seats and keep the low byte of the XOR for any byte mask.
    do
        local low, high, folded = {}, {}, {}
        for id = 0, 255 do
            local l, h = mul64(id, 0, 2135587861, 2654435769)
            low[id], high[id], folded[id] = l, h, N.masked_xor(255, l, h)
        end
        function N.roster_slot(id, mask)
            if id < 256 and mask < 256 then
                return low[id], high[id], O[mask * 256 + folded[id]]
            end
            local l, h = mul64(id, 0, 2135587861, 2654435769)
            return l, h, N.masked_xor(mask, l, h)
        end
    end

    function N.shl64(l, h, n)
        n = n % 64
        if n >= 32 then return 0, l * P[n - 32] % 4294967296 end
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
            return (top - top % q) / q % 4294967296, h >= 2147483648 and 4294967296 - 1 or 0
        end
        local q = P[n]
        local low = top % q
        return (l - l % q) / q + low * P[32 - n], (top - low) / q % 4294967296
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
        if l == 0 then return 0, (4294967296 - h) % 4294967296 end
        return 4294967296 - l, 4294967296 - 1 - h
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
        local q = floor((ah * 4294967296 + al) / (bh * 4294967296 + bl)) - 1
        if q < 0 then q = 0 end
        local pl, ph = mul64(q, 0, bl, bh)
        local l, h = al - pl, ah - ph
        if l < 0 then l, h = l + 4294967296, h - 1 end
        while h > bh or (h == bh and l >= bl) do
            q, l, h = q + 1, l - bl, h - bh
            if l < 0 then l, h = l + 4294967296, h - 1 end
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
        local flip = (ah >= 2147483648) ~= (bh >= 2147483648)
        if ah >= 2147483648 then al, ah = neg64(al, ah) end
        if bh >= 2147483648 then bl, bh = neg64(bl, bh) end
        local l, h = divide(al, ah, bl, bh)
        if flip then return neg64(l, h) end
        if h >= 2147483648 then error("integer overflow") end
        return l, h
    end
    function N.rem_s64(al, ah, bl, bh)
        local minus = ah >= 2147483648
        if minus then al, ah = neg64(al, ah) end
        if bh >= 2147483648 then bl, bh = neg64(bl, bh) end
        local _, _, l, h = divide(al, ah, bl, bh)
        if minus then return neg64(l, h) end
        return l, h
    end

    -- Floats. Lua shows neither a NaN's payload nor its sign, so every NaN
    -- leaves here as the positive quiet one.
    -- The game's Lua finds a NaN less than, equal to and greater than any
    -- number, itself included. So `x ~= x or x < x` tells one in either Lua.

    local function minus(x)
        if x < x then return false end
        return x < 0 or (x == 0 and 1 / x < 0)
    end
    N.f64_abs, N.f64_floor, N.f64_sqrt = abs, floor, sqrt
    -- The game's math.ceil loses the sign of a zero.
    function N.f64_ceil(x) return -floor(-x) end
    function N.f64_trunc(x) if x < 0 then return -floor(-x) end return floor(x) end
    function N.f64_nearest(x)
        local a = abs(x)
        if x == 0 or x ~= x or a >= 4503599627370496 then return x end
        a = (a + 4503599627370496) - 4503599627370496
        return x < 0 and -a or a
    end
    function N.f64_min(a, b)
        if b ~= b or b < b then return b end
        if a ~= a or a < b or (a == 0 and b == 0 and minus(a)) then return a end
        return b
    end
    function N.f64_max(a, b)
        if b ~= b or b < b then return b end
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
    local LIMIT = 2 ^ 128
    local function f32(x)
        -- Combat forecasts mostly use small multiples of 1/256. Here
        -- x*256 is an integer of magnitude at most 2^24, so x is already
        -- exact at single precision. Returning x also preserves -0.
        if x % 0.00390625 == 0 and x >= -65536 and x <= 65536 then return x end
        -- Within the ordinary range Veltkamp's splitting gives a nearest
        -- single without a call: 2^29+1 leaves 24 of the 53 bits. Only
        -- halfway between two it may take the odd one. Then the point as far
        -- on the other side of x is a single as well, and x goes on below.
        if x > 1e-37 and x < 1e38 or x < -1e-37 and x > -1e38 then
            local c = x * 536870913
            local near = c - (c - x)
            if near == x then return x end
            local other = x + (x - near)
            c = other * 536870913
            if c - (c - other) ~= other then return near end
        end
        if x ~= x then return x end
        local a = abs(x)
        if a >= LIMIT then return x < 0 and -huge or huge end
        -- Adding and taking off a power of two rounds at the wanted bit.
        local _, e = frexp(a)
        local bias = 2 ^ ((e > -126 and e or -125) + 28)
        a = (a + bias) - bias
        if a >= LIMIT then a = huge end
        return x < 0 and -a or a
    end
    N.f32 = f32
    function N.bits32(x)
        if x ~= x or x < x then return 2143289344 end
        local sign, a = minus(x) and 2147483648 or 0, abs(x)
        if a >= LIMIT then return sign + 2139095040 end
        if a < 2 ^ -126 then return sign + a * 2 ^ 149 end
        local fraction, e = frexp(a)
        return sign + (e + 125) * 8388608 + fraction * 16777216
    end
    -- By sign and exponent, for every ordinary single.
    local singles = {}
    for e = 1, 510 do
        singles[e] = e % 256 < 255 and e ~= 256 and (e < 256 and 2 ^ (e - 150) or -2 ^ (e - 406))
    end
    function N.f32_bits(x)
        if x == 0 then return 0 end
        local m = x % 8388608
        local s = singles[(x - m) / 8388608]
        if s then return (m + 8388608) * s end
        local v
        if x % 2147483648 < 8388608 then v = m * 2 ^ -149
        else v = m == 0 and huge or 0 / 0 end
        if x >= 2147483648 then return -v end
        return v
    end
    -- By sign and exponent, for every ordinary number.
    local scale = {}
    for e = 1, 2046 do scale[e], scale[e + 2048] = 2 ^ (e - 1075), -2 ^ (e - 1075) end
    -- In three late-game seats 3.6 million reads and 1.9 million writes
    -- were integers from 1 through 256. Each has a zero low word.
    -- These high words and both infinities all end in 13 zero bits.
    -- Civ VI is slow to look up keys with so many low bits in common,
    -- even zero. Divide by 2^13 here and in the generated field reads.
    -- The division is exact. A fractional key stays distinct from a hit.
    -- Only the decoder caches positive zero. The encoder needs its sign.
    local by_high, high_of = {[0]=0}, {}
    N.by_high = by_high
    function N.f64(l, h)
        if l == 0 then
            if h == 0 then return 0 end
            local value = h and by_high[h / 8192]
            if value then return value end
        end
        if not (l and h) then error("planner memory out of bounds") end
        local m = h % 1048576
        local s = scale[(h - m) / 1048576]
        if s then return (4503599627370496 + m * 4294967296 + l) * s end
        local v
        if h % 2147483648 < 1048576 then v = (m * 4294967296 + l) * 2 ^ -1074
        else v = m == 0 and l == 0 and huge or 0 / 0 end
        if h >= 2147483648 then return -v end
        return v
    end
    function N.bits64(x)
        if x == 0 then
            if x < 0 then return 0, 2146959360 end -- a NaN in the game's Lua
            return 0, 1 / x < 0 and 2147483648 or 0
        end
        local known = high_of[x]
        if known then return 0, known end
        if x ~= x or x < x then return 0, 2146959360 end
        local sign = 0
        if x < 0 then sign, x = 2147483648, -x end
        if x == huge then return 0, sign + 2146435072 end
        if x < 2 ^ -1022 then
            x = x / 2 ^ -1074
        else
            local fraction, e = frexp(x)
            x, sign = fraction * 9007199254740992, sign + (e + 1021) * 1048576
        end
        local l = x % 4294967296
        return l, sign + (x - l) / 4294967296
    end
    -- Keep by_high (hL, read on every f64.load) at 259/512 slots (50.6% load
    -- factor, 16 KB L1D); extend high_of's contiguous array part to 1..1024
    -- (keeping its hash part empty / dummynode) so f64.store skips frexp on
    -- 1..1024 without adding hash probes on non-integer doubles.
    for x = 1, 256 do
        local _, high = N.bits64(x)
        high_of[x], by_high[high / 8192] = high, x
    end
    for x = 257, 1024 do
        local _, high = N.bits64(x)
        high_of[x] = high
    end
    -- What a search for the best starts from.
    by_high[2146435072 / 8192], by_high[4293918720 / 8192] = huge, -huge

    -- Between integers and floats

    function N.f64_convert_i64_s(l, h) return signed(h) * 4294967296 + l end
    -- One rounding only. From 2^53 on, what a double has no room for becomes
    -- a sticky bit far below the last bit of the result.
    local function single(l, h)
        if h >= 2097152 and l % 4096 ~= 0 then l = l - l % 4096 + 2048 end
        return f32(h * 4294967296 + l)
    end
    N.f32_convert_i64_u = single
    function N.f32_convert_i64_s(l, h)
        if h >= 2147483648 then return -single(neg64(l, h)) end
        return single(l, h)
    end
    local function converter(wide, sign, sat)
        local limit = wide and (sign and 2 ^ 63 or 2 ^ 64) or (sign and 2147483648 or 4294967296)
        local least = sign and -limit or 0
        local function any(x)
            local n
            if x ~= x or x < x then
                if not sat then error("invalid conversion to integer") end
                n = 0
            else
                n = x < 0 and -floor(-x) or floor(x)
                if n < least or n >= limit then
                    if not sat then error("integer overflow") end
                    if n >= limit then
                        if not wide then return limit - 1 end
                        return 4294967296 - 1, sign and 2147483648 - 1 or 4294967296 - 1
                    end
                    n = least
                end
            end
            if not wide then return n % 4294967296 end
            local a = abs(n)
            local l = a % 4294967296
            if n < 0 then return neg64(l, (a - l) / 4294967296) end
            return l, (a - l) / 4294967296
        end
        -- Nearly all are small and above zero. A negative zero is not: as an
        -- integer it has to lose its sign. In the game's Lua a NaN is above
        -- zero and below the limit too, but it is not `not` at the limit.
        if wide then
            return function(x)
                if x > 0 and not (x >= 4294967296) then return floor(x), 0 end
                return any(x)
            end
        end
        return function(x)
            if x > 0 and not (x >= limit) then return floor(x) end
            if x == 0 and not (x < 0) then return 0 end
            return any(x)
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
