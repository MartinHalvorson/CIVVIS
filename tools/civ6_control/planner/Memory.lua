-- Little-endian wasm32 memory indexed by four-byte word. Each seat
-- overlays its own changes on immutable initial data. Unwritten words are zero.
do
    local floor, byte, char, concat = math.floor, string.byte, string.char, table.concat
    local base = { size=initial, limit=initial*65536 }
    local function trap() error("planner memory out of bounds") end

    local defaults = {__index=base}
    function M.new()
        return setmetatable({size=initial, limit=initial*65536, fuel=1024},defaults)
    end

    function M.grow(m,n)
        local old = m.size
        if n > maximum-old then return 4294967295 end
        m.size, m.limit = old+n, (old+n)*65536
        return old
    end

    local shift = {[0]=1,256,65536,16777216}
    local function u8(m,a)
        if a>=m.limit then trap() end
        return floor((m[floor(a/4)] or 0)/shift[a%4])%256
    end
    local function set8(m,a,v)
        if a>=m.limit then trap() end
        local k, x = shift[a%4], (m[floor(a/4)] or 0)
        m[floor(a/4)] = x + (v%256 - floor(x/k)%256)*k
    end
    local function u16(m,a)
        if a+2>m.limit then trap() end
        if a%4==3 then return u8(m,a)+256*u8(m,a+1) end
        return floor((m[floor(a/4)] or 0)/shift[a%4])%65536
    end
    local function set16(m,a,v)
        if a+2>m.limit then trap() end
        if a%4==3 then
            set8(m,a,v)
            set8(m,a+1,floor(v/256))
        else
            local k, x = shift[a%4], (m[floor(a/4)] or 0)
            m[floor(a/4)] = x + (v%65536 - floor(x/k)%65536)*k
        end
    end
    local function u32(m,a)
        if a+4>m.limit then trap() end
        local i = a/4
        if i%1==0 then return m[i] or 0 end
        i = floor(i)
        local k = shift[a%4]
        return floor((m[i] or 0)/k)+((m[i+1] or 0)%k)*(4294967296/k)
    end
    local function set32(m,a,v)
        if a+4>m.limit then trap() end
        if a%4==0 then m[a/4]=v; return end
        local k, i = shift[a%4],floor(a/4)
        local top = 4294967296/k
        m[i] = (m[i] or 0)%k+(v%top)*k
        local x = m[i+1] or 0
        m[i+1] = x-x%k+floor(v/top)
    end
    local function u64(m,a)
        return N.i64(u32(m,a),u32(m,a+4))
    end
    local function set64(m,a,v)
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
            local size = math.min(floor(n/4),1024)
            local off = a/4
            for i=off,off+size-1 do m[i]=x end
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
            local a,b,step = 0,n/4-1,1
            if d>s and d<s+n then a,b,step=b,a,-1 end
            d,s=d/4,s/4
            for i=a,b,step do
                m[d+i]=m[s+i] or 0
                if i%1024==1023 then M.step(m,1024) end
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

    function M.write(m,a,s)
        if a+#s>m.limit then trap() end
        local i=1
        while i+3<=#s do
            local b,c,d,e=byte(s,i,i+3)
            set32(m,a,b+c*256+d*65536+e*16777216)
            a,i=a+4,i+4
            if i%4096==1 and m~=base then M.step(m,1024) end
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
