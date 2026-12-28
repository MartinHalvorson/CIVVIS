"""Check the plots and foreign units sent to the private Workshop planner.

A seat can remember a tile it no longer sees. A foreign unit requires both
current sight of its tile and permission to see that particular unit.
"""
from __future__ import annotations

from collections import Counter, deque
import json
from pathlib import Path
import zlib

ANCHOR = "w.events[#w.events + 1] = line;"
PREFIX = "CIVVISLAB sight "

# Runs only in a traced lab copy, after the event enters this seat's stream.
# Do not raise into the game. Missing or failed checks stop the replay.
TRACE = r'''
if kind == "tiles" or kind == "state" then
    local ok, receipt = pcall(function()
        local sight = PlayersVisibility[seat];
        local turn, frame = payload.turn, payload.frame or 0;
        -- Match the exact event in the planner trace, even when two edits
        -- leave its length and counts unchanged. Adler-32 is for transcription.
        local a, b = 1, 0;
        for i = 1, #line do
            a = (a + string.byte(line, i)) % 65521;
            b = (b + a) % 65521;
        end
        local header = seat.." "..turn.." "..frame.." "..kind.." "..#line.." "..(b*65536+a).." ";
        if kind == "tiles" then
            local visible = 0;
            for _, plot in ipairs(payload.plots) do
                if sight:IsRevealed(plot.x, plot.y) ~= true then return header.."unrevealed"; end
                local here = sight:IsVisible(plot.x, plot.y);
                if type(here) ~= "boolean" or here ~= (plot.vis == true) then return header.."visibility"; end
                if here then visible = visible + 1; end
            end
            return header..payload.chunk.." "..#payload.plots.." "..visible;
        end
        local function seen(owner, row)
            if owner == seat or sight:IsVisible(row.x, row.y) ~= true then return false; end
            local unit = UnitManager.GetUnit(owner, row.id);
            return unit ~= nil and sight:IsUnitVisible(unit) == true
                and unit:GetX() == row.x and unit:GetY() == row.y;
        end
        local function count(players)
            local n = 0;
            for _, player in ipairs(players or {}) do
                for _, unit in ipairs(player.units or {}) do
                    if not seen(player.player, unit) then return -1; end
                    n = n + 1;
                end
            end
            return n;
        end
        for _, unit in ipairs(payload.hostiles or {}) do
            if not seen(unit.player, unit) then return header.."hostile"; end
        end
        return header..count(payload.rivals).." "..count(payload.minors).." "..#(payload.hostiles or {});
    end);
    pcall(function()
        -- A last walk can reveal tiles after the seat has requested
        -- handoff. SoloEmbedded keeps those lines for the next board,
        -- which may never be sent. Check at reveal time but report the
        -- successful checks with that packet. Its numeric rows alone
        -- enter table.concat. Always surface a failed check immediately.
        local pending = w.events.labSight;
        if kind == "tiles" and ok and receipt:match(" %d+$") then
            if not pending then pending = {}; w.events.labSight = pending; end
            pending[#pending + 1] = receipt;
            return;
        end
        if pending then
            w.events.labSight = nil;
            for _, tile in ipairs(pending) do
                Automation.Log("CIVVISLAB sight "..tile.."\n");
            end
        end
        Automation.Log("CIVVISLAB sight "..(ok and receipt or "error").."\n");
    end);
end
'''


def verify(log: Path, streams: dict) -> dict:
    """Reconcile the host's observations with each seat's captured input."""
    records = {seat: deque() for seat in streams}
    with log.open(encoding="utf-8-sig") as lines:
        for line in lines:
            if not line.startswith(PREFIX):
                continue
            row = line[len(PREFIX):].split()
            if not row or not row[0].isdecimal() or int(row[0]) not in records:
                raise ValueError("missing host sight API or unexpected seat")
            records[int(row[0])].append(row[1:])
    results = {}
    for seat, frames in streams.items():
        counts = Counter()
        api = []
        for request, _ in frames:
            header, _, events = request.partition(b"\n")
            stamp = json.loads(header)
            if stamp.get("seat") != seat:
                raise ValueError("wrong seat in sight trace")
            boards = 0
            for line in events.splitlines():
                event = json.loads(line)
                kind = event["kind"]
                if kind == "revealed_api":
                    api.append(event["how"])
                if kind not in ("tiles", "state"):
                    continue
                turn, frame = event["turn"], event.get("frame", 0)
                if kind == "tiles":
                    n = len(event["plots"])
                    visible = sum(plot.get("vis") is True for plot in event["plots"])
                    expected = [event["chunk"], n, visible]
                    counts.update(plots=n, visible=visible, remembered=n - visible)
                else:
                    boards += 1
                    if (turn, frame) != (stamp.get("turn"), stamp.get("frame", 0)):
                        raise ValueError("board and decision disagree in sight trace")

                    def units(group):
                        return sum(len(p.get("units", [])) for p in event.get(group, []))

                    expected = [units("rivals"), units("minors"), len(event.get("hostiles", []))]
                    counts.update(boards=1, rivals=expected[0], minors=expected[1], hostiles=expected[2])
                key = [turn, frame, kind, len(line), zlib.adler32(line), *expected]
                if not records[seat] or records[seat].popleft() != list(map(str, key)):
                    raise ValueError(f"unconfirmed {kind} sight at seat {seat}, turn {turn}, frame {frame}")
            if boards != 1:
                raise ValueError("expected one board per decision in sight trace")
        if (records[seat] or api != ["PlayersVisibility"] or counts["boards"] != len(frames)
                or not counts["boards"] or not counts["plots"]):
            raise ValueError(f"incomplete or extra sight records at seat {seat}")
        results[seat] = dict(counts)
    if not results:
        raise ValueError("empty sight trace")
    return results
