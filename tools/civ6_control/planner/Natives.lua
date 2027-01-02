-- planner_wdistance takes five signed i32s as unsigned words. Of the
-- two shifts by twice the width, only the shift toward zero can help.
-- All sums are exact and the doubled column has the parity of the row.
function X.planner_wdistance(m,aq,ar,bq,br,width)
    if aq >= 2147483648 then aq = aq - 4294967296 end
    if ar >= 2147483648 then ar = ar - 4294967296 end
    if bq >= 2147483648 then bq = bq - 4294967296 end
    if br >= 2147483648 then br = br - 4294967296 end
    if width >= 2147483648 then width = 4294967296 - width end
    local rows = ar - br
    local across = (aq - bq) * 2 + rows
    if rows < 0 then rows = -rows end
    if across < 0 then across = -across end
    if across > width then
        across = across - 2 * width
        if across < 0 then across = -across end
    end
    if across <= rows then return rows end
    return (rows + across) * 0.5 % 4294967296
end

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

    -- civvis_orders::embedded::is_utf8(request, length). A string is searched in
    -- one call of the game's own code, so look at the request as it was sent and
    -- only step through what is not ASCII. Anything else goes to the original.
    function X.is_utf8(ordinary)
        local find, byte = string.find, string.byte
        return function(m,a,n)
            local text = m.sent
            m.sent = false
            if not text or a~=m.sent_at or n~=#text then return ordinary(m,a,n) end
            local from, last = 1, 0
            while true do
                from, last = find(text,"[\128-\255]+",last+1)
                if not from then return 1 end
                while from<=last do
                    local b, c, d, e = byte(text,from,from+3)
                    local low, high, more = 128, 191, 1
                    if b<194 or b>244 then return 0 end
                    if b==224 then low=160 elseif b==237 then high=159
                    elseif b==240 then low=144 elseif b==244 then high=143 end
                    if b>=240 then more=3 elseif b>=224 then more=2 end
                    -- There is no byte behind the end, and an ASCII one is too low.
                    if not c or c<low or c>high
                        or more>1 and (not d or d<128 or d>191)
                        or more>2 and (not e or e<128 or e>191) then return 0 end
                    from = from+more+1
                end
            end
        end
    end

    -- embedded_search::line_break has the same Option<usize> result.
    function X.line_break(m,out,a,n)
        X.memchr(m,out,10,a,n)
    end

    -- memchr::memmem's search (out: *mut Option<usize>, searcher, its state,
    -- haystack, length, needle, its length). Names often share a prefix.
    -- Check both ends before comparing every word in between.
    local function same(m,a,b,n,head,tail)
        local load32 = M.load32
        if load32(m,a)~=head or load32(m,a+n-4)~=tail then return false end
        for i=4,n-5,4 do
            if load32(m,a+i)~=load32(m,b+i) then return false end
        end
        return true
    end
    function X.memmem(m,out,searcher,state,a,n,b,k)
        local o, last = out/4, a+n-k
        if k<6 then
            local load8 = M.load8
            -- JSON has a quotation mark every few bytes. Look for what follows it.
            local skip = k>1 and load8(m,b)==34 and 1 or 0
            local byte = load8(m,b+skip)
            local p, work = a, 0
            while p<=last do
                X.memchr(m,out,byte,p+skip,last-p+1)
                if m[o]==0 then return end
                local far = m[o+1]
                p = p+far
                local i = 0
                while i<k and load8(m,p+i)==load8(m,b+i) do i=i+1 end
                if i>=k then m[o+1]=p-a return end
                p = p+1
                -- `memchr` counts its work only in long runs. From one near miss
                -- to the next is mostly a short one, so add those up here: `"gp"`
                -- searched a whole game's log without a pause, 33 ms on an M5 Max.
                work = work+8
                if far<2048 then work = work+far/8 end
                if work>=256 then M.step(m,work) work = 0 end
            end
            m[o] = 0
            return
        end
        -- Keep the original grid of 512-word blocks. The first word
        -- begins at or after the start of the last seven bytes.
        local i = a+(k>6 and k-7 or 0)
        i = (i+(-i)%4)/4
        local stop = a+n+(k==6 and 3 or 0)
        stop = (stop-stop%4)/4
        if i>=stop then m[o]=0 return end
        local load32 = M.load32
        local head, tail = load32(m,b), load32(m,b+k-4)
        if k==6 then
            -- Six bytes may split into two threes. In all four alignments
            -- the low three bytes can rule a word out in one lookup.
            local mid, low = load32(m,b+1), (tail-tail%256)/256
            local want = {[head%16777216]=true, [mid%16777216]=true,
                [tail%16777216]=true, [low]=true}
            while i<stop do
                local pause = i+512
                if pause>stop then pause=stop end
                for j=i,pause-1 do
                    local u = m[j]
                    if want[u%16777216] then
                        -- Try all four alignments in order of start.
                        local p, offset = 4*j
                        if u%16777216==low and p-3>=a and p-3<=last and load32(m,p-3)==head then
                            offset = 3
                        elseif u==tail and p-2>=a and p-2<=last and load32(m,p-2)==head then
                            offset = 2
                        elseif u==mid and p-1>=a and p-1<=last
                                and load32(m,p-1)==head and load32(m,p+1)==tail then
                            offset = 1
                        elseif u==head and p<=last and load32(m,p+2)==tail then
                            offset = 0
                        end
                        if offset then m[o]=1 m[o+1]=p-offset-a return end
                    end
                end
                M.step(m,(pause-i)/4)
                i = pause
            end
            m[o] = 0
            return
        end
        -- Seven bytes always hold one aligned word, eleven hold two
        -- and nineteen hold four. Look up just the first word of each
        -- group. Each extra word adds four possible starts to check.
        local stride = 1
        if n-k>=512 then
            if k>=19 then stride=4
            elseif k>=11 then stride=2 end
        end
        local start = k-3-4*stride
        local want, prior = {}, nil
        for s=start,k-4 do
            local word = s==k-4 and tail or load32(m,b+s)
            local prev = want[word]
            if prev then
                prior = prior or {}
                prior[s] = prev
            end
            want[word] = s
        end
        -- With a repeated word in the key, stick to its last seven bytes.
        -- Do the same if the extra offsets give two false hits within
        -- eight words. A single shared prefix can occur in a long log.
        if prior then stride,start = 1,k-7 end
        local near = -1
        while i<stop do
            local pause = i+512
            if pause>stop then pause=stop end
            local from = i
            repeat
                local first = from
                from = nil
                for j=first,pause-1,stride do
                    local s = want[m[j]]
                    if s and s>=start then
                        repeat
                            -- The largest offset gives the earliest start.
                            local p = j*4-s
                            if p>=a and p<=last and same(m,p,b,k,head,tail) then
                                m[o]=1 m[o+1]=p-a
                                return
                            end
                            if s<k-7 then
                                -- Finish this group, then change stride at the next.
                                if j<=near then from,stride,start = j+stride,1,k-7 end
                                near = j+8
                            end
                            s = prior and prior[s]
                        until not s or s<start
                        if from then break end
                    end
                end
            until not from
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

    -- memcmp returns the signed difference of the first unequal bytes,
    -- low byte first. The lower bytes cancel in each wider subtraction.
    local shift = {256,65536,16777216}
    -- Most inputs start on a word boundary. Only look up a shift
    -- for a pointer that starts partway through a word.
    function X.memcmp(m,a,b,n)
        if n==0 or a==b then return 0 end
        local ra,rb = a%4,b%4
        if ra==0 and rb==0 then
            local i,j = a*0.25,b*0.25
            while n>=4 do
                local x,y = m[i],m[j]
                if x~=y then
                    local d = x%256-y%256
                    if d~=0 then return d%4294967296 end
                    d = x%65536-y%65536
                    if d~=0 then return (d/256)%4294967296 end
                    d = x%16777216-y%16777216
                    if d~=0 then return (d/65536)%4294967296 end
                    return ((x-y)/16777216)%4294967296
                end
                i,j,n = i+1,j+1,n-4
            end
            if n==0 then return 0 end
            local x,y = m[i],m[j]
            if x==y then return 0 end
            local d = x%256-y%256
            if d~=0 or n==1 then return d%4294967296 end
            d = x%65536-y%65536
            if d~=0 or n==2 then return (d/256)%4294967296 end
            return ((x%16777216-y%16777216)/65536)%4294967296
        end
        local sa,sb
        if ra~=0 then
            a = a-ra
            sa = shift[ra]
        end
        if rb~=0 then
            b = b-rb
            sb = shift[rb]
        end
        a = a/4
        b = b/4
        while n>0 do
            local x,y = m[a],m[b]
            if sa then
                x = (x-x%sa)/sa
                if n+ra>4 then x=x+m[a+1]%sa*(4294967296/sa) end
            end
            if sb then
                y = (y-y%sb)/sb
                if n+rb>4 then y=y+m[b+1]%sb*(4294967296/sb) end
            end
            if x~=y then
                local d = x%256-y%256
                if d~=0 or n==1 then return d%4294967296 end
                d = x%65536-y%65536
                if d~=0 or n==2 then return (d/256)%4294967296 end
                d = x%16777216-y%16777216
                if d~=0 or n==3 then return (d/65536)%4294967296 end
                return ((x-y)/16777216)%4294967296
            end
            a=a+1
            b=b+1
            n=n-4
        end
        return 0
    end

    -- specmap::same_bytes(a, its length, b, its length): are the texts equal?
    function X.same_bytes(m,a,n,b,k)
        if n~=k then return 0 end
        if n==0 or a==b then return 1 end
        if a%4+b%4>0 then return X.memcmp(m,a,b,n)==0 and 1 or 0 end
        a, b = a*0.25, b*0.25
        while n>=16 do
            if m[a]~=m[b] or m[a+1]~=m[b+1] or m[a+2]~=m[b+2] or m[a+3]~=m[b+3] then return 0 end
            a, b, n = a+4, b+4, n-16
        end
        while n>=4 do
            if m[a]~=m[b] then return 0 end
            a, b, n = a+1, b+1, n-4
        end
        return (n==0 or (m[a]-m[b])%shift[n]==0) and 1 or 0
    end

    -- The C library's roundf: to the nearest whole number, halves away from
    -- zero. The sum is exact, since a float has less than half a double's digits.
    local floor = math.floor
    function X.roundf(m,x)
        if x>0 then return floor(x+0.5) end
        if x<0 then return -floor(0.5-x) end
        return x                -- both zeros and what is no number
    end

    -- serde_json's SliceRead::skip_to_escape(&mut self, forbid_control).
    -- self is the slice's address, its length and the index to move on. The
    -- compiler drops the second argument when every caller forbids controls.
    local stops = {[34]=true, [92]=true}
    local strict = {[34]=true, [92]=true}
    for i=0,31 do strict[i]=true end
    -- Which halves of a word hold two bytes to pass over. Text repeats the
    -- same few thousand pairs, so each is looked at once.
    local loose, tight = {}, {}
    local function passes(known,stop,pair)
        local c = pair%256
        local ok = not (stop[c] or stop[(pair-c)/256])
        known[pair] = ok
        return ok
    end
    function X.skip_to_escape(m,self,control)
        local at = self/4
        local base = m[at]
        local a, last = base+m[at+2], base+m[at+1]
        local stop, known = strict, tight
        if control and control%2==0 then stop, known = stops, loose end
        local t = a%4
        if t~=0 and a<last then
            local u = m[(a-t)/4]
            u = (u-u%shift[t])/shift[t]
            repeat
                local c = u%256
                if stop[c] then m[at+2]=a-base return end
                u = (u-c)/256
                a, t = a+1, t+1
            until t==4 or a==last
        end
        if a<last then
            local i, ends = a/4, (last-last%4)/4
            local found
            while i<ends and not found do
                -- A run without yielding is short enough for a slice.
                local pause = i+512
                if pause>ends then pause=ends end
                local first = i
                while i<pause do
                    local u = m[i]
                    local low = u%65536
                    local high = (u-low)/65536
                    if not (known[low] and known[high])
                            and not (passes(known,stop,low) and passes(known,stop,high)) then
                        found = true
                        break
                    end
                    i = i+1
                end
                M.step(m,(i-first)/2)
            end
            a = i*4
            if a<last then
                -- The byte that ends the text, or the last of the slice.
                local u = m[i]
                repeat
                    local c = u%256
                    if stop[c] then break end
                    u = (u-c)/256
                    a = a+1
                until a==last
            end
        end
        m[at+2] = a-base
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
end
