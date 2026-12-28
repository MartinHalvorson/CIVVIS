"""Check a private Workshop trial against both shipped Lua and a native worker.

Only the temporary profile gets a log tap. Its recorded inputs include the
planner's exact seat, strategy and event bytes. The game is stopped before
replaying them. Never enable this in a player's game or include it in a mod.
"""
from __future__ import annotations

from collections import Counter, deque
import hashlib
import json
from pathlib import Path
import re
import tempfile

import civ6_embedded_orders as worker
import workshop_cities as cities
import workshop_dispatch as dispatch
import workshop_outcomes as outcomes
import workshop_sight as sight
import workshop_memory as memory
from civ6_control import rivals, solo

# These lineups store each rival's victory lane on its player, separately
# from the ranked table in the game's CivvisRivalsSite1 property.
ASSIGNED_LINEUPS = {"mixed", "strong", "split"}

# Run in the Mark context itself. The game does not support observing
# coroutines or their engine tables across UI contexts.
ANCHOR = "request.input = nil;"
PREFIX = "CIVVISLAB replay "
# A caught Lua exception can cost one action while the rest of a turn succeeds.
# Observe the event as it is emitted, including after the very last decision.
# Never log the message or its path. Only two filenames and a decimal
# line can join the seat number. The line refers to the instrumented copy.
EMIT = "function port.emit(kind, payload, line, queued)"
ERROR_TRACE = r"""
    if kind == "agent_error" then
        local location = "";
        local message = type(payload) == "table" and payload.message;
        if type(message) == "string" then
            local path, row = message:gsub("^%a:", ""):match("^([^:\r\n]+%.lua):([1-9]%d*):");
            local name = path and path:match("([^/\\]+)$");
            if (name == "CivvisSoloBody.lua" or name == "CivvisSoloMark.lua") and #row <= 6 then
                location = " "..name..":"..row;
            end
        end
        Automation.Log("CIVVISLAB replay error "..seat..location.."\n");
    end
"""
TRACE = r'''
do
    Automation.Log("CIVVISLAB replay start "..request.open.seat.." "..#request.input.." "..#result.."\n");
    -- Automation.Log can rewrite text. Keep input and output out of its formatter.
    local hex = {};
    for i=0,255 do hex[string.char(i)] = string.format("%02x", i); end
    local function dump(tag, text)
        for start=1,#text,2048 do
            local bytes = text:sub(start, start+2047):gsub(".", hex);
            Automation.Log("CIVVISLAB replay "..tag.." "..bytes.."\n");
        end
    end
    dump("in", request.input);
    dump("out", result);
end
'''


SHARED = 'workers[id].table = table.concat(names, ",");'
OWN = "workers[id].table = names[i];"


def instrument(home: Path, staged: Path, content: Path, *, check_sight: bool = False,
               independent: bool = False, last_seen: bool = False) -> None:
    """Refuse links, non-lab profiles and changes to either copy before inserting the trace."""
    if independent and not check_sight:
        raise ValueError("independent rivals require the sight check")
    if last_seen and not check_sight:
        raise ValueError("tile memory requires the sight check")
    edits = []
    for name, anchor, insertion in (
        ("CivvisSoloMark.lua", ANCHOR, TRACE + ANCHOR),
        ("CivvisSoloBody.lua", dispatch.ANCHOR, dispatch.ANCHOR + dispatch.TRACE),
    ):
        target, source = staged / name, content / name
        if (not home.name.startswith("civvis-trial-") or not target.resolve().is_relative_to(home.resolve())
                or target.is_symlink() or target.stat().st_nlink != 1 or target.samefile(source)
                or target.read_bytes() != source.read_bytes()):
            raise ValueError(f"expected the private lab copy of {name}")
        text = target.read_text(encoding="utf-8")
        if text.count(anchor) != 1:
            raise ValueError(f"cannot identify the trial trace point in {name}")
        if name == "CivvisSoloMark.lua":
            if text.count(EMIT) != 1:
                raise ValueError(f"cannot identify the error hook in {name}")
            text = text.replace(EMIT, EMIT + ERROR_TRACE)
            if check_sight:
                if text.count(sight.ANCHOR) != 1:
                    raise ValueError("cannot identify the sight hook")
                text = text.replace(sight.ANCHOR, sight.ANCHOR + sight.TRACE + cities.TRACE)
            if independent:
                # The dealer still makes and saves the same draw. The planner
                # hears only its own name, Prophet restriction and :me marker.
                if text.count(SHARED) != 1:
                    raise ValueError("cannot identify the planner lineup")
                text = text.replace(SHARED, OWN)
        if last_seen and name == "CivvisSoloBody.lua":
            text = cities.instrument(memory.instrument(text))
        edits.append((target, text.replace(anchor, insertion)))
    for target, text in edits:
        target.write_text(text, encoding="utf-8")


