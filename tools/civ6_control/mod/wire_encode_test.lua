-- Exercise the shipped native encoder, comparing both event paths to the
-- old escape order and to the exact byte contracts for small records.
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
	return '"' .. s:gsub("\n", "\\n"):gsub("\r", "\\r"):gsub("\t", "\\t") .. '"';
end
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
print("native wire encoding tests passed");
