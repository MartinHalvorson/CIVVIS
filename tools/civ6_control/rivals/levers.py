"""Levers of Civ VI's own AI, to be measured one by one in the real game.

`tools/civ6_ai_fix_screen.py` switches a random half of them on for each
computer seat and reads what each is worth. This is a test mod of its own: it
carries no planner, shares the trial build's mod ID (`rivals.TRIAL_ID`, so the
two are never installed together) and is never uploaded. What proves itself
here goes into `priorities.py`.

Lever `m` is not a list but an order. In 19 recorded science wins 16 winners
held all 77 technologies when they won, and the launches up to Mars rest on 55
(51% of the research cost). Straight there, at their own science per turn, four
winners could have started Mars 12 to 28 turns earlier than they did. So when a
seat is on an expensive technology those launches do not need, the script puts
it on the cheapest one they do. It orders only what the game lets the seat
research at that moment and shows it: the Future Era's prerequisites are drawn
for each game and hidden at first. A person makes the same choice on the same
screen; nothing is given.

A lever is on for a seat from its first turn to its last. Values use the units
of each native system, as in `priorities.py`: a per cent change of what the AI
thinks a yield is worth, not of the yield. The doses are two to four times what
Firaxis' own strategies use (their middle value is 20 for a yield and 50 for a
pseudo-yield), because the planner's lists, at Firaxis' size, moved nothing in
20 games.
"""

from __future__ import annotations

import hashlib

LEVERS: dict[str, tuple[str, dict[str, dict[str, int]]]] = {
    # One settling party at a time is the game's own limit.
    "a": ("second settling party", {"AiOperationTypes": {"OP_SETTLE": 1}}),
    # What a settling party bids for its Settler against everything else a city could build.
    "b": ("settlers bid higher", {
        "SettlementPreferences": {"SETTLEMENT_CITY_MINIMUM_VALUE": 100, "SETTLEMENT_CITY_VALUE_MULTIPLIER": 3},
        "PseudoYields": {"PSEUDOYIELD_UNIT_SETTLER": 100}}),
    "c": ("science first", {
        "Yields": {"YIELD_SCIENCE": 60}, "YieldSensitivities": {"YIELD_SCIENCE": 25},
        "PseudoYields": {"PSEUDOYIELD_GPP_SCIENTIST": 100, "PSEUDOYIELD_TECHNOLOGY": 50}}),
    "d": ("culture first", {
        "Yields": {"YIELD_CULTURE": 60}, "YieldSensitivities": {"YIELD_CULTURE": 25},
        "PseudoYields": {"PSEUDOYIELD_CIVIC": 50}}),
    "e": ("production first", {"Yields": {"YIELD_PRODUCTION": 60}}),
    "f": ("growth first", {"Yields": {"YIELD_FOOD": 60}}),
    "g": ("more improvements", {"PseudoYields": {"PSEUDOYIELD_IMPROVEMENT": 150}}),
    "h": ("more trade routes", {"PseudoYields": {"PSEUDOYIELD_UNIT_TRADE": 200}}),
    "i": ("more districts", {"PseudoYields": {"PSEUDOYIELD_DISTRICT": 150}}),
    "j": ("fewer wonders", {"PseudoYields": {"PSEUDOYIELD_WONDER": -80}}),
    "k": ("smaller army", {
        "PseudoYields": {"PSEUDOYIELD_UNIT_COMBAT": -50, "PSEUDOYIELD_STANDING_ARMY_NUMBER": -50,
                         "PSEUDOYIELD_STANDING_ARMY_VALUE": -50}}),
    "l": ("no race for a religion", {
        "Yields": {"YIELD_FAITH": -50}, "PseudoYields": {"PSEUDOYIELD_GPP_PROPHET": -100}}),
    "m": ("research what a launch needs", {}),
}
#: Builds with the same doses and fewer levers: their games are read with this
#: build's, as games in which nobody held what they did not have yet.
FEWER = ("58d739aacacb",)
LETTERS = "".join(LEVERS)


