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

    -- embedded_search::line_break has the same Option<usize> result.
    function X.line_break(m,out,a,n)
        X.memchr(m,out,10,a,n)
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
    -- bytes, including its magnitude. A low byte comes first. Never use
    -- a later difference, even in the same word, to decide a short tail.
    local function difference(x,y,n)
        for i=1,n do
            local a,b = x%256,y%256
            if a~=b then return (a-b)%4294967296 end
            x,y = (x-a)/256,(y-b)/256
        end
        return 0
    end
    function X.memcmp(m,a,b,n)
        if a%4==0 and b%4==0 then
            a,b = a/4,b/4
            while n>0 do
                local x,y = m[a],m[b]
                if x~=y then return difference(x,y,n) end
                a,b,n = a+1,b+1,n-4
            end
            return 0
        end
        local load32 = M.load32
        while n>=4 do
            local x,y = load32(m,a),load32(m,b)
            if x~=y then return difference(x,y,4) end
            a,b,n = a+4,b+4,n-4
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

    -- serde_json's Deserializer::ignore_value(&mut self), which steps over a
    -- value nobody asked for: most of a board's text, several times a turn. The
    -- grammar is a table for every state it can be in, brackets included, and
    -- two bytes of the text lead from one to the next. A table learns its pairs
    -- as they come up. Whatever is not a whole, correct value goes to the
    -- original from the start, which finds the same error in the same place.
    local BYTE = 65536
    local digit, hex, blank, plain = {}, {}, {[9]=true,[10]=true,[13]=true,[32]=true}, {}
    for c=48,57 do digit[c]=true hex[c]=true end
    for c=65,70 do hex[c]=true hex[c+32]=true end
    for _,c in ipairs{34,47,92,98,102,110,114,116} do plain[c]=true end
    local words = {[102]="alse",[110]="ull",[116]="rue"}

    -- A state is its name and the brackets around it.
    local function state(around,name)
        local s = around[name]
        if not s then
            s = {name=name,around=around}
            around[name] = s
        end
        return s
    end
    local function open(around,bracket)
        local inner = around[bracket]
        if not inner then
            inner = {bracket=bracket,outer=around}
            around[bracket] = inner
        end
        return inner
    end
    local outside = {}
    local function done(around)
        if around==outside then return true end
        return state(around,"after")
    end

    -- The state behind one byte. True: the value ends with this byte. False: it
    -- ended before. Nil: this is no value.
    local function follow(s,c)
        local name, around = s.name, s.around
        if name=="key" or name=="text" then
            if c==34 then
                if name=="key" then return state(around,"colon") end
                return done(around)
            end
            if c==92 then return state(around,name.."\\") end
            if c<32 then return nil end
            return s
        end
        local kind, rest = name:match("^(%a+)\\(.*)$")
        if kind then
            if rest=="" and c==117 then return state(around,name.."u") end
            if rest=="" and plain[c] or rest=="uuuu" and hex[c] then return state(around,kind) end
            if rest~="" and hex[c] then return state(around,name.."u") end
            return nil
        end
        rest = name:match("^word (.*)$")
        if rest then
            if c~=rest:byte() then return nil end
            if #rest==1 then return done(around) end
            return state(around,"word "..rest:sub(2))
        end
        if name=="minus" then
            if c==48 then return state(around,"zero") end
            return digit[c] and state(around,"whole") or nil
        end
        if name=="point" or name=="signed" then
            return digit[c] and state(around,name=="point" and "fraction" or "power") or nil
        end
        if name=="exponent" then
            if c==43 or c==45 then return state(around,"signed") end
            return digit[c] and state(around,"power") or nil
        end
        if name=="zero" or name=="whole" or name=="fraction" or name=="power" then
            if digit[c] then
                if name=="zero" then return nil end
                return s
            end
            if c==46 and (name=="zero" or name=="whole") then return state(around,"point") end
            if (c==69 or c==101) and name~="power" then return state(around,"exponent") end
            if around==outside then return false end
            return follow(state(around,"after"),c)
        end
        if blank[c] then return s end
        if name=="after" then
            if c==44 then return state(around,around.bracket==91 and "value" or "comma") end
            if c==around.bracket+2 then return done(around.outer) end
            return nil
        end
        if name=="colon" then return c==58 and state(around,"value") or nil end
        if name=="object" or name=="comma" then
            if c==34 then return state(around,"key") end
            if c==125 and name=="object" then return done(around.outer) end
            return nil
        end
        if name=="list" and c==93 then return done(around.outer) end
        if c==34 then return state(around,"text") end
        if c==45 then return state(around,"minus") end
        if c==48 then return state(around,"zero") end
        if digit[c] then return state(around,"whole") end
        if c==91 then return state(open(around,c),"list") end
        if c==123 then return state(open(around,c),"object") end
        return words[c] and state(around,"word "..words[c]) or nil
    end

    -- What a pair of bytes, or one byte as BYTE+c, does to a state: s[pair] is
    -- the next one. A value that ends has instead the number of bytes it still
    -- takes, at s[-1-pair], and -1 stands for an error.
    local function learn(s,pair)
        local first, second = pair%256, nil
        if pair<BYTE then second = (pair-first)/256 end
        local t, taken = follow(s,first), 0
        if t and t~=true and second then
            t, taken = follow(t,second), 1
        end
        if t and t~=true then
            s[pair] = t
            return t
        end
        if t then taken=taken+1 elseif t==nil then taken=-1 end
        s[-1-pair] = taken
        return nil, taken
    end

    function X.ignore_value(ordinary)
        local start = state(outside,"value")
        return function(m,self)
            local u = self/4
            local base = m[u+3]
            local a, last = base+m[u+5], base+m[u+4]
            local s, taken = start, nil
            local t = a%4
            local i, stop = (a-t)/4, (last-last%4)/4
            if t~=0 and i<stop then
                local w = m[i]
                w = (w-w%P[8*t])/P[8*t]
                if t~=2 then
                    local c = w%256
                    local pair = BYTE+c
                    local r = s[pair]
                    if not r then
                        taken = s[-1-pair]
                        if not taken then r, taken = learn(s,pair) end
                    end
                    if not taken then s, w, a = r, (w-c)/256, a+1 end
                end
                if t~=3 and not taken then
                    local r = s[w]
                    if not r then
                        taken = s[-1-w]
                        if not taken then r, taken = learn(s,w) end
                    end
                    if not taken then s, a = r, a+2 end
                end
                i = i+1
            end
            while i<stop and not taken do
                local pause = i+512
                if pause>stop then pause=stop end
                for j=i,pause-1 do
                    local w = m[j]
                    local pair = w%65536
                    local r = s[pair]
                    if not r then
                        taken = s[-1-pair]
                        if not taken then r, taken = learn(s,pair) end
                        if taken then a = 4*j break end
                    end
                    pair = (w-pair)/65536
                    s = r[pair]
                    if not s then
                        taken = r[-1-pair]
                        if not taken then s, taken = learn(r,pair) end
                        if taken then a = 4*j+2 break end
                    end
                end
                if not taken then
                    M.step(m,(pause-i)/2)
                    i, a = pause, 4*pause
                end
            end
            if not taken and a<last then
                local load8 = M.load8
                while a<last do
                    local pair = BYTE+load8(m,a)
                    local r = s[pair]
                    if not r then
                        taken = s[-1-pair]
                        if not taken then r, taken = learn(s,pair) end
                        if taken then break end
                    end
                    s, a = r, a+1
                end
            end
            if not taken or taken<0 then return ordinary(m,self) end
            m[u+2] = 0
            m[u+5] = a+taken-base
            return 0
        end
    end

    -- mirror::json_tape::lay(text, bytes, tape, words): the tokens of a JSON
    -- object as words, by the rules written there. The string library finds a
    -- whole name or number in one call, where the compiled form looks at every
    -- byte. Zero for a text that is no such object, or does not fit.
    local byte, char, find, sub = string.byte, string.char, string.find, string.sub
    local atoms = {["true"]=24,["false"]=16,["null"]=8}
    local function text(m,a,n)
        local skip = a%4
        local first, stop = (a-skip)/4, math.ceil((a+n)/4)
        local out, k = {}, 0
        local tail = stop-(stop-first)%8
        for j=first,tail-1,8 do
            local a,b,c,d,e,f,g,h = m[j],m[j+1],m[j+2],m[j+3],m[j+4],m[j+5],m[j+6],m[j+7]
            local a1,b1,c1,d1,e1,f1,g1,h1 = a%256,b%256,c%256,d%256,e%256,f%256,g%256,h%256
            local a2,b2,c2,d2,e2,f2,g2,h2 = a%65536,b%65536,c%65536,d%65536,e%65536,f%65536,g%65536,h%65536
            local a3,b3,c3,d3,e3,f3,g3,h3 = a%16777216,b%16777216,c%16777216,d%16777216,
                e%16777216,f%16777216,g%16777216,h%16777216
            k = k+1
            out[k] = char(a1,(a2-a1)/256,(a3-a2)/65536,(a-a3)/16777216,b1,(b2-b1)/256,(b3-b2)/65536,(b-b3)/16777216,
                c1,(c2-c1)/256,(c3-c2)/65536,(c-c3)/16777216,d1,(d2-d1)/256,(d3-d2)/65536,(d-d3)/16777216,
                e1,(e2-e1)/256,(e3-e2)/65536,(e-e3)/16777216,f1,(f2-f1)/256,(f3-f2)/65536,(f-f3)/16777216,
                g1,(g2-g1)/256,(g3-g2)/65536,(g-g3)/16777216,h1,(h2-h1)/256,(h3-h2)/65536,(h-h3)/16777216)
            if k%64==0 then M.step(m,512) end
        end
        for j=tail,stop-1 do
            local a = m[j]
            local a1, a2, a3 = a%256, a%65536, a%16777216
            k = k+1
            out[k] = char(a1,(a2-a1)/256,(a3-a2)/65536,(a-a3)/16777216)
        end
        return sub(table.concat(out),skip+1,skip+n)
    end
    -- Where a text with escapes closes, or a number ends. Nil: this is none.
    local function escaped(s,p)
        while true do
            p = find(s,'["\\\1-\31%z]',p+1)
            local c = p and byte(s,p)
            if c==34 then return p end
            if c~=92 then return nil end
            local _, e = find(s,'^["\\/bfnrt]',p+1)
            if not e then _, e = find(s,"^u%x%x%x%x",p+1) end
            if not e then return nil end
            p = e
        end
    end
    local function number(s,p)
        local _, e = find(s,"^%-?0",p)
        if not e then _, e = find(s,"^%-?[1-9]%d*",p) end
        if not e then return nil end
        local _, more = find(s,"^%.%d+",e+1)
        e = more or e
        _, more = find(s,"^[eE][%+%-]?%d+",e+1)
        return more or e
    end
    function X.json_tape(m,a,n,tape,room)
        local s = text(m,a,n)
        local first = tape/4
        local top, o = first+room, first+1
        -- The number of each key, and where each was found first.
        local ids, from, length, count = {}, {}, {}, 0
        -- Where each bracket was put down, and whether it opened an object.
        local open, object, depth, inside = {}, {}, 0, false
        local p = find(s,"[^ \t\r\n]")
        if not p or byte(s,p)~=123 then return 0 end
        local work = 0
        while true do
            if o+4>top then return 0 end
            work = work+1
            if work==128 then
                M.step(m,512)
                work = 0
            end
            if inside then
                local _, e, key = find(s,'^"([%w_]+)":',p)
                if not e then
                    _, e = find(s,'^"[^"\\\1-\31%z]*"',p)
                    if not e then return 0 end
                    key = sub(s,p+1,e-1)
                    _, e = find(s,"^[ \t\r\n]*:",e+1)
                    if not e then return 0 end
                end
                local id = ids[key]
                if not id then
                    id = count
                    count = count+1
                    ids[key], from[count], length[count] = id, p, #key
                end
                m[o] = id*8+4
                o = o+1
                p = e+1
            end
            local c = byte(s,p)
            if not c then return 0 end
            if c<=32 then
                p = find(s,"[^ \t\r\n]",p)
                if not p then return 0 end
                c = byte(s,p)
            end
            -- Behind the value, or nothing where a bracket has just opened.
            local q
            if c==34 then
                local _, e = find(s,'^"[^"\\\1-\31%z]*"',p)
                if e then
                    local size = e-p-1
                    if p<1048576 and size<512 then
                        m[o] = (p*512+size)*8+3
                        o = o+1
                    else
                        m[o], m[o+1], m[o+2] = 15, p, size
                        o = o+3
                    end
                else
                    e = escaped(s,p)
                    if not e then return 0 end
                    m[o], m[o+1], m[o+2] = 7, p-1, e-p+1
                    o = o+3
                end
                q = e+1
            elseif c==123 or c==91 then
                if depth==100 then return 0 end
                depth = depth+1
                open[depth], object[depth] = o, inside
                inside = c==123
                o = o+1
                p = find(s,"[^ \t\r\n]",p+1)
                if not p then return 0 end
                if byte(s,p)==c+2 then q = p end
            elseif c==116 or c==102 or c==110 then
                local _, e, word = find(s,"^(%l+)",p)
                local token = atoms[word]
                if not token then return 0 end
                m[o] = token
                o = o+1
                q = e+1
            else
                local _, e, minus, whole = find(s,"^(%-?)([1-9]%d?%d?%d?%d?%d?%d?%d?)[^%d%.eE]",p)
                if e then
                    m[o] = tonumber(whole)*8+(minus=="" and 1 or 2)
                    o = o+1
                    q = e
                elseif c==48 and find(s,"^[^%.eE]",p+1) then
                    m[o] = 1
                    o = o+1
                    q = p+1
                else
                    e = number(s,p)
                    if not e then return 0 end
                    local part
                    _, _, minus, whole, part = find(sub(s,p,e),"^(%-?)(%d+)%.(%d+)$")
                    if part and #whole+#part<10 then
                        m[o], m[o+1] = (2+2*#part+#minus)*8+7, tonumber(whole..part)
                        o = o+2
                    else
                        m[o], m[o+1], m[o+2] = 7, p-1, e-p+1
                        o = o+3
                    end
                    q = e+1
                end
            end
            -- A comma leads to the next value. Before it brackets may close.
            while q do
                local d = byte(s,q)
                if d and d<=32 then
                    q = find(s,"[^ \t\r\n]",q)
                    d = q and byte(s,q)
                end
                if not d then
                    if depth>0 or o+2*count>top then return 0 end
                    m[first] = count
                    for i=1,count do
                        m[o], m[o+1] = from[i], length[i]
                        o = o+2
                    end
                    return o-first
                end
                if depth==0 then return 0 end
                if d==44 then
                    p = q+1
                    d = byte(s,p)
                    if d and d<=32 then p = find(s,"[^ \t\r\n]",p) end
                    if not p then return 0 end
                    break
                end
                if d~=(inside and 125 or 93) or o>=top then return 0 end
                m[o] = 0
                o = o+1
                local at = open[depth]
                m[at] = (o-at)*8+(inside and 5 or 6)
                inside = object[depth]
                depth = depth-1
                q = q+1
            end
        end
    end
end
