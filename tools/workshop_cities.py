"""Check the individual rival and city-state cities in a private planning packet.

Tile exports are incremental. A city can appear on a board with no tile
update at all, so ask the host about each city at the time of that board.
"""
from __future__ import annotations

from collections import deque
import json
from pathlib import Path

import workshop_memory as memory

PREFIX = "CIVVISLAB cities "
FOREIGN_TOTALS = frozenset(("population", "city_count", "suzerain_count"))

# Runs next to the sight receipt, which binds the same board to its exact
# bytes. The order here matches the two arrays in the captured request.
TRACE = r'''
if kind == "state" then
    local ok, receipt = pcall(function()
        local sight = PlayersVisibility[seat];
        local marks = {};
        local function check(players)
            for _, player in ipairs(players or {}) do
                for _, c in ipairs(player.cities or {}) do
                    assert(player.player ~= seat and sight:IsRevealed(c.x,c.y) == true);
                    local visible = sight:IsVisible(c.x,c.y);
                    assert(type(visible) == "boolean");
                    if visible then
                        local place = Cities.GetCityInPlot(c.x,c.y);
                        assert(place:GetOwner() == player.player and place:GetID() == c.id);
                    end
                    marks[#marks+1] = visible and "v" or "h";
                end
            end
        end
        check(payload.rivals);
        check(payload.minors);
        return seat.." "..payload.turn.." "..(payload.frame or 0).." "..#line.." "..#marks.." "..table.concat(marks);
    end);
    pcall(function()
        Automation.Log("CIVVISLAB cities "..(ok and receipt or "error").."\n");
    end);
end
'''

# Do not consult a hidden city's current identity or details, even to decide
# whether to keep the old sighting. Rebuild from the visible rows, then add
# remembered cities for the owners still present in this seat's board.
FILTER = r'''
if KIND == "state" then
    local board = EVENT;
    local seat = tonumber(string.match(board.run, "^embedded%-p(%d+)$"));
    local sight = PlayersVisibility[seat];
    CivvisK.trialCities = CivvisK.trialCities or {};
    local saved = CivvisK.trialCities[seat] or {};
    local nextBoard, owners = {}, {};
    local function copy(value)
        if type(value) ~= "table" then return value; end
        local result = {};
        for k, v in pairs(value) do result[k] = copy(v); end
        return result;
    end
    local function keep(owner, city)
        local row = copy(city);
        local group = owners[owner];
        group[#group+1] = row;
        nextBoard[#nextBoard+1] = {owner=owner, city=copy(row)};
    end
    local function current(players)
        for _, p in ipairs(players or {}) do
            local group = {};
            owners[p.player] = group;
            if p.public_stats then
                local stats = copy(p.public_stats);
                stats.population, stats.city_count, stats.suzerain_count = nil, nil, nil;
                p.public_stats = next(stats) and stats or nil;
            end
            for _, c in ipairs(p.cities or {}) do
                if sight:IsVisible(c.x,c.y) == true then keep(p.player,c); end
            end
            p.cities = group;
        end
    end
    current(board.rivals);
    current(board.minors);
    for _, prior in ipairs(saved) do
        local c = prior.city;
        if owners[prior.owner] and sight:IsVisible(c.x,c.y) == false
           and sight:IsRevealed(c.x,c.y) == true then
            keep(prior.owner,c);
        end
    end
    CivvisK.trialCities[seat] = nextBoard;
end
'''


def instrument(text: str) -> str:
    calls = list(memory.CALL.finditer(text))
    if len(calls) != 1:
        raise ValueError("cannot identify the city memory hook")
    call = calls[0]
    hook = FILTER.replace("KIND", call["kind"]).replace("EVENT", call["event"])
    return text[:call.start()] + hook + text[call.start():]


def verify(log: Path, streams: dict, *, strict: bool) -> dict:
    """Check each board alongside sight.verify, including empty and repeated boards."""
    pending = {seat: deque() for seat in streams}
    with log.open(encoding="utf-8-sig") as lines:
        for line in lines:
            if not line.startswith(PREFIX):
                continue
            fields = line[len(PREFIX):].split()
            if not fields or not fields[0].isdecimal() or int(fields[0]) not in pending:
                raise ValueError("unconfirmed city sight or unexpected seat")
            pending[int(fields[0])].append(fields[1:])
    result = {}
    for seat, frames in streams.items():
        counts = dict(visible=0, cold=0, repeated=0, changed=0, changed_in_fog=0)
        previous = {}
        for request, _ in frames:
            header, _, events = request.partition(b"\n")
            stamp = json.loads(header)
            boards = [(line, b) for line in events.splitlines() if (b := json.loads(line))["kind"] == "state"]
            if len(boards) != 1 or stamp.get("seat") != seat or not pending[seat]:
                raise ValueError("missing city observation or wrong seat")
            line, b = boards[0]
            turn, frame = b["turn"], b.get("frame", 0)
            if b["run"] != f"embedded-p{seat}" or (turn, frame) != (stamp["turn"], stamp.get("frame", 0)):
                raise ValueError("city board does not match the decision")
            players = [p for key in ("rivals", "minors") for p in b.get(key, [])]
            if strict and any(FOREIGN_TOTALS.intersection(p.get("public_stats") or {}) for p in players):
                raise ValueError(f"foreign totals at seat {seat}, turn {turn}, frame {frame}")
            observed = [(p["player"], city) for p in players for city in p.get("cities", [])]
            marks = pending[seat].popleft()
            n = len(observed)
            flags = marks[4] if n and len(marks) == 5 else ""
            if (len(marks) != 4 + bool(n) or marks[:4] != list(map(str, (turn, frame, len(line), n)))
                    or len(flags) != n or set(flags) - {"h", "v"}):
                raise ValueError(f"wrong city sight at seat {seat}, turn {turn}, frame {frame}")
            current = {}
            for (owner, city), flag in zip(observed, flags, strict=True):
                key = city["x"], city["y"]
                if owner == seat or key in current:
                    raise ValueError("own or duplicate city in rival observations")
                text = json.dumps([owner, city], sort_keys=True, separators=(",", ":"))
                if flag == "v":
                    counts["visible"] += 1
                elif key not in previous:
                    counts["cold"] += 1
                    if strict:
                        raise ValueError("new city under fog")
                else:
                    counts["repeated"] += 1
                    old, seen = previous[key]
                    if old != text:
                        if strict:
                            raise ValueError("remembered city changed under fog")
                        counts["changed"] += 1
                        counts["changed_in_fog"] += int(not seen)
                current[key] = text, flag == "v"
            previous = current
        if pending[seat] or not frames:
            raise ValueError("extra or missing city observations")
        result[seat] = counts
    if not result:
        raise ValueError("empty city trace")
    return result
