"""Levers of Civ VI's own AI, to be measured one by one in the real game.

`tools/civ6_ai_fix_screen.py` switches a random half of them on for each
computer seat and reads what each is worth. This is a test mod of its own: it
carries no planner, shares the trial build's mod ID (`rivals.TRIAL_ID`, so the
two are never installed together) and is never uploaded. What proves itself
here goes into `priorities.py`.

Every computer seat follows the mod's own research orders (`Research.lua`), so
the levers are read in the kind of game the mod makes. Lever `m` was the
University and the Research Lab before the launches. The mod's orders do that
now, after Shipbuilding: seats that held `m` had the technologies 18 and 22
turns sooner and a quarter fewer cities at turn 75, for Settlers cannot cross
water without it.

A lever is on for a seat from its first turn to its last. Values use the units
of each native system, as in `priorities.py`: a per cent change of what the AI
thinks a yield is worth, not of the yield. The doses are two to four times what
Firaxis' own strategies use (their middle value is 20 for a yield and 50 for a
pseudo-yield), because the planner's lists, at Firaxis' size, moved nothing in
20 games.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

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
    "n": ("direct civic progression", {}),
    # The city focus a player sets with the yield buttons. The game's own AI is
    # never seen to set one, and its seats make half our production per citizen
    # by turn 125 with as much food.
    "o": ("cities favour production", {}),
}
#: Earlier builds with the same doses, and the levers of theirs that are gone or
#: that they did not have: their games are read with this build's, as if nobody
#: had held those. `m` was schools first, which the mod's own orders do now.
#: `n`, the civic orders, came after 842f708a4dea, and `o` after that.
EARLIER = dict.fromkeys(("58d739aacacb", "c38204766ee5", "299b43b993d2", "2fe4f2f5b4c5", "842f708a4dea"), "mno")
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
    return hashlib.sha256((sql() + SCRIPT + orders() + civic_orders()).encode("utf-8")).hexdigest()[:12]


def orders() -> str:
    """The shipped `Research.lua`, as `launch`.

    A gameplay script cannot ask what the tree shows a seat, so
    `CivvisReport.lua`'s answer to that runs here on the plain values the control
    mod hands over (`CivvisTech`, `CivvisTechNeeds`).
    """
    here = Path(__file__).resolve().parent
    rule = (here / "Research.lua").read_text(encoding="utf-8").replace("CivvisRivalsBeyond", "CivvisTrialBeyond")
    beyond = re.search(r"^local function beyond\(id\)\n.*?^end\n",
                       (here / "CivvisReport.lua").read_text(encoding="utf-8"), re.M | re.S)
    if beyond is None:
        raise ValueError("CivvisReport.lua no longer says what the tree shows a rival")
    return (SHOWN.replace("--beyond--", beyond.group())
            + f"local launch, marsPath\ndo\n{rule}launch, marsPath = directResearch, toMars\nend\n")


def civic_orders() -> str:
    """The shipped `Civics.lua` as `steerCivics`, for lever `n`."""
    here = Path(__file__).resolve().parent
    rule = (here / "Civics.lua").read_text(encoding="utf-8").replace(
        "CivvisRivalsBeyondCivics", "CivvisTrialBeyondCivics")
    return f"local steerCivics\ndo\n{rule}steerCivics = directCivics\nend\n"


SHOWN = """do
    local real = Players
    local Players = setmetatable({}, {__index = function(_, id)
        local techs = real[id]:GetTechs()
        return {GetTechs = function() return {
            HasTech = function(_, index) return techs:HasTech(index) end,
            IsTechRevealed = function(_, index) return (ExposedMembers.CivvisTech(id, index)) end} end}
    end})
    local Game = {GetTechs = function() return {GetActiveTechNodes = function()
        local nodes = {}
        for kind, before in pairs(ExposedMembers.CivvisTechNeeds()) do
            nodes[#nodes+1] = {TechType = kind, PrereqTechTypes = before}
        end
        return nodes
    end} end}
--beyond--    if ExposedMembers then ExposedMembers.CivvisTrialBeyond = beyond end
end
"""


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
-- Every seat dealt a hand follows the mod's research orders. What became of them
-- is written down for the report to check.
{orders}
local last, count = {{}}, {{}}
local function research(id, player)
    local all = ExposedMembers and ExposedMembers.CivvisAiFixLevers
    if type(all) ~= "string" or not all:find(";" .. id .. "=", 1, true) then return end
    local techs, path, have = player:GetTechs(), {{}}, 0
    for _, stage in ipairs(marsPath()) do for index in pairs(stage) do path[index] = true end end
    for index in pairs(path) do if techs:HasTech(index) then have = have + 1 end end
    player:SetProperty("CivvisTrialPath", have)
    local now, seen = techs:GetResearchingTech(), count[id] or {{set = 0, kept = 0, lost = 0}}
    count[id] = seen
    -- Does the game keep an order? One that is finished counts as kept.
    if last[id] then
        local mark = (now == last[id] or techs:HasTech(last[id])) and "kept" or "lost"
        seen[mark] = seen[mark] + 1
        if now ~= last[id] then last[id] = nil end
    end
    launch(player, {{}}, {{moonshot = true}})
    local after = techs:GetResearchingTech()
    if after ~= now then last[id], seen.set = after, seen.set + 1 end
    player:SetProperty("CivvisTrialOrders", ("set %d kept %d lost %d"):format(seen.set, seen.kept, seen.lost))
end
-- Lever n: steer civic progression along the mod's science/core path (`Civics.lua`).
{civic_orders}
local civicLast, civicCount = {{}}, {{}}
local function civics(id, player)
    if not held(id):find("n", 1, true) then return end
    local culture = player.GetCulture and player:GetCulture()
    if not (culture and culture.GetProgressingCivic) then return end
    local now, seen = culture:GetProgressingCivic(), civicCount[id] or {{set = 0, kept = 0, lost = 0}}
    civicCount[id] = seen
    if civicLast[id] then
        local mark = (now == civicLast[id] or culture:HasCivic(civicLast[id])) and "kept" or "lost"
        seen[mark] = seen[mark] + 1
        if now ~= civicLast[id] then civicLast[id] = nil end
    end
    -- Let the turn handler record an error if the UI query is missing.
    steerCivics(player, {{lane = "moonshot"}}, {{moonshot = true}}, function(seat)
        return ExposedMembers.CivvisTrialCivicChoices(seat)
    end)
    local after = culture:GetProgressingCivic()
    if after ~= now then civicLast[id], seen.set = after, seen.set + 1 end
    player:SetProperty("CivvisTrialCivicOrders", ("set %d kept %d lost %d"):format(seen.set, seen.kept, seen.lost))
end
-- Lever o: a city of four citizens, when its second district opens, favours production.
-- Said behind the research orders, which are written anew each turn and reach the log.
local function focus(id, player)
    if not held(id):find("o", 1, true) then return end
    local cities, set, kept = 0, 0, 0
    for _, city in player:GetCities():Members() do
        if city:GetPopulation() >= 4 then
            local citizens = city:GetCitizens()
            cities = cities + 1
            if citizens:IsYieldFavored(YieldTypes.PRODUCTION) then kept = kept + 1
            else citizens:SetFavoredYield(YieldTypes.PRODUCTION, true); set = set + 1 end
        end
    end
    return ("cities %d set %d kept %d"):format(cities, set, kept)
end
-- What the game really asked for and was given, for the report to check. A
-- condition may not write, so it is written as the seat's turn starts.
GameEvents.PlayerTurnStartComplete.Add(function(id)
    if Players[id] and Players[id]:IsMajor() then
        local ok, why = pcall(research, id, Players[id])
        if not ok then Players[id]:SetProperty("CivvisTrialOrders", "error: " .. tostring(why)) end
        local okC, whyC = pcall(civics, id, Players[id])
        if not okC then Players[id]:SetProperty("CivvisTrialCivicOrders", "error: " .. tostring(whyC)) end
        local okF, said = pcall(focus, id, Players[id])
        if said then
            Players[id]:SetProperty("CivvisTrialOrders", tostring(Players[id]:GetProperty("CivvisTrialOrders"))
                .. "; focus " .. (okF and "" or "error: ") .. said)
        end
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
            "CivvisTrialLevers.lua": SCRIPT.format(
                letters=LETTERS, stamp=stamp(), orders=orders(), civic_orders=civic_orders())}


def parse(spec: str, known: str = LETTERS) -> dict[int, str]:
    """`1=ac,2=,3=b` as {1: "ac", 2: "", 3: "b"}. Raises ValueError on anything else."""
    held: dict[int, str] = {}
    for part in spec.split(","):
        seat, sep, letters = part.strip().partition("=")
        if not sep or not seat.isdigit() or int(seat) < 1 or int(seat) in held:
            raise ValueError(f"{part.strip()!r} is not a computer seat from 1 up and its levers, such as 1=ac")
        if set(letters) - set(known) or len(set(letters)) != len(letters):
            raise ValueError(f"seat {seat}: levers are letters of {known!r}, each once (got {letters!r})")
        held[int(seat)] = "".join(sorted(letters))
    return held


def exposed(held: dict[int, str]) -> str:
    """What the control mod hands the game: `;1=ac;2=;3=b;`."""
    return ";" + ";".join(f"{seat}={letters}" for seat, letters in sorted(held.items())) + ";"
