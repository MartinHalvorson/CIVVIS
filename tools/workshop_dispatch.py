"""Verify the ordered rows entering applyOrders in a private Single Player trial.

This is the handoff after decoding and the government's anarchy guard, before
a local safety veto, the unit queue or a request to Firaxis. A matching batch
does not establish that the game carried out an action.
"""
from __future__ import annotations

from collections import deque
import hashlib
import json
from pathlib import Path

import civ6_brain
import civ6_embedded_orders as worker


ANCHOR = "local function applyOrders(player,pid,turn,rows)"
PREFIX = "CIVVISLAB dispatch "
# Never raise into the dispatcher. Missing or truncated records fail the
# comparison once the game has exited. Only the private copy contains this.
TRACE = r'''
if cfg.SoloEmbedded == true then
    pcall(function()
        local frame = awaiting.frame or 0;
        local fields = {turn.."\t"..frame.."\t"..#rows.."\n"};
        for i,row in ipairs(rows) do
            if row.turn ~= turn or row.frame ~= frame or row.seq ~= frame*10000+i-1
                    or row.run ~= cfg.RunTag then
                Automation.Log("CIVVISLAB dispatch invalid sequence\n");
                return;
            end
            fields[#fields+1] = table.concat({row.kind,row.subject or "",row.verb or "",
                row.x or "",row.y or ""}, "\t").."\n";
        end
        local data = table.concat(fields);
        local hex = {};
        for i=0,255 do hex[string.char(i)] = string.format("%02x", i); end
        for i=1,#data,2048 do
            local part = data:sub(i,i+2047):gsub(".", hex);
            Automation.Log("CIVVISLAB dispatch "..pid.." "..i.." "..#data.." "..part.."\n");
        end
    end);
end
'''


def _batches(log: Path):
    """Reassemble the short hex records in order, including empty batches."""
    data = bytearray()
    seat = size = None
    with log.open(encoding="utf-8-sig") as lines:
        for line in lines:
            if not line.startswith(PREFIX):
                continue
            fields = line[len(PREFIX):].split()
            if len(fields) != 4:
                raise ValueError("invalid dispatcher trace")
            pid, start, length = map(int, fields[:3])
            if not data:
                seat, size = pid, length
            if (pid, start, length) != (seat, len(data) + 1, size):
                raise ValueError("inconsistent dispatcher trace")
            data.extend(bytes.fromhex(fields[3]))
            if len(data) > size:
                raise ValueError("oversized dispatcher trace")
            if len(data) == size:
                yield seat, bytes(data)
                data.clear()
    if data:
        raise ValueError("truncated dispatcher trace")


def _rows(data: bytes, stamp: dict) -> list[tuple]:
    return [(o["kind"], o["subject"], o["verb"], o["x"], o["y"])
            for o in worker.tsv_orders(data, stamp)]


def verify(log: Path, streams: dict) -> dict:
    """Match every game's dispatch against the rows the desktop guard would send."""
    pending = {seat: deque(frames) for seat, frames in streams.items()}
    seen = {seat: set() for seat in streams}
    total = frames = held = 0
    digest = hashlib.sha256()
    for seat, actual in _batches(log):
        if not pending.get(seat):
            raise ValueError(f"unexpected dispatcher batch for seat {seat}")
        request, reply = pending[seat].popleft()
        head, _, events = request.partition(b"\n")
        stamp = json.loads(head)
        state = json.loads(events.rstrip().rsplit(b"\n", 1)[-1])
        if stamp["seat"] != seat or state.get("kind") != "state":
            raise ValueError("wrong seat or missing board at dispatch")
        rows, skipped = civ6_brain.guard_government_orders(state, _rows(reply, stamp), seen[seat])
        if _rows(actual, stamp) != rows:
            raise ValueError(f"ordered dispatch differs for seat {seat}, turn {stamp['turn']}, frame {stamp['frame']}")
        digest.update(worker.reply_line(stamp, rows))
        held += len(skipped)
        total += len(rows)
        frames += 1
    if not frames or any(pending.values()):
        raise ValueError("missing dispatcher batch")
    return dict(frames=frames, rows=total, government_held=held, sha256=digest.hexdigest())
