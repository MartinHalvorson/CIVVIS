local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local block = assert(source:match('(CivvisTiles.lakeState = function.-)\n\tlocal known = CivvisTiles.known;'))
local env = setmetatable({CivvisTiles={},
    try=function(fn, fallback) local ok,v=pcall(fn); if ok then return v end; return fallback end}, {__index=_G})
local chunk=assert(loadstring(block));setfenv(chunk,env);chunk()
local lake = env.CivvisTiles.lakeState
assert(lake({IsLake=function() return true end})==true)
assert(lake({IsLake=function() return false end})==false)
assert(lake({})==nil, "an unavailable API must not invent a lake")
assert(lake({IsLake=function() error("not ready") end})==nil)
-- The production signature and payload are exercised in tile_export_reads_test.lua.
print("native lake identity export checks passed")
