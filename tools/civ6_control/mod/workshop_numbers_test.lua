-- Exercise the exact Lua that the Wasm translator inserts, including on
-- a host without exponent helpers, bit operators or a binary string API.
-- tools/test_civ6_planner_numbers.py compares every instruction with Node.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/../planner/Numbers.lua"))
local source = file:read("*a")
file:close()

local function load(lib)
    local run = assert(loadstring("local N, P, W, O = {}, {}, {}, {}\n" .. source .. "\nreturn N", "Numbers.lua"))
    setfenv(run, {math = lib, error = error, ipairs = ipairs})
    return run()
end

local W, H = 4294967296, 2147483648
local function check(lib)
    local N = load(lib)
    -- An i64 is two results, low word first.
    local function pair(lo, hi, ...)
        local l, h = ...
        assert(select("#", ...) == 2 and l == lo and h == hi, tostring(l) .. " " .. tostring(h))
    end
    local function traps(f, ...)
        local ok, why = pcall(f, ...)
        assert(not ok and why:match("integer"))
    end
    local low, top = W - 1, W - 1       -- -1 and the largest unsigned number
    pair(1, 0, N.mul64(low, top, low, top))
    pair(1, W - 2, N.mul64(W - 1, 0, W - 1, 0))
    pair(1431655765, 1431655765, N.div_u64(low, top, 3, 0))
    pair(1, 1, N.div_u64(low, top, W - 1, 0))
    pair(W - 1, 0, N.div_u64(low, top, 0, 1))
    pair(W - 2, H - 1, N.rem_u64(low, top, 1, H))
    pair(0, 3 * 2 ^ 30, N.div_s64(0, H, 2, 0))
    pair(0, 0, N.rem_s64(0, H, low, top))
    pair(W - 1, W - 1, N.shr_s64(0, H, 63))
    pair(1, 0, N.rotl64(0, H, 65))
    pair(H, 0, N.rotr64(1, 0, 33))
    pair(0, 1, N.shl64(1, 0, 32))
    pair(H, 0, N.shr_u64(0, 1, 1))
    assert(N.clz64(1, 0) == 63 and N.ctz64(0, H) == 63)
    assert(N.ctz(0) == 32 and N.clz(0) == 32 and N.popcnt64(low, top) == 64)
    assert(N.mul(W - 1, W - 1) == 1 and N.div_s(W - 5, 2) == W - 2)
    assert(N.rem_s(W - 5, 2) == W - 1 and N.rem_s(H, W - 1) == 0)
    assert(N.band(4042322160, 4278255360) == 4026593280 and N.bor(5, 3) == 7 and N.bxor(W - 1, 1) == W - 2)
    traps(N.div_s, H, W - 1)
    traps(N.div_s64, 0, H, low, top)
    traps(N.rem_u64, low, top, 0, 0)
    traps(N.div_u, 1, 0)

    -- Lua 5.1 interns the two zero literals together. Create negative
    -- zero at run time and inspect it through its reciprocal.
    local z = -1 / lib.huge
    assert(N.bits32(z) == H)
    pair(0, H, N.bits64(z))
    assert(1 / N.f32_bits(H) == -lib.huge and 1 / N.f64(0, H) == -lib.huge)
    assert(1 / N.f64_min(0, z) == -lib.huge and 1 / N.f64_max(z, 0) == lib.huge)
    assert(1 / N.f64_nearest(-0.5) == -lib.huge and N.f64_nearest(-1.5) == -2)
    assert(N.f32(1 + 2 ^ -24) == 1 and N.f32(1 + 3 * 2 ^ -24) == 1 + 2 ^ -22)
    assert(1 / N.f32(-2 ^ -150) == -lib.huge and N.f32(3 * 2 ^ -150) == 2 ^ -148)
    assert(N.f32(2 ^ 128 - 2 ^ 103) == lib.huge)
    pair(1, 0, N.bits64(2 ^ -1074))
    assert(N.f64(1, 0) == 2 ^ -1074)
    pair(W - 1, 2146435071, N.bits64((2 - 2 ^ -52) * 2 ^ 1023))
    -- Round directly from i64. Passing through double loses the final bit.
    assert(N.f32_convert_i64_u(0, H + 128) == 2 ^ 63)
    assert(N.f32_convert_i64_u(1, H + 128) == 2 ^ 63 + 2 ^ 40)
    assert(N.f64_convert_i64_s(low, top) == -1)
    assert(N.i32_trunc_f64_u(-0.99) == 0)
    pair(W - 1, H - 1, N.i64_trunc_sat_f64_s(lib.huge))
    pair(0, 0, N.i64_trunc_sat_f64_u(0 / 0))
    pair(0, H, N.i64_trunc_f64_s(-2 ^ 63))
    traps(N.i32_trunc_f32_u, -1)
    traps(N.i64_trunc_f64_u, 2 ^ 64)
    traps(N.i64_trunc_f64_s, 0 / 0)
    local nan = N.f64(1, 4293918720)
    assert(nan ~= nan)
    assert(N.f64_copysign(7, z) == -7 and N.f64_copysign(-7, nan) == 7)
    pair(0, 2146959360, N.bits64(nan))
    return N
end

local bare = {abs = math.abs, ceil = math.ceil, floor = math.floor, sqrt = math.sqrt, huge = math.huge}
local a, b = check(math), check(bare)
-- The exponent worked out by hand is the library's, for every power of two
-- and its neighbours.
for e = -1074, 1023 do
    local x = 2 ^ e
    for _, y in ipairs({x, x * (1 + 2 ^ -52), x * (2 - 2 ^ -52), x * 1.7, -x}) do
        local l, h = a.bits64(y)
        local m, i = b.bits64(y)
        assert(l == m and h == i and a.f64(l, h) == y, y)
        assert(a.f32(y) == b.f32(y) and a.bits32(a.f32(y)) == b.bits32(b.f32(y)), y)
        assert(a.f32_bits(a.bits32(a.f32(y))) == a.f32(y), y)
    end
end
print("ok: Workshop Wasm numbers")
