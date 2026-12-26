-- Text searches of the planner's libraries, written for Lua. The originals
-- compare a machine word at a time with carries and masks, which is the one
-- thing Lua is worst at. Each keeps the original's arguments and results.
do
    local W = 4294967296

    -- memchr::memchr(out: *mut Option<usize>, needle, haystack, length)
    function X.memchr(m,out,needle,a,n)
        needle = needle%256
        local first, last = a, a+n
        local t = a%4
        if t ~= 0 then
            local u = m[(a-t)/4]
            u = (u-u%P[8*t])/P[8*t]
            for _=t,3 do
                if a>=last then break end
                if u%256==needle then m[out/4]=1 m[out/4+1]=a-first return end
                u = (u-u%256)/256
                a = a+1
            end
        end
        if a<last then
            local i, stop = a/4, (last-last%4)/4
            while i<stop do
                -- A run without yielding is short enough for a slice.
                local pause = i+512
                if pause>stop then pause=stop end
                for j=i,pause-1 do
                    local u = m[j]
                    local x, y, z = u%256, u%65536, u%16777216
                    if x==needle then x=0
                    elseif y-x==needle*256 then x=1
                    elseif z-y==needle*65536 then x=2
                    elseif u-z==needle*16777216 then x=3
                    else x=nil end
                    if x then m[out/4]=1 m[out/4+1]=j*4+x-first return end
                end
                M.step(m,(pause-i)/2)
                i = pause
            end
            local u = m[stop]
            for j=stop*4,last-1 do
                if u%256==needle then m[out/4]=1 m[out/4+1]=j-first return end
                u = (u-u%256)/256
            end
        end
        m[out/4] = 0
    end

    -- memcmp and bcmp: the difference of the first two bytes that differ.
    function X.memcmp(m,a,b,n)
        if a%4==0 and b%4==0 then
            local i, j = a/4, b/4
            while n>=4 do
                local u, v = m[i], m[j]
                if u~=v then
                    local x, y = u%256, v%256
                    if x==y then
                        x, y = u%65536, v%65536
                        if x==y then
                            x, y = u%16777216, v%16777216
                            if x==y then x, y = u, v end
                        end
                    end
                    -- The bytes below are equal, so the difference is a multiple.
                    return x<y and W-1 or 1
                end
                i, j, n = i+1, j+1, n-4
            end
            if n>0 then
                local u, v = (m[i])%P[8*n], (m[j])%P[8*n]
                if u==v then return 0 end
                local x, y = u%256, v%256
                if x==y then
                    x, y = u%65536, v%65536
                    if x==y then x, y = u, v end
                end
                return x<y and W-1 or 1
            end
            return 0
        end
        local load8 = M.load8
        for i=0,n-1 do
            local x, y = load8(m,a+i), load8(m,b+i)
            if x~=y then return x<y and W-1 or 1 end
        end
        return 0
    end

    -- serde_json's SliceRead::skip_to_escape(&mut self, forbid_control).
    -- self is the slice's address, its length and the index to move on.
    local stops = {[34]=true, [92]=true}
    local strict = {[34]=true, [92]=true}
    for i=0,31 do strict[i]=true end
    function X.skip_to_escape(m,self,control)
        local base, n, at = m[self/4], m[self/4+1], m[self/4+2]
        local stop = control%2==0 and stops or strict
        local a, last = base+at, base+n
        local t = a%4
        local i = (a-t)/4
        local u = m[i]
        if t~=0 then u = (u-u%P[8*t])/P[8*t] end
        local left = 4-t
        while a<last do
            local c = u%256
            if stop[c] then break end
            a, left = a+1, left-1
            if left==0 then
                i, left = i+1, 4
                u = m[i]
                if i%256==0 then M.step(m,1024) end
            else
                u = (u-c)/256
            end
        end
        m[self/4+2] = a-base
    end
end
