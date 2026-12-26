-- Little-endian wasm32 memory. Use one table per 64 KiB page so Lua 5.1
-- stores dense regions as arrays even when a seat first writes far above
-- the stack. Each seat overlays the same initial pages. An unwritten word
-- is zero. A stored zero masks a nonzero word in the shared image.
do
    local floor, byte, char, concat = math.floor, string.byte, string.char, table.concat
    local base = { size=initial, limit=initial*65536 }
    local function trap() error("planner memory out of bounds") end

    local defaults = {}
    for i=0,initial-1 do
        base[i]={}
        defaults[i]={__index=base[i]}
    end
    function M.new()
        local m={size=initial,limit=initial*65536,fuel=1024}
        for i=0,initial-1 do m[i]=setmetatable({},defaults[i]) end
        return m
    end
    function M.grow(m,n)
        local old=m.size
        if n>maximum-old then return 4294967295 end
        for i=old,old+n-1 do m[i]={} end
        m.size, m.limit=old+n,(old+n)*65536
        return old
    end
    local shift={[0]=1,256,65536,16777216}
    -- Numeric keys exist exactly for allocated pages, so looking one up
    -- bounds-checks any access that fits entirely on it. For split stores,
    -- check the end address before changing the first word.
    local function u8(m,a)
        local off=a%65536
        local page=m[(a-off)/65536]
        if not page then trap() end
        local rem=off%4
        local word=page[(off-rem)/4] or 0
        return floor(word/shift[rem])%256
    end
    local function set8(m,a,v)
        local i=a%65536
        local page=m[(a-i)/65536]
        if not page then trap() end
        local rem=i%4
        local key=(i-rem)/4
        local k,x=shift[rem], page[key] or 0
        page[key]=x+(v%256-floor(x/k)%256)*k
    end
    local function u16(m,a)
        if a+2>m.limit then trap() end
        local i=a%65536
        local rem=i%4
        if rem==3 then return u8(m,a)+256*u8(m,a+1) end
        local word=m[(a-i)/65536][(i-rem)/4] or 0
        if rem==0 then return word%65536 end
        return floor(word/shift[rem])%65536
    end
    local function set16(m,a,v)
        if a+2>m.limit then trap() end
        local i=a%65536
        local rem=i%4
        if rem==3 then set8(m,a,v); set8(m,a+1,floor(v/256)); return end
        local key=(i-rem)/4
        local page=m[(a-i)/65536]
        local k,x=shift[rem],page[key] or 0
        page[key]=x+(v%65536-floor(x/k)%65536)*k
    end
    -- Only an unaligned word can straddle two pages. In that case the
    -- upper bytes come from word zero of the following page.
    local function u32(m,a)
        local off=a%65536
        local page=m[(a-off)/65536]
        if not page then trap() end
        if off%4==0 then return page[off/4] or 0 end
        if a+4>m.limit then trap() end
        local i=floor(off/4)
        local k=shift[off%4]
        local next_word=i==16383 and (m[(a-off)/65536+1][0] or 0) or (page[i+1] or 0)
        return floor((page[i] or 0)/k)+(next_word%k)*(4294967296/k)
    end
    local function set32(m,a,v)
        local off=a%65536
        local page=m[(a-off)/65536]
        if not page then trap() end
        if off%4==0 then page[off/4]=v; return end
        if a+4>m.limit then trap() end
        local i=floor(off/4)
        local k=shift[off%4]
        local top=4294967296/k
        page[i]=(page[i] or 0)%k+(v%top)*k
        i=i+1
        if i==16384 then page,i=m[(a-off)/65536+1],0 end
        local x=page[i] or 0
        page[i]=x-x%k+floor(v/top)
    end
    -- Keep the aligned path on a single page for wide loads and stores.
    local function u64(m,a)
        local off=a%65536
        if off%4==0 and off<65532 then
            local page=m[(a-off)/65536]
            if not page then trap() end
            local i=off/4
            return N.i64(page[i] or 0,page[i+1] or 0)
        end
        return N.i64(u32(m,a),u32(m,a+4))
    end
    local function set64(m,a,v)
        local off=a%65536
        if off%4==0 and off<65532 then
            local page=m[(a-off)/65536]
            if not page then trap() end
            local i=off/4
            page[i],page[i+1]=N.words(v)
            return
        end
        if a+8>m.limit then trap() end
        set32(m,a,N.lo(v))
        set32(m,a+4,N.hi(v))
    end

    M.i32_load8_u, M.i32_load16_u, M.i32_load = u8, u16, u32
    M.i64_load8_u, M.i64_load16_u, M.i64_load32_u, M.i64_load = u8, u16, u32, u64
    function M.i32_load8_s(m,a) return N.i32_extend8_s(u8(m,a)) end
    function M.i32_load16_s(m,a) return N.i32_extend16_s(u16(m,a)) end
    function M.i64_load8_s(m,a) return N.i64_extend8_s(u8(m,a)) end
    function M.i64_load16_s(m,a) return N.i64_extend16_s(u16(m,a)) end
    function M.i64_load32_s(m,a) return N.i64_extend_i32_s(u32(m,a)) end
    function M.f32_load(m,a) return N.f32_reinterpret_i32(u32(m,a)) end
    function M.f64_load(m,a) return N.f64_reinterpret_i64(u64(m,a)) end
    M.i32_store8, M.i32_store16, M.i32_store = set8, set16, set32
    M.i64_store = set64
    function M.i64_store8(m,a,v) set8(m,a,N.lo(v)) end
    function M.i64_store16(m,a,v) set16(m,a,N.lo(v)) end
    function M.i64_store32(m,a,v) set32(m,a,N.lo(v)) end
    function M.f32_store(m,a,v) set32(m,a,N.i32_reinterpret_f32(v)) end
    function M.f64_store(m,a,v) set64(m,a,N.i64_reinterpret_f64(v)) end

    function M.fill(m,a,v,n)
        if a+n>m.limit then trap() end
        local x = (v%256)*16843009
        while n>0 and a%4~=0 do
            set8(m,a,v)
            n,a=n-1,a+1
        end
        while n>=4 do
            local off = (a%65536)/4
            local size = math.min(floor(n/4),1024,16384-off)
            local page=m[floor(a/65536)]
            for i=off,off+size-1 do page[i]=x end
            n,a=n-4*size,a+4*size
            M.step(m,size)
        end
        for i=a,a+n-1 do set8(m,i,v) end
    end

    function M.copy(m,d,s,n)
        if d+n>m.limit or s+n>m.limit then trap() end
        if d==s or n==0 then return end
        -- Read a whole word before storing it, even for overlapping slices.
        if d%4==0 and s%4==0 and n%4==0 then
            local backwards = d>s and d<s+n
            d,s,n = d/4,s/4,n/4
            if backwards then d,s = d+n-1,s+n-1 end
            local copied=0
            while n>0 do
                local to,from = m[floor(d/16384)],m[floor(s/16384)]
                local dst,src = d%16384,s%16384
                local size
                if backwards then
                    size = math.min(n,1024,dst+1,src+1)
                    for i=0,size-1 do to[dst-i]=from[src-i] or 0 end
                    d,s = d-size,s-size
                else
                    size = math.min(n,1024,16384-dst,16384-src)
                    for i=0,size-1 do to[dst+i]=from[src+i] or 0 end
                    d,s = d+size,s+size
                end
                n=n-size
                copied=copied+size
                if copied>=1024 then
                    M.step(m,1024)
                    copied=copied-1024
                end
            end
        elseif d>s and d<s+n then
            while n>=4 do
                n=n-4
                set32(m,d+n,u32(m,s+n))
                if n%4096<4 then M.step(m,1024) end
            end
            for i=n-1,0,-1 do set8(m,d+i,u8(m,s+i)) end
        else
            local i=0
            while i+4<=n do
                set32(m,d+i,u32(m,s+i))
                i=i+4
                if i%4096==0 then M.step(m,1024) end
            end
            for j=i,n-1 do set8(m,d+j,u8(m,s+j)) end
        end
    end

    -- The input and the initial image arrive as strings. Convert aligned
    -- words directly into one page at a time after any leading bytes.
    function M.write(m,a,s)
        if a+#s>m.limit then trap() end
        local i=1
        while i<=#s and a%4~=0 do
            set8(m,a,byte(s,i))
            i,a=i+1,a+1
        end
        while i+3<=#s do
            local page=m[floor(a/65536)]
            local off=(a%65536)/4
            local size=math.min(floor((#s-i+1)/4),1024,16384-off)
            for j=off,off+size-1 do
                local b,c,d,e=byte(s,i,i+3)
                page[j]=b+c*256+d*65536+e*16777216
                i=i+4
            end
            a=a+size*4
            if m~=base then M.step(m,size) end
        end
        for j=i,#s do set8(m,a+j-i,byte(s,j)) end
    end
    function M.init(a,s)
        M.write(base,a,s)
    end
    function M.read(m,a,n)
        if a+n>m.limit then trap() end
        local out,k={},0
        while n>=4 do
            local x=u32(m,a)
            k=k+1
            out[k]=char(x%256,floor(x/256)%256,floor(x/65536)%256,floor(x/16777216))
            n,a=n-4,a+4
            if k%1024==0 then M.step(m,1024) end
        end
        for i=1,n do out[k+i]=char(u8(m,a+i-1)) end
        return concat(out)
    end
end