def capture(log: Path, seats: list[int], *, on_frame=None) -> dict:
    """One entry per completed request. Tabs and trailing empty fields matter."""
    streams = {seat: deque() for seat in seats}
    current = None

    def finish():
        if current is not None:
            if (len(request), len(answer)) != sizes:
                raise ValueError(f"incomplete decision trace for seat {current}, "
                                 f"expected bytes {sizes}, got {(len(request), len(answer))}")
            entry = bytes(request), bytes(answer)
            streams[current].append(entry)
            if on_frame is not None:
                on_frame(current, *entry)

    with log.open(encoding="utf-8-sig") as lines:
        for line in lines:
            if not line.startswith(PREFIX):
                continue
            tag, _, data = line[len(PREFIX):].partition(" ")
            if tag == "error":
                fault = re.fullmatch(
                    r"([0-9]{1,3})(?: (CivvisSolo(?:Body|Mark)\.lua:[1-9][0-9]{0,5}))?", data.rstrip("\n"))
                if not fault:
                    raise ValueError("malformed controller error")
                seat, source = fault.groups()
                location = f" in instrumented {source}" if source else ""
                raise ValueError(f"caught controller error for seat {seat}{location}")
            if tag == "start":
                finish()
                current, n, m = map(int, data.split())
                if current not in streams or min(n, m) <= 0:
                    raise ValueError("unexpected decision trace")
                sizes = n, m
                request, answer = bytearray(), bytearray()
            elif current is not None and tag == "in" and not answer:
                request.extend(bytes.fromhex(data))
            elif current is not None and tag == "out" and request:
                answer.extend(bytes.fromhex(data))
            else:
                raise ValueError("unexpected record in decision trace")
    finish()
    if not all(streams.values()):
        raise ValueError("missing decisions for a trial seat")
    return streams


class ComparedPlanner(worker.PackagedPlanner):
    """Native replay already compares ordered actions. Also match in-game bytes."""

    def ask(self, header: dict, events: bytes = b"") -> bytes:
        answer = super().ask(header, events)
        if header["format"] == "tsv":
            self.compare(header, events, answer)
        return answer

    def compare(self, header: dict, events: bytes, answer: bytes) -> None:
        request = json.dumps(header, separators=(",", ":")).encode() + b"\n" + events
        if not self.pending or self.pending.popleft() != (request, answer):
            raise ValueError(f"game and release disagree at {header}")
        self.digest.update(answer)


def expected_agents(draw: str | None, report: dict) -> dict[int, str]:
    """A fixed plan comes from setup. A draw must match the saved and active seats."""
    seats, lineup = report["seats"], report["lineup"]
    if lineup in solo.planner_lanes() and draw is None:
        return dict.fromkeys(seats, lineup)
    if lineup in ASSIGNED_LINEUPS and seats == [1]:
        # CivvisRivals.engineGoals gives a lone rival the adaptive plan.
        # CivvisSoloEmbedded does not save that as an assigned victory.
        if draw is not None:
            raise ValueError("unexpected assignment for a lone adaptive rival")
        return {1: "jack"}
    if (lineup not in {"site", *ASSIGNED_LINEUPS} or not draw
            or not re.fullmatch(r"\d+=[a-z]+(?:,\d+=[a-z]+)*", draw)):
        raise ValueError("invalid saved lineup")
    entries = draw.split(",")
    plans = {int(n): name for n, name in (entry.split("=") for entry in entries)}
    if sorted(plans) != seats or len(entries) != len(seats):
        raise ValueError("recording does not cover the saved lineup")
    if lineup in ASSIGNED_LINEUPS:
        from civ6_solo import AGENT_FOR_GOAL, RACES
        allowed = {AGENT_FOR_GOAL[lane] for lane in RACES.values()}
        if lineup == "split":
            allowed.discard("holy")
        if not set(plans.values()) <= allowed:
            raise ValueError("unexpected specialist in the saved lineup")
        return plans
    ranked = set(rivals.site_ranks())
    if not set(plans.values()) <= ranked:
        raise ValueError("unexpected plan in the saved lineup")
    # A fresh Gathering Storm lab game enables every victory. Once the
    # draw is large enough, the full ranking must play at least once.
    if (report["ruleset"] == "RULESET_EXPANSION_2" and len(seats) >= len(ranked)
            and set(plans.values()) != ranked):
        raise ValueError("missing ranked strategy in the saved lineup")
    return plans


