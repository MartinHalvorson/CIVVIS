"""Keep a private trial's remembered plot details at their last sighting.

A survey or a reload may introduce revealed ground without a sighting in
this process. Keep its initial geography and no owner, yields or buildings.
"""
from __future__ import annotations

import json
import re

# Match the compact controller's actual arguments, including the encoder's
# input. A change to the call shape requires another look before instrumenting.
# Keep a return-value assignment attached to the call in newer packages.
# A state's encoder is also told how to give the draw back.
CALL = re.compile(r"(?:local\s+\w+\s*=\s*)?CivvisSolo\.channel\.emit\((?P<kind>\w+),(?P<event>\w+),"
                  r'\w+\((?P=event),\w+(?:,(?P=kind)=="state"\s*and [\w.]+ or nil)?\),\w+\);')
GEOGRAPHY = {"x", "y", "t", "ct", "w", "lk", "rv", "ri", "cf", "cl", "i"}

# Before encoding, so the sight receipt and the actual request describe
# exactly the same packet. Save the nested yields and district health by
# value. A new profile starts empty even when the game came from a save.
FILTER = r"""
if KIND == "tiles" then
    local event = EVENT;
    CivvisK.trialMemory = CivvisK.trialMemory or {};
    local seat = event.run;
    local memory = CivvisK.trialMemory[seat] or {};
    CivvisK.trialMemory[seat] = memory;
    local function copy(value)
        if type(value) ~= "table" then return value; end
        local result = {};
        for k, v in pairs(value) do result[k] = copy(v); end
        return result;
    end
    for index, p in ipairs(event.plots) do
        local key = p.x..":"..p.y;
        if p.vis == true then
            memory[key] = copy(p);
            memory[key].vis = nil;
        else
            if not memory[key] then
                memory[key] = {GEOGRAPHY};
            end
            event.plots[index] = copy(memory[key]);
        end
    end
end
"""


def instrument(text: str) -> str:
    calls = list(CALL.finditer(text))
    if len(calls) != 1:
        raise ValueError("cannot identify the tile memory hook")
    call = calls[0]
    geography = ", ".join(f"{k}=p.{k}" for k in sorted(GEOGRAPHY))
    hook = FILTER.replace("GEOGRAPHY", geography).replace("KIND", call["kind"]).replace("EVENT", call["event"])
    return text[:call.start()] + hook + text[call.start():]


def verify(streams: dict, *, strict: bool) -> dict:
    """Independently check the packets, without trusting the lab cache."""
    result = {}
    for seat, frames in streams.items():
        known = {}
        counts = dict(visible=0, cold=0, repeated=0, changed=0, changed_in_fog=0)
        for request, _ in frames:
            for line in request.partition(b"\n")[2].splitlines():
                event = json.loads(line)
                if event["kind"] != "tiles":
                    continue
                if event["run"] != f"embedded-p{seat}":
                    raise ValueError("tile memory belongs to another seat")
                for p in event["plots"]:
                    key = p["x"], p["y"]
                    visible = p.get("vis") is True
                    detail = {k: v for k, v in p.items() if k != "vis"}
                    body = json.dumps(detail, sort_keys=True, separators=(",", ":"))
                    if visible:
                        counts["visible"] += 1
                    elif key not in known:
                        counts["cold"] += 1
                        if strict and detail.keys() - GEOGRAPHY:
                            raise ValueError("unexpected detail on a new remembered plot")
                    else:
                        counts["repeated"] += 1
                        previous, was_visible = known[key]
                        if previous != body:
                            if strict:
                                raise ValueError("changed detail on a remembered plot")
                            counts["changed"] += 1
                            counts["changed_in_fog"] += int(not was_visible)
                    known[key] = body, visible
        result[seat] = counts
    return result
