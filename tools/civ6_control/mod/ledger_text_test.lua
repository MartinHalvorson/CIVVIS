-- A ledger the host wrote in the player's language is cut between characters.
-- Cut inside one, the line is no UTF-8 any more, and the engine reads no board
-- from it. Run: lua5.1 tools/civ6_control/mod/ledger_text_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local source = assert(io.open(here .. "/CivvisControlAgent.lua")):read("*a")
local ledger = assert(source:match("(CivvisK%.ledgerText = function%(text, most%).-\nend;)"))
CivvisK = {}
assert(loadstring(ledger))()
local cut = CivvisK.ledgerText

-- The length of each character, or nil for bytes that are no UTF-8.
local function characters(text)
	local ends, at = { [0] = true }, 1
	while at <= #text do
		local lead = text:byte(at)
		local size = lead < 128 and 1 or lead >= 194 and lead < 224 and 2 or lead >= 224 and lead < 240 and 3
			or lead >= 240 and lead < 245 and 4
		if not size or at + size - 1 > #text then return nil end
		for i = at + 1, at + size - 1 do
			local more = text:byte(i)
			if more < 128 or more > 191 then return nil end
		end
		at = at + size
		ends[at - 1] = true
	end
	return ends
end
assert(characters("Aй中😀") and not characters("中" .. string.char(0xE4)))

-- As the city panel says it in some of the game's languages. "à" and "х" end in
-- bytes that count as blanks in a C locale (0xA0, 0x85).
local texts = {
	"+12 from Buildings\n+4.5 from Worked Tiles",
	"来自建筑+12\n来自已开发单元格+4.5",
	"建造物から+12\n活用中のタイルから+4.5",
	"건물에서 +12\n작업 중인 타일에서 +4.5",
	"+12 от построек\n+4,5 от обрабатываемых клеток, всех",
	"+12 z budynków\n+4,5 z użytkowanych pól",
	"+12 dalle strutture\n+4,5 dalle caselle della città",
	"😀 and 中 and é",
}
for _, text in ipairs(texts) do
	local ends = assert(characters(text))
	for most = 0, #text + 3 do
		local got = cut(text, most)
		assert(characters(got), "cut inside a character: " .. text .. " at " .. most)
		assert(#got <= most and text:sub(1, #got) == got)
		-- No shorter than it has to be.
		for i = #got + 1, math.min(most, #text) do assert(not ends[i], "cut too much: " .. text .. " at " .. most) end
	end
	assert(cut("  \t" .. text .. "\n ", 1000) == text, "only blanks are trimmed: " .. text)
end

assert(cut("[ICON_Food] +3  from [ICON_CITY]Rome[NEWLINE]-1\tfrom Citizens[NEWLINE]", 400) == "+3 from Rome\n-1 from Citizens")
assert(cut(nil, 400) == nil and cut("", 400) == "" and cut(12, 400) == "12")
-- Bytes that are no text at all still end.
assert(cut(string.rep(string.char(160), 9), 4) == "")
assert(select("#", cut("some text", 4)) == 1)

-- No other text is cut at a count of bytes on its way to the engine: the ones
-- left are Lua's own error messages, which are English.
local left = 0
for line in source:gmatch("[^\n]*:sub%(1, %d%d+%)[^\n]*") do
	left = left + 1
	assert(line:find("tostring", 1, true) or line:find('kind == "string"', 1, true), line)
end
assert(left > 0)
print("ledger_text_test: ok")
