-- The live tree export keeps order, sentinels and one ownership read per row.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local helper = assert(source:match("%-%- BEGIN single rival research walk(.-)%-%- END single rival research walk"))
local env = setmetatable({
	CivvisK = {},
	try = function(fn, fallback)
		local ok, value = pcall(fn)
		if ok then return value end
		return fallback
	end,
}, {__index = _G})
setfenv(assert(loadstring(helper)), env)()
local read = env.CivvisK.readRivalTree
local catalog = {
	{Index = 9, TechnologyType = "TECH_WRITING"},
	{Index = 2, TechnologyType = "TECH_ARCHERY"},
	{Index = 1, TechnologyType = "TECH_MINING"},
	{Index = 0}, -- An unnamed row can count, but does not add a wire name.
}
local civic = {
	{Index = 3, CivicType = "CIVIC_CODE_OF_LAWS"},
	{Index = 7, CivicType = "CIVIC_CRAFTSMANSHIP"},
}
local function rows(catalogue)
	return function()
		local n = 0
		return function()
			n = n + 1
			return catalogue[n]
		end
	end
end
local calls = {}
local owners = {
	HasTech = function(_, id)
		assert(not calls[id], "second ownership read")
		calls[id] = true
		return id ~= 2
	end,
}
local seat = {
	GetTechs = function() return owners end,
	GetCulture = function() return {HasCivic = function() return false end} end,
}
local techs = read(seat, "GetTechs", rows(catalog), "HasTech", "TechnologyType")
assert(techs.count == 3 and #techs.names == 2)
assert(techs.names[1] == "TECH_WRITING" and techs.names[2] == "TECH_MINING")
assert(calls[9] and calls[2] and calls[1] and calls[0])
local civics = read(seat, "GetCulture", rows(civic), "HasCivic", "CivicType")
assert(civics.count == 0 and #civics.names == 0)
seat.GetTechs = function() return nil end
assert(read(seat, "GetTechs", rows(catalog), "HasTech", "TechnologyType") == nil)
seat.GetTechs = function() return {HasTech = function() error("unreadable") end} end
assert(read(seat, "GetTechs", rows(catalog), "HasTech", "TechnologyType") == nil)
assert(read(seat, "GetCulture", rows(civic), "HasCivic", "CivicType").count == 0)

assert(source:find("techs = theirTechs ~= nil and theirTechs.count or -1",1,true))
assert(source:find("civics = theirCivics ~= nil and theirCivics.count or -1",1,true))
assert(source:find("tech_names = theirTechs ~= nil and theirTechs.names or nil",1,true))
assert(source:find("civic_names = theirCivics ~= nil and theirCivics.names or nil",1,true))
print("single rival research walk checks passed")
