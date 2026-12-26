-- Text searches of the planner's libraries, written for Lua. The originals
-- compare a machine word at a time with carries and masks, which is the one
-- thing Lua is worst at. Each keeps the original's arguments and results.
do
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
            local n1, n2, n3 = needle*256, needle*65536, needle*16777216
            -- The ends of lines are asked for most, and in a line every byte
            -- is above them: one comparison a byte rules a word out.
            local x0, x1, x2, x3 = 256, 0, 0, 0
            if needle<32 then x0, x1, x2, x3 = needle, n1+256, n2+65536, n3+16777216 end
            while i<stop do
                -- A run without yielding is short enough for a slice.
                local pause = i+512
                if pause>stop then pause=stop end
                for j=i,pause-1 do
                    local u = m[j]
                    local x = u%256
                    if x<=x0 or u%65536<x1 or u%16777216<x2 or u<x3 then
                        local y, z = u%65536, u%16777216
                        if x==needle then x=0
                        elseif y-x==n1 then x=1
                        elseif z-y==n2 then x=2
                        elseif u-z==n3 then x=3
                        else x=nil end
                        if x then m[out/4]=1 m[out/4+1]=j*4+x-first return end
                    end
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

    -- memchr::memmem's search (out: *mut Option<usize>, searcher, its state,
    -- haystack, length, needle, its length). Seven bytes hold a whole word of
    -- the memory wherever they lie, one of four. Look every word up instead of
    -- searching for the rarest byte: one word is one step.
    local function same(m,a,b,n)
        local load32 = M.load32
        for i=0,n-4,4 do
            if load32(m,a+i)~=load32(m,b+i) then return false end
        end
        return load32(m,a+n-4)==load32(m,b+n-4)
    end
    function X.memmem(m,out,searcher,state,a,n,b,k)
        local o, last = out/4, a+n-k
        if k<6 then
            local load8 = M.load8
            local first = load8(m,b)
            local p = a
            while p<=last do
                X.memchr(m,out,first,p,last-p+1)
                if m[o]==0 then return end
                p = p+m[o+1]
                local i = 1
                while i<k and load8(m,p+i)==load8(m,b+i) do i=i+1 end
                if i>=k then m[o+1]=p-a return end
                p = p+1
            end
            m[o] = 0
            return
        end
        -- Names begin alike, so take the last seven bytes. Of six, the word
        -- with only three of them can end in any byte.
        local skip = k>7 and k-7 or 0
        local words, want = {}, {}
        for s=0,k>6 and 3 or 2 do
            words[s] = M.load32(m,b+skip+s)
            want[words[s]] = true
        end
        local low = -1
        if k==6 then low = M.load32(m,b+2) low = (low-low%256)/256 end
        local i = a+skip
        i = (i+(-i)%4)/4
        local stop = a+n+(k>6 and 0 or 3)
        stop = (stop-stop%4)/4
        while i<stop do
            local pause = i+512
            if pause>stop then pause=stop end
            for j=i,pause-1 do
                local u = m[j]
                if want[u] or u%16777216==low then
                    -- The earliest start first. A later word starts later.
                    for s=3,0,-1 do
                        local p = j*4-skip-s
                        if p>=a and p<=last and (words[s]==u or s==3 and u%16777216==low)
                                and same(m,p,b,k) then
                            m[o]=1 m[o+1]=p-a
                            return
                        end
                    end
                end
            end
            M.step(m,(pause-i)/4)
            i = pause
        end
        m[o] = 0
    end

    -- embedded_search::link_words(words, bytes, heads, previous, length): put
    -- each word of the text in front of the chain of its bucket.
    function X.link_words(m,a,n,heads,previous,length)
        local first, count, load32 = heads/4, (n-n%4)/4, M.load32
        if count>length then count=length end
        local i, link = 0, previous/4
        while i<count do
            local pause = i+512
            if pause>count then pause=count end
            if a%4==0 then
                local at = a/4
                for j=i,pause-1 do
                    local head = first+m[at+j]%16381
                    m[link+j] = m[head]
                    m[head] = j+1
                end
            else
                for j=i,pause-1 do
                    local head = first+load32(m,a+4*j)%16381
                    m[link+j] = m[head]
                    m[head] = j+1
                end
            end
            M.step(m,(pause-i)/2)
            i = pause
        end
    end

    -- The wasm32 memcmp returns the difference of the first unequal
    -- bytes, including its magnitude. Skip whole matching words, then
    -- compare in address order even when the mismatch is in the tail.
    function X.memcmp(m,a,b,n)
        if a%4==0 and b%4==0 then
            while n>=4 and m[a/4]==m[b/4] do
                a, b, n = a+4, b+4, n-4
            end
        end
        local load8 = M.load8
        for i=0,n-1 do
            local x, y = load8(m,a+i), load8(m,b+i)
            if x~=y then return (x-y)%4294967296 end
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
