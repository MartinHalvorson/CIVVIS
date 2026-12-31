-- mirror::json_tape::lay(text, bytes, tape, words, names, bytes): the tokens
-- of a JSON object as words, by the rules written there. The string library
-- finds a whole name or number in one call, where the compiled form looks at
-- every byte. Zero for a text that is no such object, or does not fit.
do
    local byte, char, find, gmatch, sub = string.byte, string.char, string.find, string.gmatch, string.sub
    local ceil, tonumber = math.ceil, tonumber
    local atoms = {["true"]=24,["false"]=16,["null"]=8}
    local function text(m,a,n)
        local skip = a%4
        local first, stop = (a-skip)/4, ceil((a+n)/4)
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
    local masks = {256, 65536, 16777216}
    local function same_words(m,at,words,nwords,mask,tail)
        if mask and m[at+nwords]%mask~=tail then return false end
        for i=1,nwords do
            if m[at+i-1]~=words[i] then return false end
        end
        return true
    end
    local function save_words(m,at,words,from_word,size)
        local rem = size%4
        local nwords = (size-rem)*0.25
        for i=from_word,nwords do
            words[i] = m[at+i-1]
        end
        for i=nwords+1,#words do
            words[i] = nil
        end
        local mask = masks[rem]
        return nwords, mask, mask and m[at+nwords]%mask or 0
    end
    local kept = setmetatable({}, {__mode="k"})
    function X.json_tape(m,a,n,tape,room,names,size)
        local s = text(m,a,n)
        local first = tape/4
        local top, o = first+room, first+1
        -- The number of each name, and where the new ones were found first.
        -- A match appends new field names onto one dictionary from row to row.
        local entry = kept[m]
        local aligned = names%4==0
        local dict_at = aligned and names*0.25 or nil
        local base, known
        if entry and aligned and entry.ptr==names and entry.size==size
                and same_words(m,dict_at,entry.words,entry.nwords,entry.mask,entry.tail) then
            base, known = entry.base, entry.known
        elseif entry and aligned and entry.ptr==names and size>entry.size and entry.quoted
                and same_words(m,dict_at,entry.words,entry.nwords,entry.mask,entry.tail) then
            local added = text(m,names+entry.size,size-entry.size)
            base, known = entry.base, entry.known
            for name in gmatch(added,'([^"]*)"') do
                base[name] = known
                known = known+1
            end
            local nwords, mask, tail = save_words(m,dict_at,entry.words,entry.nwords+1,size)
            entry.size, entry.known = size, known
            entry.nwords, entry.mask, entry.tail = nwords, mask, tail
            entry.quoted, entry.raw = byte(added,#added)==34, nil
        else
            local raw = size>0 and text(m,names,size) or ""
            if entry and entry.raw==raw then
                base, known = entry.base, entry.known
            elseif entry and entry.raw and #raw>#entry.raw
                    and (#entry.raw==0 or byte(entry.raw,#entry.raw)==34)
                    and sub(raw,1,#entry.raw)==entry.raw then
                base, known = entry.base, entry.known
                for name in gmatch(sub(raw,#entry.raw+1),'([^"]*)"') do
                    base[name] = known
                    known = known+1
                end
                entry.raw, entry.known = raw, known
            else
                base, known = {}, 0
                for name in gmatch(raw,'([^"]*)"') do
                    base[name] = known
                    known = known+1
                end
                entry = {raw=raw, base=base, known=known}
                kept[m] = entry
            end
            if aligned then
                local words = entry.words or {}
                local nwords, mask, tail = save_words(m,dict_at,words,1,size)
                entry.ptr, entry.size, entry.words = names, size, words
                entry.nwords, entry.mask, entry.tail = nwords, mask, tail
                entry.quoted = size==0 or byte(raw,#raw)==34
            else
                entry.ptr = nil
            end
        end
        local extra, from, length, count = nil, {}, {}, 0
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
                local id = base[key] or (extra and extra[key])
                if not id then
                    id = known+count
                    count = count+1
                    if not extra then extra = {} end
                    extra[key], from[count], length[count] = id, p, #key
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