def sql() -> str:
    """One strategy a lever, asked for by its number: `GameEvents.CivvisTrialLever(player, number)`."""
    lines = []
    for number, (letter, (_, lists)) in enumerate(LEVERS.items(), 1):
        strategy = f"CIVTRY_LEVER_{letter.upper()}"
        lines += [
            f"INSERT INTO Types (Type, Kind) VALUES ('{strategy}', 'KIND_VICTORY_STRATEGY');",
            f"INSERT INTO Strategies (StrategyType, NumConditionsNeeded) VALUES ('{strategy}', 1);",
            "INSERT INTO StrategyConditions (StrategyType, ConditionFunction, StringValue, ThresholdValue) "
            f"VALUES ('{strategy}', 'Call Lua Function', 'CivvisTrialLever', {number});"]
        for system, items in lists.items():
            name = f"{strategy}_{system}"
            lines += [f"INSERT INTO AiListTypes (ListType) VALUES ('{name}');",
                      f"INSERT INTO AiLists (ListType, System) VALUES ('{name}', '{system}');",
                      f"INSERT INTO Strategy_Priorities (StrategyType, ListType) VALUES ('{strategy}', '{name}');"]
            lines += [f"INSERT INTO AiFavoredItems (ListType, Item, Value) VALUES ('{name}', '{item}', {value});"
                      for item, value in items.items()]
    return "\n".join(lines) + "\n"


def stamp() -> str:
    """Twelve hex digits over the levers' rows and script: another dose is another screen."""
    return hashlib.sha256((sql() + SCRIPT).encode("utf-8")).hexdigest()[:12]


SCRIPT = """-- Which levers a seat holds: `ExposedMembers.CivvisAiFixLevers`, ";1=ac;2=;3=b;",
-- set by the control mod for a screen game and absent in every other.
local letters = "{letters}"
local asked = {{}}
local function held(id)
    local all = ExposedMembers and ExposedMembers.CivvisAiFixLevers
    return type(all) == "string" and all:match(";" .. id .. "=(%a*);") or ""
end
GameEvents.CivvisTrialLever.Add(function(id, number)
    local letter = letters:sub(number, number)
    if letter == "" or not held(id):find(letter, 1, true) then return false end
    asked[id] = asked[id] or {{}}
    asked[id][letter] = true
    return true
end)
-- Lever m. The technologies the launches to Mars rest on: the tree everyone can
-- read. The Future Era's own prerequisites are drawn for each game and stay
-- hidden until the seat uncovers them, so those are read from the live tree and
-- only where the game shows them to this seat.
local path, last, count = nil, {{}}, {{}}
local function launchPath()
    if path then return path end
    local before, found = {{}}, {{}}
    for row in GameInfo.TechnologyPrereqs() do
        before[row.Technology] = before[row.Technology] or {{}}
        table.insert(before[row.Technology], row.PrereqTech)
    end
    local function need(name)
        local info = GameInfo.Technologies[name]
        if not info or found[info.Index] then return end
        found[info.Index] = info
        for _, prereq in ipairs(before[name] or {{}}) do need(prereq) end
    end
    for _, name in ipairs({{"TECH_ROCKETRY", "TECH_SATELLITES", "TECH_NANOTECHNOLOGY"}}) do need(name) end
    path = found
    return path
end
local function futurePath(techs)
    local nodes, found = {{}}, {{}}
    for _, node in ipairs(Game.GetTechs():GetActiveTechNodes()) do nodes[node.TechType] = node end
    local function need(index)
        if found[index] or techs:HasTech(index) or not techs:IsTechRevealed(index) then return end
        found[index] = GameInfo.Technologies[index]
        for _, prereq in ipairs(nodes[index] and nodes[index].PrereqTechTypes or {{}}) do need(prereq) end
    end
    for _, name in ipairs({{"TECH_SMART_MATERIALS", "TECH_OFFWORLD_MISSION"}}) do
        local info = GameInfo.Technologies[name]
        if info then need(info.Index) end
        if next(found) then break end
    end
    return found
end
-- Early technologies are cheap and feed growth: those stay the AI's own choice.
local EXPENSIVE = 1000
local function research(id, player)
    local techs, needed, have, missing = player:GetTechs(), launchPath(), 0, false
    for index in pairs(needed) do
        if techs:HasTech(index) then have = have + 1 else missing = true end
    end
    player:SetProperty("CivvisTrialPath", have)
    if not held(id):find("m", 1, true) then return end
    if not missing then needed = futurePath(techs) end
    -- Only what the game itself lets this seat research now.
    local best
    for index, info in pairs(needed) do
        if not techs:HasTech(index) and techs:IsTechRevealed(index) and techs:CanResearch(index)
            and (not best or info.Cost < best.Cost or info.Cost == best.Cost and index < best.Index) then
            best = info
        end
    end
    local now, seen = techs:GetResearchingTech(), count[id] or {{set = 0, kept = 0, lost = 0, hash = 0, refused = 0}}
    count[id] = seen
    -- Does the game keep an order? One that is finished counts as kept.
    if last[id] then
        local mark = (now == last[id] or techs:HasTech(last[id])) and "kept" or "lost"
        seen[mark] = seen[mark] + 1
        if now ~= last[id] then last[id] = nil end
    end
    local current = now and now >= 0 and GameInfo.Technologies[now]
    if best and best.Cost >= EXPENSIVE and not (current and (needed[now] or current.Cost < EXPENSIVE)) then
        techs:SetResearchingTech(best.Index)
        last[id], seen.set = best.Index, seen.set + 1
        -- The shipped tutorial passes a hash and a scenario an index.
        if techs:GetResearchingTech() ~= best.Index then
            seen.hash = seen.hash + 1
            techs:SetResearchingTech(best.Hash)
            if techs:GetResearchingTech() ~= best.Index then seen.refused = seen.refused + 1 end
        end
    end
    player:SetProperty("CivvisTrialOrders", ("set %d kept %d lost %d hash %d refused %d"):format(
        seen.set, seen.kept, seen.lost, seen.hash, seen.refused))
end
-- What the game really asked for and was given, for the report to check. A
-- condition may not write, so it is written as the seat's turn starts.
GameEvents.PlayerTurnStartComplete.Add(function(id)
    if Players[id] and Players[id]:IsMajor() then
        local ok, why = pcall(research, id, Players[id])
        if not ok then Players[id]:SetProperty("CivvisTrialOrders", "error: " .. tostring(why)) end
    end
    if not asked[id] then return end
    local given = letters:gsub("%a", function(letter) return asked[id][letter] and letter or "" end)
    local player = Players[id]
    if player and player:GetProperty("CivvisTrialLevers") ~= given then
        player:SetProperty("CivvisTrialLevers", given)
    end
end)
if ExposedMembers then ExposedMembers.CivvisAiFixLeversBuild = "{stamp}" end
"""

MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<Mod id="{mod_id}" version="1">
  <Properties>
    <Name>CIVVIS AI fix (lever screen)</Name>
    <Teaser>A test of the game's own AI. Not for play.</Teaser>
    <Description>Installed by tools/civ6_ai_fix_screen.py for one game and removed by the next.</Description>
    <Authors>CIVVIS</Authors>
    <EnabledByDefault>1</EnabledByDefault>
    <CompatibleVersions>1.2,2.0</CompatibleVersions>
    <AffectsSavedGames>1</AffectsSavedGames>
  </Properties>
  <InGameActions>
    <UpdateDatabase id="CivvisTrialLeversData">
      <Properties><LoadOrder>900</LoadOrder></Properties>
      <File>CivvisTrialLevers.sql</File>
    </UpdateDatabase>
    <AddGameplayScripts id="CivvisTrialLeversScript">
      <File>CivvisTrialLevers.lua</File>
    </AddGameplayScripts>
  </InGameActions>
  <Files>
    <File>CivvisTrialLevers.sql</File>
    <File>CivvisTrialLevers.lua</File>
  </Files>
</Mod>
"""


def files(mod_id: str) -> dict[str, str]:
    return {"CivvisTrialLevers.modinfo": MANIFEST.format(mod_id=mod_id),
            "CivvisTrialLevers.sql": sql(),
            "CivvisTrialLevers.lua": SCRIPT.format(letters=LETTERS, stamp=stamp())}


def parse(spec: str) -> dict[int, str]:
    """`1=ac,2=,3=b` as {1: "ac", 2: "", 3: "b"}. Raises ValueError on anything else."""
    held: dict[int, str] = {}
    for part in spec.split(","):
        seat, sep, letters = part.strip().partition("=")
        if not sep or not seat.isdigit() or int(seat) < 1 or int(seat) in held:
            raise ValueError(f"{part.strip()!r} is not a computer seat from 1 up and its levers, such as 1=ac")
        if set(letters) - set(LETTERS) or len(set(letters)) != len(letters):
            raise ValueError(f"seat {seat}: levers are letters of {LETTERS!r}, each once (got {letters!r})")
        held[int(seat)] = "".join(sorted(letters))
    return held


def exposed(held: dict[int, str]) -> str:
    """What the control mod hands the game: `;1=ac;2=;3=b;`."""
    return ";" + ";".join(f"{seat}={letters}" for seat, letters in sorted(held.items())) + ";"
