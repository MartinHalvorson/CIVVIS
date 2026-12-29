-- Exercise the shipped native encoder, comparing both event paths to one
-- escape at a time and to the exact byte contracts for small records.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local function stub()
	return setmetatable({}, {
		__index = function() return stub(); end,
		__call = function() return stub(); end,
		__newindex = function() end,
	});
end
setmetatable(_G, { __index = function() return stub(); end });
assert(loadfile(here .. "/CivvisControlAgent.lua"))();
local encode = assert(rawget(_G, "CivvisK").wireEncode);

local example = { z = { 1, -2, true, false, "Civ" }, a = "\t\"\r\n\\" };
local expected = '{"a":"\\t\\"\\r\\n\\\\","z":[1,-2,true,false,"Civ"]}';
assert(encode(example) == expected);
assert(encode(example, {}) == expected);
assert(encode({}) == "[]");
assert(encode(nil) == "null");

local function previousQuote(s)
	s = s:gsub("\\", "\\\\"):gsub('"', '\\"');
	s = s:gsub("\n", "\\n"):gsub("\r", "\\r"):gsub("\t", "\\t");
	-- JSON allows no other control character inside a string either.
	return '"' .. s:gsub("%c", function(c) return c < " " and string.format("\\u%04x", c:byte()) or nil; end) .. '"';
end
assert(encode("a\0b\31c\127") == '"a\\u0000b\\u001fc\127"');
-- Adjacent escape characters, previous-looking escape sequences, UTF-8 and
-- every byte the old wire permitted. A token must match when used as a key
-- and when several nested values share that key's spelling.
local bytes = {};
for i = 0, 255 do bytes[#bytes + 1] = string.char(i); end
local cases = {
	"",
	'"\n\r\t\\\t"\\\\',
	"literal\\n\\r\\t",
	"Σπάρτη — Wak Kab’nal",
	table.concat(bytes),
	table.concat(bytes):reverse(),
};
for _, s in ipairs(cases) do
	local token = previousQuote(s);
	local memo = {};
	assert(encode(s) == token);
	assert(encode(s, memo) == token);
	local nested = { [s] = { s, { [s] = s } } };
	local want = "{" .. token .. ":[" .. token .. ",{" .. token .. ":" .. token .. "}]}";
	assert(encode(nested) == want);
	assert(encode(nested, memo) == want);
	assert(memo[s] == token);
end

example.a = "next board";
assert(encode(example, {}) == '{"a":"next board","z":[1,-2,true,false,"Civ"]}');

-- Preserve the original encoding contract, including the numeric-key
-- fallback for a sparse table and the array spelling of an empty table.
local function original(v)
	local t = type(v);
	if v == nil then return "null"; end
	if t == "boolean" then return v and "true" or "false"; end
	if t == "number" then
		if v == math.floor(v) and v == v and v ~= math.huge and v ~= -math.huge then
			return string.format("%d", v);
		end
		-- No reader of JSON takes "inf" or "nan": one of them costs the board.
		if v ~= v or v == math.huge or v == -math.huge then return "null"; end
		return string.format("%.6g", v);
	end
	if t == "string" then return previousQuote(v); end
	if t ~= "table" then return '"<' .. t .. '>"'; end
	local keys, parts = {}, {};
	for k in pairs(v) do keys[#keys + 1] = tostring(k); end
	if #keys == #v then
		for i = 1, #v do parts[i] = original(v[i]); end
		return "[" .. table.concat(parts, ",") .. "]";
	end
	table.sort(keys);
	for i, k in ipairs(keys) do parts[i] = previousQuote(k) .. ":" .. original(v[k]); end
	return "{" .. table.concat(parts, ",") .. "}";
end
local function same(v)
	local expected = original(v);
	assert(encode(v) == expected);
	assert(encode(v, {}) == expected);
end

-- Same-width rows with different names, missing keys supplied by a
-- metatable, repeated false values and colliding key spellings.
same({
	{x=0, y=1}, {y=-1, x=false}, {y=true, x="true"},
	setmetatable({x=1, z=3}, {__index={y=9}}),
	{[0]=2, ["0"]="zero"}, {["0"]=false, first="1"},
	{first=0, ["0"]="0"}, {true, "true", false, "false"},
	{0, 1, 0/0, -0.0, 1.25, -3.4e-7, -math.huge, math.huge, -1234567},
	{["\n"]=true, ['"']=false}, {['"']=true, ["\n"]=false},
});

-- Alternating equal-width records should only sort each set of keys
-- once. These names are ordinary fields even when the cache uses them.
local a = {root=0, left=false, prefix="same"};
local b = {root=1, left=true, ["prefix\0"]="other"};
local alternating = {a, b, a, b, a, b};
local want = original(alternating);
local sort, sorts = table.sort, 0;
table.sort = function(keys) sorts = sorts + 1; return sort(keys); end
local actual = encode(alternating, {});
table.sort = sort;
assert(actual == want and sorts == 2, "alternating records sorted " .. sorts .. " times");

-- A shorter or longer path must still be exact, even after the cache
-- fills. Mixed keys retain the original string conversion and lookup.
local shapes = {a, {root=1}, b, {left=1, root=0}, {root=2, prefix=3, left=4, extra=5}};
for i = 1, 600 do shapes[#shapes + 1] = {root=0, ["k"..i]=false}; end
shapes[#shapes + 1] = {[true]=1, ["true"]=false, root=0};
shapes[#shapes + 1] = a;
shapes[#shapes + 1] = {root=3, left="now", prefix="changed"};
same(shapes);

-- A mod can put many fields on one record. Reuse that row too, but
-- reject a missing field even if a metatable can supply it.
local wide, changed = {}, {};
for i = 1, 80 do wide["column"..i], changed["column"..i] = i, false; end
changed.column80, changed.extra = nil, 81;
setmetatable(changed, {__index = wide});
same({wide, wide, changed, changed, wide});

-- Cross each side of an output buffer boundary, then cross many with
-- arrays of nested records. A short final chunk must have no stale tail.
local values = {};
for i = 1, 2047 do values[i] = i; end
-- A cached scalar immediately after the key at the flush boundary.
values[2048] = {x=0};
same(values);
for i = 2048, 2050 do
	values[i] = 0;
	same(values);
end
local board = { kind="state", cities={}, units={}, tiles={} };
for i = 1, 1200 do
	local row = {x=i, y=i%7, t="TERRAIN_GRASS", improved=false, resources={0, 1, -1}};
	if i % 11 == 0 then row.t=nil; row.feature="FEATURE_FOREST"; end
	if i % 7 == 0 then row.owned=true; end
	board.tiles[i] = row;
end
same(board);
board.tiles[1200].resources = {a=1, b=2};
same(board);
print("native wire encoding tests passed");
