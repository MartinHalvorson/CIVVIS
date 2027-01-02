-- Little-endian wasm32. Generated code indexes aligned words directly.
do
    local byte, char, concat, floor = string.byte, string.char, table.concat, math.floor
    -- As text the initial data takes 1/30 of the space of a number table.
    local start = {}
    local shift = {256,65536,16777216}
    local function trap() error("planner memory out of bounds") end

    -- What a seat's table lacks. A whole index is a word nothing has been
    -- written to since the memory grew. An index with a fraction is a word that
    -- starts between two: generated code reads a record's fields as if the
    -- record were aligned, and the few that are not come here. Bytes past the
    -- end of the memory read as zero, for a field may end where the memory does.
    local absent = {__index=function(m,i)
        if type(i)~="number" then return end
        if i<0 or i>=1073741824 then return m[i%1073741824] end
        if i*4>=m.limit then return end
        local t = i%1
        if t==0 then return 0 end
        i,t = i-t,shift[4*t]
        local u = m[i]
        return (u-u%t)/t+(m[i+1] or 0)%t*(4294967296/t)
    end}

    function M.init(a,s)
        start[#start+1] = a
        start[#start+1] = s
    end
    -- Lua doubles a full table: at 16 bytes a word a seat takes 64 MB up to
    -- 256 pages and 128 MB from there on. But one that is made with all its
    -- values at once is only as large as they are, and zeros are what it
    -- starts with. The game's Lua takes them all from one call. Standard Lua
    -- stops at 8,000, then the seat has an ordinary table. The stack that held
    -- them goes with the coroutine.
    local page, first, refused, told = 16384, 0, false, false
    -- The sandbox can expose collectgarbage but deny a particular
    -- operation. A failed constructor must be able to free its stack
    -- before the ordinary table grows.
    local function used_kb(collect)
        local ok,kb = pcall(collect,"count")
        if ok and type(kb)=="number" then return kb end
    end
    local function can_sweep()
        local collect = collectgarbage
        if not (collect and pcall and used_kb(collect)) then return false end
        local works,over = pcall(collect,"step",1)
        return works and type(over)=="boolean"
    end
    function M.exact(words,new_seat)
        local co = coroutine
        if refused or not co then return end
        local attempted = false
        local ok, m = co.resume(co.create(function()
            local n = words-1
            local zeros
            if can_sweep() then
                -- Lua 5.1 builds a long string.rep in pieces. Start with
                -- one sixty-fourth and join eight copies twice. byte
                -- takes just n bytes, leaving any padding behind.
                local u = string.rep("\0",math.ceil(n/64))
                -- Detect the 8,000-result limit before making the long
                -- string. The first seat alone needs to ask.
                if not told and #u>=8192 then byte(u,1,8192) end
                attempted = true
                local z = u..u..u..u..u..u..u..u
                zeros = z..z..z..z..z..z..z..z
            else
                -- Keep the old allocation pattern where a failed attempt
                -- cannot be collected before the fallback.
                zeros = string.rep("\0",n)
            end
            -- Every field a seat is given later has its place from the
            -- start. One that Lua has to find room for makes it resize the
            -- whole table, back to the next power of two.
            local t = {[0]=0, size=0, limit=0, fuel=0, yield=false, g0=0, room=words,
                sent=false, sent_at=0, byte(zeros,1,n)}
            -- On a move, extra global keys can make Lua resize the table
            -- before the stack is collected. Reserve them inside the
            -- coroutine. M.fit then restores the seat's current values.
            if not new_seat and globals then globals(t) end
            return t
        end))
        if ok and type(m)=="table" then
            -- Once a game, so that Lua.log shows it worked there.
            if print and not told then print("CIVVIS planner: a table of "..words.." words, made to measure") end
            told = true
            return m
        end
        refused = true
        return nil,attempted
    end
    -- Making a table and moving to it leave more behind than the seat takes.
    -- Have that collected at once, in steps as short as the planner's own. A
    -- collection that was under way ends first, and may not have seen it.
    -- Where the game does not allow this, Lua gets to it in its own time.
    function M.sweep(tick)
        local collect, ends = collectgarbage, 0
        if not (collect and pcall and tick) then return end
        local before = used_kb(collect)
        if not before then return end
        for _=1,20000 do
            tick()
            local fine, over = pcall(collect,"step",1000)
            if not fine or type(over)~="boolean" then return end
            if over then
                ends = ends+1
                if ends==2 then return end
                local now = used_kb(collect)
                if not now or now<before-20480 then return end
            end
        end
    end
    -- Before a decision: a seat about to fill its table, or whose table Lua
    -- has doubled since, moves to one with room for the next turns.
    function M.fit(m,tick)
        local size = m.size
        if size+24>first then first = size+24 end      -- for the seats to come
        if not m.room or m.room>=(size+8)*page then return m end
        -- The new table comes in one go as well (`M.grow`).
        if tick then tick("large") end
        local t = M.exact((size+24)*page)
        if not t then return m end
        t.size, t.limit, t.fuel, t.yield = size, m.limit, 1024, tick
        local g = 0
        while m["g"..g] do t["g"..g], g = m["g"..g], g+1 end
        for i=0,size*page-1,1024 do
            for j=i,i+1023 do t[j] = m[j] end
            if tick then M.step(t,1024) end
        end
        t.yield, t.fuel = nil, 1024
        return setmetatable(t,absent)
    end
    -- Yield while filling startup gaps if a scheduler is present.
    local function zero(m,first,stop)
        if stop<=first or m.room then return end
        if m.yield then
            M.fill(m,4*first,0,4*(stop-first))
        else
            for i=first,stop-1 do m[i]=0 end
        end
    end
    -- Tables for `n` seats to come, with room for `pages`: see `foresee` in
    -- CivvisSoloEmbedded.lua. Returns how many there are.
    local spare = {}
    function M.prepare(n,pages)
        pages = math.min(math.max(pages,initial+72),maximum)
        for _=1,n do
            local m,failed = M.exact(pages*page,true)
            if m or failed then M.sweep(function() end) end
            if not m then break end
            spare[#spare+1] = m
        end
        return #spare
    end
    function M.release() spare = {} end
    function M.new(tick)
        local m,failed = table.remove(spare),nil
        if not m then
            first = math.max(first,initial+72)
            m,failed = M.exact(first*page,true)
            -- Even a failed attempt can leave a large stack and string.
            -- Collect those before growing the ordinary table, including
            -- when the caller runs without a scheduler.
            if m or failed then M.sweep(tick or function() end) end
        end
        m = m or {}
        m.size, m.limit, m.fuel, m.yield = initial, initial*65536, 1024, tick
        -- Zero gaps and any neighbors a partial write reads. Segments
        -- can overlap or go backwards.
        local filled = 0
        for j=1,#start,2 do
            local a, s = start[j], start[j+1]
            local stop = a+#s
            if stop>m.limit then trap() end
            local need, done
            if a%4==0 and stop%4==0 then
                need, done = a/4, stop/4
            else
                need = floor((stop+3)/4)
                done = need
            end
            zero(m,filled,need)
            M.write(m,a,s)
            -- Charge the tail left out of M.write's 4 KiB groups.
            if tick then M.step(m,floor((#s%4096+3)/4)) end
            if done>filled then filled = done end
        end
        zero(m,filled,initial*16384)
        m.yield,m.fuel = nil,1024
        return setmetatable(m,absent)
    end

    function M.grow(m,n)
        local old = m.size
        if n > maximum-old then return 4294967295 end
        if n==0 then return old end
        -- Past the words its array has place for (`edge`) Lua counts the whole table
        -- and moves it to a larger array: 5 to 60 ms in one go. Left to the next write
        -- there, that came up to turns later, and several times over: Lua takes a
        -- larger array only once every word in front of the edge has a value, and a
        -- copy of absent words leaves some without anywhere. So give those one, let a
        -- scheduler choose the moment, and have Lua do it then.
        -- M.exact fills every word. Until the first crossing even unpack
        -- can only copy present words. Later it can copy a sparse zero as
        -- nil, so materialize the used words again at the next crossing.
        local used, dense = old*page, 0
        if m.room and not m.edge and used<=m.room then dense = m.room end
        while m.yield do
            local edge = m.edge or m.room
            if not edge then
                edge = page
                while edge<old*page do edge = 2*edge end
            end
            if (old+n)*page<=edge then break end
            for i=0,edge-1,1024 do
                if i>=dense then
                    if i<used then
                        -- __index reads an absent word within the limit as zero.
                        for j=i,i+1023 do m[j]=m[j] end
                    else
                        for j=i,i+1023 do m[j]=0 end
                    end
                end
                -- Keep the same checkpoint budget for Faster CIVVIS turns.
                M.step(m,1024)
            end
            dense = edge
            local wide = page
            while wide<=edge do wide = 2*wide end
            m.edge = wide
            m.yield("large")
            -- The first few still find a free slot beside the array.
            for i=edge,edge+63 do m[i] = 0 end
        end
        -- Later pages stay absent, so writes have room before Lua doubles
        -- the array at 256 pages. A table made to measure has its zeros.
        if not m.room and old+n<=192 then
            for i=math.max(used,dense),(old+n)*page-1 do m[i]=0 end
        end
        m.size, m.limit = old+n, (old+n)*65536
        return old
    end

    local function load8(m,a)
        local t = a%4
        local u = m[(a-t)/4]
        if t==0 then return u%256 end
        t = shift[t]
        u = (u-u%t)/t
        return u%256
    end
    local function store8(m,a,v)
        local t = a%4
        local i = (a-t)/4
        local u = m[i]
        v = v%256
        if t==0 then m[i] = u-u%256+v return end
        t = shift[t]
        m[i] = u-u%(t*256)+v*t+u%t
    end
    local function load16(m,a)
        local t = a%4
        if t==3 then return load8(m,a)+256*load8(m,a+1) end
        local u = m[(a-t)/4]
        if t==0 then return u%65536 end
        t = shift[t]
        return (u-u%t)/t%65536
    end
    local function store16(m,a,v)
        local t = a%4
        v = v%65536
        if t==3 then
            store8(m,a,v)
            store8(m,a+1,floor(v/256))
            return
        end
        local i = (a-t)/4
        local u = m[i]
        if t==0 then m[i] = u-u%65536+v return end
        t = shift[t]
        m[i] = u-u%(t*65536)+v*t+u%t
    end
    local function load32(m,a)
        local t = a%4
        if t==0 then return m[a/4] end
        local i, k = (a-t)/4, shift[t]
        local u = m[i]
        return (u-u%k)/k+m[i+1]%k*(4294967296/k)
    end
    local function store32(m,a,v)
        local t = a%4
        if t==0 then m[a/4]=v return end
        local i, k = (a-t)/4, shift[t]
        local top = 4294967296/k
        local l = v%top
        m[i] = m[i]%k+l*k
        local x = m[i+1]
        m[i+1] = x-x%k+(v-l)/top
    end
    M.load8, M.load16, M.load32 = load8, load16, load32
    M.store8, M.store16, M.store32 = store8, store16, store32
    function M.load64(m,a)
        local t = a%4
        if t==0 then return m[a/4],m[a/4+1] end
        -- Both halves start at the same byte within their words.
        local i, k = (a-t)/4, shift[t]
        local u,v,w = m[i],m[i+1],m[i+2]
        local top = 4294967296/k
        local lo = v%k
        return (u-u%k)/k+lo*top, (v-lo)/k+w%k*top
    end
    function M.store64(m,a,l,h)
        local t = a%4
        if t==0 then m[a/4],m[a/4+1]=l,h return end
        local i, k = (a-t)/4, shift[t]
        local top = 4294967296/k
        local x,y = l%top,h%top
        -- The middle word contains the end of l and the start of h.
        -- Keep the bytes outside this write in the first and last words.
        m[i] = m[i]%k+x*k
        m[i+1] = (l-x)/top+y*k
        local v = m[i+2]
        m[i+2] = v-v%k+(h-y)/top
    end

    function M.fill(m,a,v,n)
        if a+n>m.limit then trap() end
        local x = (v%256)*16843009
        while n>0 and a%4~=0 do
            store8(m,a,v)
            n,a=n-1,a+1
        end
        while n>=4 do
            local size = math.min(floor(n/4),1024)
            local off = a/4
            for i=off,off+size-1 do m[i]=x end
            n,a=n-4*size,a+4*size
            M.step(m,size)
        end
        for i=a,a+n-1 do store8(m,i,v) end
    end

    -- One value in n words or halfwords, as a loop of stores would do it.
    function M.fill32(m,a,v,n)
        local i = a/4
        repeat
            local size = n<1024 and n or 1024
            for j=i,i+size-1 do m[j]=v end
            i,n = i+size,n-size
            M.step(m,size)
        until n==0
    end
    function M.fill16(m,a,v,n)
        if a%4~=0 then
            store16(m,a,v)
            a,n = a+2,n-1
        end
        local rest = n%2
        if n>1 then M.fill32(m,a,v%65536*65537,(n-rest)/2) end
        if rest==1 then store16(m,a+2*(n-1),v) end
    end

    -- Keep the registers for unpack outside the common short copies.
    -- Read a block before storing any of it. A sparse word read by
    -- Lua 5.1 unpack is nil, still an implicit zero in this memory.
    local words = unpack
    local function bulk(m,j,last,k)
        local stop=last-32
        repeat
            local i=j+k
            m[j],m[j+1],m[j+2],m[j+3],m[j+4],m[j+5],m[j+6],m[j+7],
                m[j+8],m[j+9],m[j+10],m[j+11],m[j+12],m[j+13],m[j+14],m[j+15],
                m[j+16],m[j+17],m[j+18],m[j+19],m[j+20],m[j+21],m[j+22],m[j+23],
                m[j+24],m[j+25],m[j+26],m[j+27],m[j+28],m[j+29],m[j+30],m[j+31]
                = words(m,i,i+31)
            j=j+32
        until j>stop
        for i=j,last-1 do m[i]=m[i+k] end
    end

    -- Forward copy of at least four bytes. Each partial destination
    -- word takes bytes from one in-range 32-bit load. The last load
    -- ends at the source boundary, even at the end of memory.
    local function forward(m,d,s,n)
        local stop, off, left = d+n, s-d, d%4
        if left~=0 then
            local i, lo = (d-left)/4, shift[left]
            m[i] = m[i]%lo+load32(m,s)%shift[4-left]*lo
            d = d+4-left
        end
        local t, rest = off%4, stop%4
        local k, last = (off-t)/4, (stop-rest)/4
        if t==0 then
            local i = d/4
            if words and last-i>=32 then bulk(m,i,last,k)
            else for i=i,last-1 do m[i]=m[i+k] end end
        else
            local low, high = shift[t], 4294967296/shift[t]
            local u = m[d/4+k]
            for i=d/4,last-1 do
                local v = m[i+k+1]
                m[i] = (u-u%low)/low+v%low*high
                u = v
            end
        end
        if rest~=0 then
            -- With forward overlap only the discarded low bytes of v
            -- can already have changed. Keep the high bytes of m[last].
            local high, u = shift[4-rest], m[last]
            local v = load32(m,s+n-4)
            m[last] = u-u%shift[rest]+(v-v%high)/high
        end
    end

    -- A late board can span several MiB. Check the draw deadline every
    -- 128 KiB, in memmove order, leaving the usual fuel charge to M.copy.
    local function blocks(m,j,last,k,back)
        while true do
            local n=last-j
            if n>32768 then n=32768 end
            if back then
                for i=last-1,last-n,-1 do m[i]=m[i+k] end
                last=last-n
            else
                if words and n>=32 then
                    bulk(m,j,j+n,k)
                else
                    for i=j,j+n-1 do m[i]=m[i+k] end
                end
                j=j+n
            end
            if j==last then return end
            if m.yield then m.yield(true) end
        end
    end
    function M.copy(m,d,s,n)
        local end_d, end_s, limit = d+n, s+n, m.limit
        if end_d>limit or end_s>limit then trap() end
        if d%4+s%4==0 then
            local rest=n%4
            if rest==0 then
                -- Read a whole word before storing it, even for overlapping slices.
                local k = (s-d)/4
                if n>=128 then
                    if n<=131072 and words and (d<=s or d>=end_s) then
                        bulk(m,d/4,end_d/4,k)
                    else
                        blocks(m,d/4,end_d/4,k,d>s and d<end_s)
                    end
                    if n>=256 then M.step(m,n/4) end
                elseif d>s and d<end_s then
                    for j=end_d/4-1,d/4,-1 do m[j]=m[j+k] end
                else
                    for j=d/4,end_d/4-1 do m[j]=m[j+k] end
                end
                return
            elseif d<=s or d>=end_s then
                -- A forward move starting on word boundaries has one partial
                -- word left. Copy its low bytes together, keeping the high bytes.
                local k = (s-d)/4
                local last = (end_d-rest)/4
                if n>131072 then
                    blocks(m,d/4,last,k,false)
                else
                    for j=d/4,last-1 do m[j]=m[j+k] end
                end
                local high, u = shift[rest], m[last]
                m[last] = u-u%high+m[last+k]%high
                return
            end
        end
        if d>s and d<end_s then
            while n>=4 do
                n=n-4
                store32(m,d+n,load32(m,s+n))
                if n%4096<4 then M.step(m,1024) end
            end
            for i=n-1,0,-1 do store8(m,d+i,load8(m,s+i)) end
        else
            -- Finish each block before yielding, even when a partial
            -- word straddles the checkpoint.
            while n>=4096 do
                forward(m,d,s,4096)
                d,s,n=d+4096,s+4096,n-4096
                M.step(m,1024)
            end
            if n>=4 then return forward(m,d,s,n) end
            if n>=2 then
                store16(m,d,load16(m,s))
                if n==3 then store8(m,d+2,load8(m,s+2)) end
            elseif n==1 then
                store8(m,d,load8(m,s))
            end
        end
    end

    -- These three record sizes accounted for over half the aligned short
    -- copies on seven recorded boards. Read all words before the first
    -- write, including when the two ranges overlap. Like M.copy, none
    -- of these lengths reaches the 256-byte threshold for charging work.
    function M.copy48(m,d,s)
        if not words or d%4+s%4~=0 then return M.copy(m,d,s,48) end
        local last=m.limit-48
        if d>last or s>last then trap() end
        local j,i=d/4,s/4
        m[j],m[j+1],m[j+2],m[j+3],m[j+4],m[j+5],m[j+6],m[j+7],
            m[j+8],m[j+9],m[j+10],m[j+11]
            = words(m,i,i+11)
    end
    function M.copy72(m,d,s)
        if not words or d%4+s%4~=0 then return M.copy(m,d,s,72) end
        local last=m.limit-72
        if d>last or s>last then trap() end
        local j,i=d/4,s/4
        m[j],m[j+1],m[j+2],m[j+3],m[j+4],m[j+5],m[j+6],m[j+7],
            m[j+8],m[j+9],m[j+10],m[j+11],m[j+12],m[j+13],m[j+14],m[j+15],
            m[j+16],m[j+17]
            = words(m,i,i+17)
    end
    function M.copy120(m,d,s)
        if not words or d%4+s%4~=0 then return M.copy(m,d,s,120) end
        local last=m.limit-120
        if d>last or s>last then trap() end
        local j,i=d/4,s/4
        m[j],m[j+1],m[j+2],m[j+3],m[j+4],m[j+5],m[j+6],m[j+7],
            m[j+8],m[j+9],m[j+10],m[j+11],m[j+12],m[j+13],m[j+14],m[j+15],
            m[j+16],m[j+17],m[j+18],m[j+19],m[j+20],m[j+21],m[j+22],m[j+23],
            m[j+24],m[j+25],m[j+26],m[j+27],m[j+28],m[j+29]
            = words(m,i,i+29)
    end

    function M.write(m,a,s)
        if a+#s>m.limit then trap() end
        local i=1
        -- The starting image and most requests arrive on word boundaries.
        -- Read 64 bytes per string call. A 4 KiB checkpoint always ends
        -- a full group, so the short tail cannot cross another checkpoint.
        if a%4==0 then
            local j=a/4
            for pos=1,#s-63,64 do
                local b0,b1,b2,b3,c0,c1,c2,c3,d0,d1,d2,d3,e0,e1,e2,e3,
                    f0,f1,f2,f3,g0,g1,g2,g3,h0,h1,h2,h3,i0,i1,i2,i3,
                    j0,j1,j2,j3,k0,k1,k2,k3,l0,l1,l2,l3,m0,m1,m2,m3,
                    n0,n1,n2,n3,o0,o1,o2,o3,p0,p1,p2,p3,q0,q1,q2,q3=byte(s,pos,pos+63)
                m[j]   =b0+b1*256+b2*65536+b3*16777216
                m[j+1] =c0+c1*256+c2*65536+c3*16777216
                m[j+2] =d0+d1*256+d2*65536+d3*16777216
                m[j+3] =e0+e1*256+e2*65536+e3*16777216
                m[j+4] =f0+f1*256+f2*65536+f3*16777216
                m[j+5] =g0+g1*256+g2*65536+g3*16777216
                m[j+6] =h0+h1*256+h2*65536+h3*16777216
                m[j+7] =i0+i1*256+i2*65536+i3*16777216
                m[j+8] =j0+j1*256+j2*65536+j3*16777216
                m[j+9] =k0+k1*256+k2*65536+k3*16777216
                m[j+10]=l0+l1*256+l2*65536+l3*16777216
                m[j+11]=m0+m1*256+m2*65536+m3*16777216
                m[j+12]=n0+n1*256+n2*65536+n3*16777216
                m[j+13]=o0+o1*256+o2*65536+o3*16777216
                m[j+14]=p0+p1*256+p2*65536+p3*16777216
                m[j+15]=q0+q1*256+q2*65536+q3*16777216
                j=j+16
                if (pos+63)%4096==0 then M.step(m,1024) end
            end
            for pos=#s-#s%64+1,#s-15,16 do
                local b0,b1,b2,b3,c0,c1,c2,c3,d0,d1,d2,d3,e0,e1,e2,e3=byte(s,pos,pos+15)
                m[j]  =b0+b1*256+b2*65536+b3*16777216
                m[j+1]=c0+c1*256+c2*65536+c3*16777216
                m[j+2]=d0+d1*256+d2*65536+d3*16777216
                m[j+3]=e0+e1*256+e2*65536+e3*16777216
                j=j+4
            end
            a,i=j*4,#s-#s%16+1
        end
        while i+3<=#s do
            local b,c,d,e=byte(s,i,i+3)
            store32(m,a,b+c*256+d*65536+e*16777216)
            a,i=a+4,i+4
            if i%4096==1 then M.step(m,1024) end
        end
        for j=i,#s do store8(m,a+j-i,byte(s,j)) end
    end
    function M.read(m,a,n)
        if a+n>m.limit then trap() end
        local out,k={},0
        while n>=4 do
            local x=load32(m,a)
            k=k+1
            out[k]=char(x%256,floor(x/256)%256,floor(x/65536)%256,floor(x/16777216))
            n,a=n-4,a+4
            if k%1024==0 then M.step(m,1024) end
        end
        for i=1,n do out[k+i]=char(load8(m,a+i-1)) end
        return concat(out)
    end
end