def expected_plans(draw: str | None, report: dict) -> dict[int, str]:
    lanes = solo.planner_lanes()
    return {seat: lanes[name] if report.get("live_rules") is True else "workshop:" + name
            for seat, name in expected_agents(draw, report).items()}


def told_table(request: bytes, agents: dict[int, str], seat: int, *, independent=False) -> str:
    """What this seat's engine heard of the others. The game alone knows whose civilization
    can recruit no Great Prophet. The names have to be those of the saved draw."""
    from civ6_solo import told
    table = json.loads(request.partition(b"\n")[0]).get("table") or ""
    lineup = {seat: agents[seat]} if independent else agents
    expected = told(lineup, seat).split(",")
    barred = told(lineup, seat, lineup).split(",")
    heard = table.split(",") if isinstance(table, str) else []
    if len(heard) != len(expected) or any(
            token not in (name, restricted) for token, name, restricted in zip(heard, expected, barred)):
        raise ValueError(f"seat {seat} heard of another table: {table}")
    return table


def verify(log: Path, content: Path, native: Path, draw: str | None, report: dict) -> dict:
    """Every actual request must use its independently selected strategy."""
    agents, plans = expected_agents(draw, report), expected_plans(draw, report)
    streams = capture(log, report["seats"])
    handoff = dispatch.verify(log, streams)
    verdicts = outcomes.inspect(streams)
    observations = sight.verify(log, streams) if "no_bonuses" in report else None
    independent = (report.get("tested") or {}).get("independent_seats", False)
    if independent and observations is None:
        raise ValueError("independent rivals require the sight check")
    strict = (report.get("tested") or {}).get("last_seen", False)
    if strict and observations is None:
        raise ValueError("tile memory requires the sight check")
    plots = {}
    if observations is not None:
        city_rows = cities.verify(log, streams, strict=strict)
        plots = memory.verify(streams, strict=strict)
        for seat, observation in observations.items():
            seen = plots[seat]
            if (seen["visible"] != observation["visible"]
                    or seen["cold"] + seen["repeated"] != observation["remembered"]):
                raise ValueError("tile memory and sight counts disagree")
    frames = replans = 0
    counts = Counter()
    with tempfile.TemporaryDirectory(prefix="trial-orders-") as tmp, ComparedPlanner(content) as lua:
        lua.digest = hashlib.sha256()
        events = Path(tmp) / "events.jsonl"
        for seat, plan in plans.items():
            lua.pending = streams[seat]
            with events.open("wb") as out:
                for request, _ in lua.pending:
                    out.write(request.partition(b"\n")[2])
            table = told_table(lua.pending[0][0], agents, seat, independent=independent)
            result = worker.verify_worker(lua, native, events, [plan], 0, "tsv", table)[plan]
            if lua.pending:
                raise ValueError(f"unreplayed game decisions for seat {seat}")
            frames += result["frames"]
            replans += result["replans"]
            counts.update(result["by_kind"])
    if (frames, replans) != (report["decisions"], report["replans"]):
        raise ValueError("decision trace disagrees with game receipts")
    if handoff["frames"] != frames or handoff["rows"] + handoff["government_held"] != sum(counts.values()):
        raise ValueError("dispatcher totals disagree with replay")
    return dict(instrumented_lab_copy=True, strategies=len(set(plans.values())), dispatch=handoff,
                independent_seats=independent, outcomes=verdicts,
                **({"sight": observations, "plot_memory": plots, "city_memory": city_rows} if observations is not None else {}),
                frames=frames, replans=replans, rows=sum(counts.values()),
                by_kind=dict(counts), replies_sha256=lua.digest.hexdigest())
