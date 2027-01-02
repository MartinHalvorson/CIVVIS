-- Loaded in the Solo UI context. Keep one code image and one set of
-- read-only data pages, even when several CIVVIS players take turns.
do
    function M.tick(m)
        m.fuel = 1024
        if m.yield then m.yield() end
    end
    function M.step(m,n)
        local left = m.fuel-n
        if left <= 0 then
            left = 1024
            if m.yield then m.yield() end
        end
        m.fuel = left
    end
    -- The compiler can put the last call of a failing branch here.
    -- Keep its effects and trap even if that call returns normally.
    function M.trap(slot,...)
        if slot then F[slot](...) end
        error("planner trapped")
    end
    function M.indirect(idx,signature)
        if signatures[idx] ~= signature then error("planner indirect call mismatch") end
        return targets[idx]
    end
    local function decide(self,request,tick)
        local m = M.fit(self.memory,tick)
        if m~=self.memory then
            self.memory = m
            M.sweep(tick)
        end
        m.yield = tick
        local len = #request
        local ptr = F[exports.input](m,len)
        M.write(m,ptr,request)
        -- X.is_utf8 asks this of the string itself, once, before anything else.
        m.sent, m.sent_at = request, ptr
        local output = F[exports.decide](m,len)
        local result = M.read(m,output,F[exports.output_len](m))
        m.yield, m.sent = nil, false
        return result
    end
    image.prepare, image.release = M.prepare, M.release
    function image.new(seat,tick)
        local m = M.new(tick)
        globals(m)
        return {seat=seat, memory=m, decide=decide}
    end
end
