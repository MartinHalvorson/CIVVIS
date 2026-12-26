-- Loaded in the Solo UI context. Keep one code image and one set of
-- read-only data pages, even when several CIVVIS players take turns.
do
    -- The three subtractions in the JSON scan can each borrow from the
    -- next byte. A control byte borrows across a following space. A quote
    -- or backslash borrows across the byte whose XOR with it is one.
    -- The cases are disjoint. Carry that one possible extra match so we
    -- reproduce every high bit, even past the first escape and across words.
    local borrow = {[34]=35, [92]=93}
    for i=0,31 do borrow[i]=32 end
    local function mask4(x, carry)
        local mask, bit = 0, 128
        for i=1,4 do
            local b = x % 256
            if b ~= carry then carry = borrow[b] end
            if carry then mask = mask + bit end
            x, bit = (x-b)/256, bit*256
        end
        return mask, carry
    end
    function N.escape_mask(x)
        local lo, hi = N.words(x)
        local low, carry = mask4(lo)
        local high = mask4(hi, carry)
        return N.i64(low, high)
    end

    function M.step(m,n)
        local left = m.fuel-n
        if left <= 0 then
            left = 1024
            if m.tick then m.tick() end
        end
        m.fuel = left
    end
    function M.indirect(idx,signature)
        if signatures[idx] ~= signature then error("planner indirect call mismatch") end
        return F[targets[idx]]
    end
    local function decide(self,request,tick)
        local m = self.memory
        m.tick = tick
        local len = #request
        local ptr = F[exports.input](m,len)
        M.write(m,ptr,request)
        local output = F[exports.decide](m,len)
        local result = M.read(m,output,F[exports.output_len](m))
        m.tick = nil
        return result
    end
    function image.new(seat)
        local m = M.new()
        globals(m)
        return {seat=seat, memory=m, decide=decide}
    end
end
