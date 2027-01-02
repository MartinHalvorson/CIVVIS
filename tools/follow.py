#!/usr/bin/env python3
"""Keep a CIVVIS window showing the Civilization VI game that is actually being played.

`civvis play --mirror <run-dir>` rebuilds the real board as a CIVVIS game, but it
reads `events.jsonl` exactly once at startup — so the window it opens is a
photograph, and ten minutes later it is a photograph of a game that has moved on.
Side by side with the live Civ 6 window that is worse than no mirror: the operator
is asked to compare two screens and shown one that cannot agree by construction.

This closes that gap without restarting anything the operator is looking at:

    throwaway `civvis play --mirror` on an ephemeral port   (fresh read of events)
      -> GET  /save   the rebuilt Game
      -> POST /load   into the server the browser is already attached to

`/load` swaps the session's game inside the running process, so `server_instance`
never changes and the page updates in place. Restarting the mirror server instead
would work, but this build reports `server_commit: "unknown"`, so the viewer's
adopt-a-successor path correctly refuses and every turn would cost a full ~3 MB
page reload — which is precisely the "loading screen" the exhibition viewer was
fixed to stop doing (see civvis-viewer-follows-the-server).

Two things it must survive on its own, because both have happened:
  * runs rotate. `civ6_civvis_climb.py` starts a fresh run dir per attempt, so
    following one fixed path means the window silently freezes on a finished game
    while a new one plays. The newest run with a recently-written events.jsonl
    wins, and a switch is logged.
  * the visible server dying leaves the tab pointing at nothing. It is restarted
    here rather than by a second daemon.

Port 8610 is deliberate: civvis-tabs.sh closes every 127.0.0.1:87xx tab that is
not the exhibition, so a mirror in that range would be pruned off the screen
within a minute.
"""

import json
import os
import re
import signal
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

from civ6_control import game_speed, live_pause, mirror_sync
from victory_state import apply_game_result

RIG = os.environ.get(
    "CIVVIS_RIG", os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

def default_binary() -> str:
    """Find a local CIVVIS executable without assuming one operator's home."""
    configured = os.environ.get("CIVVIS_BIN")
    if configured:
        return configured
    for candidate in (
        os.path.join(RIG, "target", "release", "civvis"),
        os.path.join(RIG, "target", "debug", "civvis"),
        os.path.join(RIG, "civvis"),
    ):
        if os.path.isfile(candidate):
            return candidate
    # Keep a useful path in the diagnostic when the build has not happened yet.
    return os.path.join(RIG, "target", "release", "civvis")


BIN = default_binary()
RUNS = os.environ.get(
    "CIVVIS_RUNS", os.path.join(os.path.expanduser("~"), "civvis-civ6-runs", "control"))
PORT = int(os.environ.get("CIVVIS_MIRROR_PORT", "8610"))

# The durable operator halt (`gamelock.py --halt`). The follower is part of a
# game session: on 2026-08-31 it survived a halt teardown as a launchd orphan,
# kept respawning the :8610 mirror server, and the display it fed sat over a
# MANUALLY launched Civilization VI while the operator asked why a civvis
# window kept forcing itself open. A halt means there is no session to follow.
OPERATOR_HALT = os.environ.get(
    "CIVVIS_OPERATOR_HALT_FILE",
    os.path.expanduser("~/.civvis-operator-halt.json"))
LOG = os.environ.get("CIVVIS_FOLLOW_LOG", os.path.join(RIG, "follow.log"))
STATUS = os.environ.get("CIVVIS_FOLLOW_STATUS", os.path.join(RIG, "status.json"))
STAGE = os.environ.get("CIVVIS_FOLLOW_STAGE", os.path.join(RIG, "stage"))

POLL_SECONDS = 1.0
# Between those upkeep passes (windows, browser, newest run) the board and the
# page are watched this often: a new turn starts its publish within 50 ms
# instead of up to a whole poll later, and the painted turn the game waits on
# (`mirror_sync`) reaches the report as soon as the page draws it. A tail read
# and one local `/status` per beat.
FAST_POLL_SECONDS = 0.05
# A rebuild costs a process launch, so don't do it for every appended line; a
# live Online-speed turn can take only a few seconds, and every completed state
# export must reach the board before the next decision makes it stale.
MIN_REPUBLISH_SECONDS = 1.0
# Older than this and the run is finished or dead, not "the ongoing game".
RUN_FRESH_SECONDS = 900.0
# After a fresh server first answers, the browser reconnects and may restore its
# all-players view; the seat is pinned again once this handoff is over.
HANDOFF_SECONDS = 2.0


class EventLines(list):
    """The complete event stream plus the revisions that can change the board.

    The control mod also writes a large amount of diagnostic telemetry between
    state snapshots.  Those records are useful to the decider, but they do not
    change the board the mirror is displaying.  Keeping that distinction beside
    the cached lines lets the follower avoid rebuilding the mirror for every
    refusal, order, or popup record.
    """

    def __init__(self):
        super().__init__()
        self.board_revision = 0


# The follower follows one live run at a time.  A single cache avoids reparsing
# the whole append-only journal once per poll and, unlike a dict keyed by run,
# cannot retain every finished game's multi-megabyte event stream forever.
_EVENT_CACHE = None
# `stage_events`' flipped copy of that same list, kept beside it.
_STAGE_CACHE = None


def log(message):
    line = f"[mirror] {time.strftime('%FT%TZ', time.gmtime())} {message}"
    print(line, flush=True)
    try:
        with open(LOG, "a") as handle:
            handle.write(line + "\n")
    except OSError:
        pass


def newest_run():
    """The run dir whose events.jsonl was written most recently, if it is live."""
    best, best_mtime = None, 0.0
    try:
        entries = os.listdir(RUNS)
    except OSError:
        return None, 0.0
    for name in entries:
        events = os.path.join(RUNS, name, "events.jsonl")
        try:
            mtime = os.path.getmtime(events)
        except OSError:
            continue
        if mtime > best_mtime:
            best, best_mtime = os.path.join(RUNS, name), mtime
    return best, best_mtime


def read_events(run_dir):
    """Complete JSON lines only — the game is appending to this file as we read.

    A half-written final line is normal, not corruption; dropping it costs at
    most one poll and keeps the reconstruction deterministic.  The file is
    tailed incrementally: old, already-validated lines are retained in the
    single-run cache instead of being read and decoded again on every poll.

    The last element is whether the run has exported a map YET, which is the
    precondition `start_visible_server` needs and this is the only pass that
    already reads every event. See `main` for what it is guarding.
    """
    global _EVENT_CACHE

    path = os.path.abspath(os.path.join(run_dir, "events.jsonl"))
    try:
        stat = os.stat(path)
    except OSError:
        return None, None, 4, 38, False

    cache = _EVENT_CACHE
    if (
        cache is None
        or cache["path"] != path
        or cache["inode"] != stat.st_ino
        or stat.st_size < cache["offset"]
    ):
        cache = {
            "path": path,
            "inode": stat.st_ino,
            "offset": 0,
            "partial": b"",
            "lines": EventLines(),
            "turn": None,
            "players": 4,
            "height": 38,
            "tiles": False,
            "speed": None,
            "max_turns": None,
            "rival_mods": None,
            "person": False,
        }
        _EVENT_CACHE = cache

    try:
        with open(path, "rb") as handle:
            handle.seek(cache["offset"])
            fresh = handle.read()
            end = handle.tell()
    except OSError:
        return None, None, cache["players"], cache["height"], cache["tiles"]

    previous_partial = cache["partial"]
    chunks = (previous_partial + fresh).split(b"\n")
    cache["partial"] = chunks.pop() if chunks else b""
    cache["offset"] = end

    def accept(chunk):
        if not chunk.strip():
            return False
        try:
            event = json.loads(chunk)
        except Exception:
            return False
        if not isinstance(event, dict):
            return False
        cache["lines"].append(chunk)
        kind = event.get("kind")
        if kind == "seat":
            cache["players"] = int(event.get("players") or cache["players"])
            # The clock the page prints: see `seat_clock`.
            cache["speed"] = event.get("speed") or cache["speed"]
            if isinstance(event.get("max_turns"), int):
                cache["max_turns"] = event["max_turns"]
            if isinstance(event.get("rival_mods"), list):
                cache["rival_mods"] = event["rival_mods"]
            cache["person"] = event.get("person_board") is True
        # The map's own height decides the reflection axis; taking it from the
        # export beats assuming a size, because the ladder changes map size.
        if kind == "tiles":
            cache["tiles"] = True
            if isinstance(event.get("height"), int):
                cache["height"] = event["height"]
        # The display report precedes its state, so that state publishes both.
        # Older agents can supply rival Production only in the turn record,
        # which can arrive after the board. Refresh once then, too.
        if kind == "mirror_standings":
            cache["has_standings"] = True
        if kind in ("state", "tiles", "victory") or (
            kind == "turn" and event.get("major_production") and not cache.get("has_standings")
        ):
            cache["lines"].board_revision += 1
        if kind in ("state", "turn", "victory") and isinstance(event.get("turn"), int):
            cache["turn"] = event["turn"]
        return True

    for chunk in chunks:
        accept(chunk)
    # A clean writer can flush a complete final JSON object without a trailing
    # newline. Treat that as complete; retain only genuinely incomplete JSON so
    # it can be joined with the next append.
    if cache["partial"] and (fresh or cache["partial"] != previous_partial) \
            and accept(cache["partial"]):
        cache["partial"] = b""
    return (
        cache["lines"], cache["turn"], cache["players"],
        cache["height"], cache["tiles"],
    )


def seat_clock(run_dir):
    """``(speed, turns)`` for ``civvis play --speed/--turns``, from the run's seat.

    The page prints ``TURN n/<turns>`` and names the speed, so both come from the
    game being shown, never from a constant. ``turns`` is the engine's own
    readback (``Game.GetMaxGameTurns()``, which the harness may have set to a
    custom limit), else the speed's Civilization VI limit, else Online's.

    Reads the cache `read_events` keeps, so call that first for the same run.
    """
    cache = _EVENT_CACHE or {}
    if cache.get("path") != os.path.abspath(os.path.join(run_dir, "events.jsonl")):
        cache = {}
    speed = game_speed.speed_type(cache.get("speed")) or game_speed.DEFAULT_SPEED
    turns = cache.get("max_turns")
    if not isinstance(turns, int) or turns <= 0:
        turns = game_speed.turn_limit(speed)
    return game_speed.civvis_id(speed), turns


def rivals_mod(run_dir):
    """The AI mod the game says its computer players use, by its label; None for
    Firaxis' own AI, and until the seat has reported.

    From the seat's own readback (`rival_mods`), not from what was asked for:
    the page printed "4 Prince AI Firaxis" on five seats that played CIVVIS AI
    fix (operator's watched games, 2026-12-22). Reads the cache `read_events`
    keeps, like `seat_clock`.
    """
    cache = _EVENT_CACHE or {}
    if cache.get("path") != os.path.abspath(os.path.join(run_dir, "events.jsonl")):
        return None
    if not cache.get("rival_mods"):
        return None
    from civ6_control import rival_mods  # noqa: PLC0415 - read only for a modded game
    # Two releases of one mod share its id: the Hot Seat table says which it is.
    return rival_mods.label_for_ids(cache["rival_mods"], hotseat_table(run_dir).get("rival_mods"))


def hotseat_table(run_dir):
    """The table a Hot Seat seat's run belongs to, as its launcher wrote it
    (`table.json` beside the seats' folders); empty for any other run."""
    try:
        with open(os.path.join(os.path.dirname(os.path.realpath(run_dir)), "table.json"),
                  encoding="utf-8") as handle:
            table = json.load(handle)
    except (OSError, ValueError):
        return {}
    return table if isinstance(table, dict) else {}


def table_seats(run_dir):
    """The lane of every other CIVVIS seat at a Hot Seat table, by the seat the
    page draws it in; empty for any other run.

    The page puts the seat it shows first and keeps the others in the game's own
    order (`mirror::host_major_seat_map`). Series 5 Game 9 has five CIVVIS seats
    and five on RHAI, and the page called all nine others RHAI (operator,
    2026-12-30: "the game looks to have 9 rhais").
    """
    from hotseat_options import AGENT_LANES  # noqa: PLC0415 - read only at a table
    table = hotseat_table(run_dir)
    shown = re.search(r"-p(\d+)$", os.path.basename(os.path.normpath(run_dir)))
    agents, slots = table.get("agents"), table.get("civvis_slots")
    if not shown or not isinstance(agents, list) or not isinstance(slots, list):
        return {}
    shown = int(shown[1])
    return {slot + (slot < shown): AGENT_LANES[agent] for agent, slot in zip(agents, slots)
            if isinstance(slot, int) and slot != shown and agent in AGENT_LANES}


def mirror_axis(height):
    """The row to reflect about, as a row index doubled — see `flip_north_up`.

    Must be an EVEN offset from 0 so that row and reflected row keep the same
    parity. An even-height odd-r map has no in-bounds even axis: using
    `height - 2` drops its last row. Give the display reconstruction one empty
    staging row instead, so all real rows map bijectively onto `1..=height`.
    This changes only the north-up spectator canvas; orders consume the raw run.
    """
    return height if height % 2 == 0 else height - 1


def flip_north_up(event, top, dropped):
    """Turn the board the right way up, in place.

    ⚠ Civilization VI's `y` grows NORTH (plot 0 is the south edge). CIVVIS's `r`
    grows SOUTH — down the screen. `rebuild_from_state` copies `y` straight into
    the axial `r`, so the mirrored board is drawn UPSIDE DOWN: the operator sees
    a northern city below a southern one. Nothing complains, because both are
    small integers and every self-consistent check still passes — comparing the
    reconstruction against `hex::offset_to_axial` confirms the arithmetic, not
    the orientation. It took a person looking at the two screens (`tyre below
    when it should be above`) to catch it.

    The reflection has to be about a line through a ROW CENTRE. An odd-r grid
    shoves odd rows half a hex right, so a row may only be mapped onto a row of
    the SAME parity; the obvious `(height - 1) - y` flips parity on an even
    height and shears the whole map half a hex, which looks plausible and is
    wrong. Reflecting about row `top / 2` keeps parity and leaves the column
    untouched. Even-height maps use one empty staging row so neither pole is
    discarded.
    """
    if not isinstance(event, dict):
        if isinstance(event, list):
            return [e for e in (flip_north_up(v, top, dropped) for v in event) if e is not None]
        return event
    y = event.get("y")
    if isinstance(y, int) and not isinstance(y, bool) and isinstance(event.get("x"), int):
        if y > top:                      # the row with no partner under this axis
            dropped.append(y)
            return None
        event["y"] = top - y
    # Route endpoints and refusal origins are coordinate pairs too, but their
    # field names are qualified because the same record carries two positions.
    # Leaving these south-up while every city is flipped north-up makes an active
    # route impossible to resolve, so it vanishes from CIVVIS's economy even
    # though its Trader is still correctly marked busy.
    for prefix in ("origin", "destination", "from"):
        x_key, y_key = f"{prefix}_x", f"{prefix}_y"
        special_y = event.get(y_key)
        if (isinstance(special_y, int) and not isinstance(special_y, bool)
                and isinstance(event.get(x_key), int)):
            if special_y > top:
                dropped.append(special_y)
                # The id fields can still resolve a route whose endpoint lies on
                # the unpaired polar row. Negative coordinates select that path.
                event[x_key] = -1
                event[y_key] = -1
            elif special_y >= 0:
                event[y_key] = top - special_y
    for key, value in list(event.items()):
        if isinstance(value, (dict, list)):
            event[key] = flip_north_up(value, top, dropped)
    return event


def offset_to_axial(col, row):
    return col - (row - (row & 1)) // 2, row


def axial_to_offset(q, r):
    return q + (r - (r & 1)) // 2, r


def remap_river_masks(events, top):
    """Reflect every known river edge without requiring the opposite plot.

    Current exports carry all six edges on every revealed plot: bits 1..32 are
    E, SE, SW, W, NW and NE in the mirror's axial frame. Older exports carried
    only the first three. Either vocabulary is sufficient because the Rust
    reconstruction accepts all six bits and preserves a one-sided edge when
    the plot across a known boundary is still hidden.

    The previous north-up pass still gathered only bits 1, 2 and 4 onto their
    canonical Firaxis holders. That silently discarded the new 8, 16 and 32
    boundary facts, then reported visible rivers as dry whenever the hidden
    neighbour was the only possible old-style holder. A live turn-15 audit
    reproduced it as `river@57,23 Civ6=True CIVVIS=False` while every other
    field agreed.

    Treat a river as an undirected segment instead. Reflect both endpoints and
    encode the reflected direction on any revealed endpoint that survives the
    display's polar-row crop. This keeps an exact one-sided boundary edge, works
    for old three-bit archives, deduplicates the reciprocal six-bit export, and
    loses a segment only when neither revealed endpoint can appear on screen.

    Returns the number of genuinely unrepresentable segments on the newest
    export turn. Earlier turns are transformed identically but are not summed
    into the live diagnostic.
    """
    lost_by_turn = {}
    by_turn = {}
    for event in events:
        if isinstance(event, dict) and event.get("kind") == "tiles":
            by_turn.setdefault(event.get("turn"), []).append(event)
    for turn, chunks in by_turn.items():
        remap_turn_rivers(chunks, top, "cf")
        lost = remap_turn_rivers(chunks, top)
        if lost is not None:
            lost_by_turn[turn] = lost
    return lost_by_turn[max(lost_by_turn)] if lost_by_turn else 0


def remap_turn_rivers(chunks, top, field="rv"):
    """`remap_river_masks` for ONE export turn's tile chunks, in place.

    `field` is the edge mask to turn over: `rv` for rivers, `cf` for cliffs.

    A turn's river edges are decided from that turn's chunks alone, which is
    what lets `stage_events` redo just the turns that gained a chunk. Returns
    the segments the reflection could not represent, or None when the turn
    exported no river at all (such a turn is not counted as the newest).
    """
    directions = ((1, 0), (1, -1), (0, -1),
                  (-1, 0), (-1, 1), (0, 1))
    encoded = (1, 2, 4, 8, 16, 32)
    lost = 0
    width = next((c["width"] for c in chunks if isinstance(c.get("width"), int)), 0)
    wrap = (lambda x: x % width) if width > 0 else (lambda x: x)
    plots = {}
    for c in chunks:
        for p in c.get("plots", []):
            if isinstance(p, dict) and isinstance(p.get("x"), int) \
                    and isinstance(p.get("y"), int):
                plots[(p["x"], p["y"])] = p
    old = {xy: (p.get(field) or 0) for xy, p in plots.items()}
    if not any(old.values()):
        return None
    segments = {}
    for start, mask in old.items():
        axial = offset_to_axial(*start)
        for direction, bit in enumerate(encoded):
            if not mask & bit:
                continue
            delta = directions[direction]
            end = axial_to_offset(axial[0] + delta[0], axial[1] + delta[1])
            end = (wrap(end[0]), end[1])
            key = tuple(sorted((start, end)))
            carriers = segments.setdefault(key, [])
            if start not in carriers:
                carriers.append(start)

    for plot in plots.values():
        if field in plot:
            plot[field] = 0

    for endpoints, carriers in segments.items():
        available = [point for point in carriers if point in plots and point[1] <= top]
        if not available:
            # A flag held by the cropped polar row can move to its revealed
            # opposite endpoint as the reciprocal edge.
            available = [
                point for point in endpoints
                if point in plots and point[1] <= top
            ]
        if not available:
            lost += 1
            continue
        carrier = available[0]
        other = endpoints[1] if endpoints[0] == carrier else endpoints[0]
        reflected_carrier = (carrier[0], top - carrier[1])
        reflected_other = (wrap(other[0]), top - other[1])
        axial = offset_to_axial(*reflected_carrier)
        direction = next((
            index for index, delta in enumerate(directions)
            if (
                wrap(axial_to_offset(axial[0] + delta[0], axial[1] + delta[1])[0]),
                axial_to_offset(axial[0] + delta[0], axial[1] + delta[1])[1],
            ) == reflected_other
        ), None)
        if direction is None:
            lost += 1
            continue
        plots[carrier][field] = (plots[carrier].get(field) or 0) | encoded[direction]
    return lost


def stage_events(lines, height):
    """`--mirror` wants a directory holding events.jsonl; give it a clean copy.

    The copy is turned north-up on the way through. The real run directory is
    never touched — this rewrites only what the throwaway reconstruction reads.

    ★ INCREMENTAL, because this was most of the mirror's lag. Re-decoding and
    re-flipping the whole journal on every publish cost 1.8 s of a ~3.5 s
    publish at turn 149 (44 MB, 23k events) and grew with the game, so the
    page painted each turn 2.5-5 s after Civilization VI began it. The
    follower's `read_events` list only ever grows, so each event is flipped
    once and kept as bytes; a turn's tile chunks are redone together whenever
    that turn gains one, because its river edges are decided across all of
    them (`remap_turn_rivers`). The file is byte-identical to a full rebuild
    (test_follow.StageIncrementalTest).
    """
    global _STAGE_CACHE
    os.makedirs(STAGE, exist_ok=True)
    top = mirror_axis(height)
    cache = _STAGE_CACHE
    if (cache is None or cache["lines"] is not lines or cache["top"] != top
            or len(lines) < cache["count"]):
        cache = {"lines": lines, "top": top, "count": 0, "out": [],
                 "dropped": [], "tiles": {}, "lost": {}}
        _STAGE_CACHE = cache
    out, dropped_by, tiles = cache["out"], cache["dropped"], cache["tiles"]

    def place(index, event):
        dropped = []
        flipped = flip_north_up(event, top, dropped)
        if flipped is not None and flipped.get("kind") == "tiles":
            flipped["height"] = top + 1
        out[index] = None if flipped is None else json.dumps(flipped).encode()
        dropped_by[index] = len(dropped)

    regroup = []
    for index in range(cache["count"], len(lines)):
        out.append(None)
        dropped_by.append(0)
        try:
            event = json.loads(lines[index])
        except Exception:
            continue
        if isinstance(event, dict) and event.get("kind") == "tiles":
            turn = event.get("turn")
            tiles.setdefault(turn, []).append(index)
            if turn not in regroup:
                regroup.append(turn)
            continue
        place(index, event)
    cache["count"] = len(lines)
    for turn in regroup:
        indices = tiles[turn]
        # Fresh copies: the reflection rewrites the chunks in place.
        chunks = [json.loads(lines[index]) for index in indices]
        remap_turn_rivers(chunks, top, "cf")
        lost = remap_turn_rivers(chunks, top)
        if lost is None:
            cache["lost"].pop(turn, None)
        else:
            cache["lost"][turn] = lost
        for index, chunk in zip(indices, chunks):
            place(index, chunk)

    newest = cache["lost"][max(cache["lost"])] if cache["lost"] else 0
    if newest:
        log(f"{newest} river segment(s) lost by the north-up reflection "
            f"(no exported plot can carry them on the flipped board)")
    dropped = sum(dropped_by)
    if dropped:
        log(f"{dropped} board object(s) on row {top + 1} dropped by the north-up "
            f"reflection (that row has no same-parity partner)")
    path = os.path.join(STAGE, "events.jsonl")
    with open(path, "wb") as handle:
        handle.write(b"\n".join(chunk for chunk in out if chunk is not None) + b"\n")
    return STAGE


def http_get(port, path, timeout=30):
    with urllib.request.urlopen(f"http://127.0.0.1:{port}{path}", timeout=timeout) as response:
        return response.read()


def http_post(port, path, payload, timeout=60):
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}{path}",
        data=payload,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return response.read()


def server_alive(port):
    try:
        http_get(port, "/status", timeout=5)
        return True
    except Exception:
        return False



def stop_visible_server():
    """Take the finished game OFF THE SCREEN.

    ⚠⚠⚠ THE TWO WINDOWS MUST NEVER SHOW DIFFERENT GAMES. This follower used to
    switch `current_run` to the new attempt and leave the previous game's board
    served, because the new run has no map to publish until the mod's first tile
    export -- which is minutes away while Civilization VI generates a map and
    reaches turn 1. For that whole window the operator's screen showed a
    FINISHED empire beside a live game's setup menu, which is exactly the thing
    a mirror cannot do: it is not "stale", it is a different game, and it reads
    as the mirror being wrong about the game in front of it.

    Measured 2026-08-10: at 21:48:25 the follower logged `following run
    civvis-20260810T214824Z` while :8610 kept serving TURN 189 of the run before
    it -- five cities and twelve units against a brand-new game still choosing
    its leader.

    So the finished game comes down at the moment the run changes. The existing
    "waiting for the run's first map export" path then brings the server back up
    on the new run as soon as it has a map. A briefly empty port is honest; a
    confidently wrong board is not.
    """
    stopped = False
    for pattern in ("play --mirror",):
        try:
            found = subprocess.run(
                ["pgrep", "-f", f"{os.path.basename(BIN)} {pattern}"],
                capture_output=True, text=True,
            ).stdout.split()
        except Exception:
            found = []
        for pid in found:
            try:
                os.kill(int(pid), signal.SIGTERM)
                stopped = True
            except Exception:
                pass
    if stopped:
        # Give it a moment to release the port so the next start is not refused.
        for _ in range(20):
            if not server_alive(PORT):
                break
            time.sleep(0.5)
        log("took the finished game off the screen; the port is free for the "
            "next one")
    return stopped


def saved_game(port, lines):
    """The board a mirror server holds, with the result its run has recorded."""
    value = json.loads(http_get(port, "/save"))
    # `/save` is a versioned envelope on current servers. Keep the historical
    # return value—the raw game—while accepting old servers that returned the
    # game directly.
    if (
        isinstance(value, dict)
        and value.get("format") == "civvis.save"
        and isinstance(value.get("game"), dict)
    ):
        value = value["game"]
    outcomes = [json.loads(line) for line in lines if b'"victory"' in line]
    return apply_game_result(value, outcomes)


def person_plays(run_dir):
    """Whether a person plays this seat: its record says whose board it is.

    Not `is_human`: the live decider holds the game's human slot too. Reads the
    cache `read_events` keeps, like `seat_clock`.
    """
    cache = _EVENT_CACHE or {}
    return (cache.get("path") == os.path.abspath(os.path.join(run_dir, "events.jsonl"))
            and cache.get("person") is True)


def name_the_first_picture(run_dir, lines):
    """Send a fresh server its own board back with what only a frame carries.

    The binary's startup mirror rebuilds the state snapshots. Who plays each
    seat comes beside a published board, so until the next turn every other
    seat read "Firaxis", CIVVIS ones too (Series 6 Game 2, 2026-12-30). So does
    the result, for a follower restarted after the win. A failure here costs
    one turn of names, never the page.
    """
    lane, rivals, seats = decider_lane(run_dir), rivals_mod(run_dir), table_seats(run_dir)
    person = person_plays(run_dir)
    if not (lane or rivals or seats or person or any(b'"victory"' in line for line in lines)):
        return
    try:
        answer = json.loads(http_post(PORT, "/load", mirror_frame_body(
            saved_game(PORT, lines), lane, rivals, seats, person)))
        if answer.get("error"):
            log(f"server refused its own board: {answer['error']}")
    except Exception as error:  # noqa: BLE001 - the next turn publishes again
        log(f"could not name the first picture's players: {error}")


def rebuild(run_dir, players):
    """Rebuild the live board and hand back its serialized Game.

    Runs on an ephemeral port so a lingering throwaway can never collide with
    the next rebuild, and at nice 10 so it never competes with the game whose
    frame budget the controller shares.
    """
    lines, _, _, height, _ = read_events(run_dir)
    stage = stage_events(lines or [], height)
    process = subprocess.Popen(
        ["nice", "-n", "10", BIN, "play", "--mirror", stage,
         "--players", str(players), "--port", "0", "--paused", "--no-open"],
        cwd=RIG, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    port, summary = None, []
    deadline = time.time() + 90
    try:
        while time.time() < deadline:
            line = process.stdout.readline()
            if not line:
                break
            line = line.strip()
            if line:
                summary.append(line)
            found = re.search(r"127\.0\.0\.1:(\d+)", line)
            if found:
                port = int(found.group(1))
                break
        if port is None:
            return None, summary
        for _ in range(60):
            if server_alive(port):
                break
            time.sleep(0.5)
        else:
            return None, summary
        return saved_game(port, lines or []), summary
    finally:
        try:
            process.send_signal(signal.SIGTERM)
            process.wait(timeout=10)
        except Exception:
            try:
                process.kill()
            except Exception:
                pass


def server_log_reason():
    """The mirror server's own last words, for a diagnostic that names a cause.

    Bounded read from the end: `server.log` is appended to across every batch
    this machine has ever run, so it is the one file here that must never be
    read whole.
    """
    path = os.path.join(RIG, "server.log")
    try:
        with open(path, "rb") as handle:
            handle.seek(0, os.SEEK_END)
            handle.seek(max(0, handle.tell() - 4096))
            tail = handle.read().decode("utf-8", "replace")
    except OSError:
        return f"no reason recorded in {path}"
    for line in reversed(tail.splitlines()):
        if line.strip():
            return line.strip()
    return f"no reason recorded in {path}"


def viewer_environment(run_dir):
    """Give only this server its table's turn-box label. None inherits the
    follower's environment, including an operator's explicit file if set."""
    if "CIVVIS_TOURNAMENT_FILE" in os.environ:
        return None
    run = Path(os.path.realpath(run_dir))
    table = run.parent
    if run.name.endswith("-global") and table.parts[-2:] == ("mirror-global", "runs"):
        table = table.parent.parent
    # A seat can be reached through a link. Check both names so a copied
    # label cannot follow another game or another part of the same game.
    if not re.fullmatch(re.escape(table.name) + r"-(?:p[0-9]+|global)", run.name):
        return None
    path = table / "series-label.json"
    try:
        mode = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(mode, dict) or mode.get("tag") != table.name:
        return None
    label = mode.get("label")
    if not isinstance(label, str) or not re.fullmatch(r"Series [1-9][0-9]* Game [1-9][0-9]*", label):
        return None
    return dict(os.environ, CIVVIS_TOURNAMENT_FILE=str(path))


def start_visible_server(run_dir, players, keep_reporting=None):
    """The window the operator is actually looking at.

    `--spectate`, not a human seat. A seat draws the lobby rail ("start new
    game", research pickers) and pops a unit-order prompt over the board for
    every idle unit — an invitation to act, on a window whose whole job is to
    show what another program is doing. The watcher is then pointed at seat 0
    with `/view`: a SEATLESS spectator gets the whole-world shot, and this world
    is 60x38 with ~160 revealed plots, so it would frame a three-city empire as
    a speck in blank ocean (see civvis-seat-framed-on-own-ground).

    `--speed`/`--turns` from the run's own seat (`seat_clock`) because the
    HUD prints them: a mirror that reports "Standard" for a game being played
    on Online is quietly wrong on screen, which is the one thing a mirror
    cannot be. They were a fixed `online`/`250`, which the first frames of
    every Standard game printed until 2026-11-03.

    `keep_reporting` is called through every wait here (`report_opening`): the
    game is holding its opening turn for this page, and a follower that went
    quiet for the boot would read as no page at all.
    """
    report = keep_reporting or (lambda: None)
    log(f"starting mirror server on :{PORT}")
    out = open(os.path.join(RIG, "server.log"), "a")
    # The staged copy, not the run directory: the server's own first read must be
    # turned north-up too, or the window is upside down until the first /load.
    lines, _, _, height, _ = read_events(run_dir)
    staged = stage_events(lines or [], height)
    speed, turns = seat_clock(run_dir)
    process = subprocess.Popen(
        ["nice", "-n", "5", BIN, "play", "--mirror", staged,
         "--players", str(players), "--port", str(PORT), "--paused", "--no-open",
         "--spectate", "--speed", speed, "--turns", str(turns),
         "--victories", "science,culture,religious,diplomatic,domination,score",
         # The page's Pause / Resume holds the Civilization VI game this
         # window shows (`civ6_control.live_pause`). Only this server carries
         # it: the throwaway rebuild server in `rebuild` is never on screen.
         "--live-pause"],
        cwd=RIG, stdout=out, stderr=subprocess.STDOUT,
        env=viewer_environment(run_dir),
        start_new_session=True,
    )
    for _ in range(60):
        if server_alive(PORT):
            name_the_first_picture(run_dir, lines or [])
            hold_the_frame()
            refresh_mirror_page(process.pid)
            # Chrome reconnects after the server answers and may restore its
            # default all-players spectator view after this first pin. Reassert
            # once the page has completed that handoff; otherwise a fresh server
            # can expose the generated world instead of the Firaxis seat's fog.
            # Reported every beat, but never longer than the old fixed sleep:
            # a slow `/status` must not stretch the handoff.
            handoff_until = time.monotonic() + HANDOFF_SECONDS
            for _ in range(round(HANDOFF_SECONDS / FAST_POLL_SECONDS)):
                report()
                left = handoff_until - time.monotonic()
                if left <= 0:
                    break
                time.sleep(min(FAST_POLL_SECONDS, left))
            hold_the_frame()
            return True
        if process.poll() is not None:
            # The status alone names no cause, and the cause is always one line
            # away in a DIFFERENT file that nothing pointed at: every refusal the
            # binary makes — a stage it will not mirror, a port already held, a
            # flag this build dropped — leaves exit 2 and an explanation on its
            # stderr, which is `server.log`. Carrying it here is the difference
            # between a transient wait and a misconfiguration, which this line
            # otherwise reports identically.
            log(f"mirror server exited during startup with status "
                f"{process.returncode}: {server_log_reason()}")
            return False
        report()
        time.sleep(1)
    return False


# The lane each run's decider said it is playing, once read: the record is
# the first line of a log that only grows, so a found answer never changes.
_DECIDER_LANES = {}


def decider_lane(run_dir):
    """The victory lane the live decider is playing, from its own record.

    `civvis_orders` opens `why.log` with a `{"kind": "genome", ...}` line whose
    `victory` is the lane it was launched on. The page prints it as our seat's
    player ("CIVVIS SwingVote"): the operator asked that a seat we control
    names the strategy actually being played (2026-11-13). Read from the
    decider's own first record, not from the supervisor's arguments, for the
    reason `civ6_ladder.decider_genome` gives: what was asked for is not
    always what was played. None until the decider has written it.
    """
    if run_dir in _DECIDER_LANES:
        return _DECIDER_LANES[run_dir]
    try:
        with open(os.path.join(run_dir, "why.log"), encoding="utf-8") as handle:
            for _ in range(20):
                line = handle.readline()
                if not line:
                    break
                if not line.startswith("{"):
                    continue
                try:
                    record = json.loads(line)
                except ValueError:
                    continue
                lane = record.get("victory")
                if record.get("kind") == "genome" and isinstance(lane, str) and lane:
                    _DECIDER_LANES[run_dir] = lane
                    return lane
    except OSError:
        pass
    return None


def mirror_frame_body(game, lane=None, rivals=None, seats=None, person=False):
    """Publish the board and its restricted, paused view in one transaction.

    `lane` rides along as `mirror_strategy` so the frame also says what our
    seat is playing, `rivals` as `mirror_rivals`, the AI mod the others play
    with, and `seats` as `mirror_seats`, the lanes of the other seats that are
    CIVVIS too. `person` rides as `mirror_person`: whoever plays the seat sees
    no other civilization's view. A server that predates a field ignores it.
    """
    body = {"game": game, "mirror_player": 0}
    if lane:
        body["mirror_strategy"] = lane
    if rivals:
        body["mirror_rivals"] = rivals
    if seats:
        body["mirror_seats"] = seats
    if person:
        body["mirror_person"] = True
    return json.dumps(body).encode()


def hold_the_frame():
    """Watch our own seat, and never simulate.

    Startup and browser handoffs can change the selected seat. Frame publishes
    carry mirror_player in /load so their seat and pause are atomic; this is
    only the startup/transport pin, never the protection for a frame update.
    """
    for path, payload in (("/view", {"player": 0}),
                          ("/spectator-status", {"paused": True})):
        try:
            http_post(PORT, path, json.dumps(payload).encode(), timeout=15)
        except Exception as error:
            log(f"could not {path}: {error}")


MIRROR_URL = f"http://127.0.0.1:{PORT}/"
# ⚠ `MIRROR_BOUNDS` was here and is gone. Nothing read it — this follower places
# no window — and what it said was wrong twice over: it described the left half
# of the display as being "beside the Civilization VI window the controller
# parks on the right", while `civ6_civvis_climb` has parked the game on the LEFT
# for every attempt it drives. The window that does exist is the dedicated
# display, and `tools/ops/civvis-display-keeper.mjs` places it.
MIRROR_ENUM_CACHE_SECONDS = 5.0
_MIRROR_ENUM_CACHE_AT = 0.0
# What Chrome last listed, and how many of its tabs were the mirror: the log
# line for a restore quotes the first, the duplicate check reads the second.
_MIRROR_LAST_LISTING = ""
_MIRROR_TAB_COUNT = 0
_MIRROR_ENUM_CACHE_VALUE = None
BROWSER_INTENT = os.environ.get(
    "CIVVIS_MIRROR_BROWSER_INTENT_FILE",
    os.path.expanduser("~/.civvis-mirror-browser-intent"))


def browser_management_enabled():
    """Only an explicit, current operator opt-in permits desktop automation.

    Read on every action so an already-running follower respects revocation.
    A missing, unreadable or invalid setting leaves the browser under manual
    control while the mirror continues serving HTTP.
    """
    try:
        with open(BROWSER_INTENT, encoding="utf-8") as handle:
            return handle.read().strip() == "managed"
    except (OSError, UnicodeError):
        return False


def chrome(script):
    # AppleScript can launch a stopped application even for a read-only query.
    # Guard the final dispatch too: intent may change after a presence check.
    if not browser_management_enabled():
        return ""
    # ⚠ A PENDING AUTOMATION CONSENT KILLED THE WHOLE FOLLOWER (2026-08-14).
    # On a host whose Terminal has never been granted control of Chrome, macOS
    # queues the osascript call behind its consent dialog. Nobody was at the
    # screen, the 30 s timeout fired, and the uncaught TimeoutExpired took the
    # follower down — so a first-boot machine lost its mirror to a dialog box.
    # `mirror_on_screen` already defines the contract for this state: an empty
    # answer means "Chrome cannot be enumerated", NOT "the tab is gone".
    try:
        done = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=30)
    except subprocess.TimeoutExpired:
        log("chrome scripting timed out; likely an unanswered Automation "
            "consent dialog — the mirror keeps serving without tab management")
        return ""
    except OSError as exc:
        log(f"chrome scripting could not run: {exc}")
        return ""
    if done.returncode != 0:
        # A silent AppleScript failure reads exactly like a healthy no-op — the
        # tab simply never changes — and an Automation (TCC) denial persists
        # for this process's whole life. One line makes it observable.
        log(f"chrome scripting failed (status {done.returncode}): "
            f"{(done.stderr or done.stdout).strip()[:200]}")
        # A failed call says nothing about the browser. Returning its error
        # text made `mirror_on_screen` read "Application isn't running (-600)"
        # as a tab list with no mirror in it, and a new window was opened over
        # the one already there (2026-11-12: five windows in sixteen minutes).
        return ""
    return (done.stdout or "").strip()


def mirror_target_url():
    """The address a mirror tab must actually open on.

    A bare mirror URL boots the LOBBY: Game Setup sidebar over a black map,
    and a lobby page never polls `/state` — restored that way, the pane reads
    "loading" forever while every server-side check stays green (2026-08-14).
    Only a URL naming the live server's instance boots the page as a spectator
    joining the running world. `/runtime` is lock-free, so asking is cheap; a
    server that cannot answer gets the bare URL, which is no worse than before.
    """
    try:
        runtime = json.loads(http_get(PORT, "/runtime", timeout=5))
        instance = runtime.get("server_instance")
        if instance:
            return f"{MIRROR_URL}?instance={instance}"
    except Exception:
        pass
    return MIRROR_URL


def mirror_on_screen(*, fresh=True):
    """Is a Chrome tab pointing at the mirror?

    Returns None when Chrome cannot be enumerated. An empty answer is NOT an
    empty browser — the enumeration fails intermittently under load, and
    treating that as "the window is gone" is what had civvis-keeper.sh opening a
    fresh window every couple of minutes and leaving the page no time to paint.

    Presence is sampled at most every five seconds by the steady-state loop.
    AppleScript enumeration is much more expensive than the local HTTP poll and
    it can briefly wait on macOS Automation, so doing it once per game poll was
    needless pressure on the same desktop that must keep Civ 6 rendering. Calls
    that repair or refresh a tab use the default fresh read.
    """
    global _MIRROR_ENUM_CACHE_AT, _MIRROR_ENUM_CACHE_VALUE
    global _MIRROR_LAST_LISTING, _MIRROR_TAB_COUNT
    if not browser_management_enabled():
        forget_mirror_presence()
        return None
    now = time.monotonic()
    if (
        not fresh
        and _MIRROR_ENUM_CACHE_AT
        and now - _MIRROR_ENUM_CACHE_AT < MIRROR_ENUM_CACHE_SECONDS
    ):
        return _MIRROR_ENUM_CACHE_VALUE
    if subprocess.run(["pgrep", "-x", "Google Chrome"], capture_output=True).returncode != 0:
        value = False
    else:
        answer = chrome('tell application "Google Chrome" to get URL of tabs of every window')
        value = None if not answer else f":{PORT}" in answer
        if answer:
            _MIRROR_LAST_LISTING, _MIRROR_TAB_COUNT = answer, answer.count(f":{PORT}")
    _MIRROR_ENUM_CACHE_AT, _MIRROR_ENUM_CACHE_VALUE = now, value
    return value


def forget_mirror_presence():
    """Drop the short browser-presence cache after we navigate a tab."""
    global _MIRROR_ENUM_CACHE_AT, _MIRROR_ENUM_CACHE_VALUE
    _MIRROR_ENUM_CACHE_AT, _MIRROR_ENUM_CACHE_VALUE = 0.0, None


def refresh_mirror_page(server_pid):
    """Give an existing mirror tab the server that just replaced its old one.

    The URL is unique to the fresh `civvis play --mirror` process, and the
    index document uses that instance to give `app.js` its own fresh URL. This
    prevents a tab that survived a verification batch from rendering the old
    client's blank or stale map. Do not activate Chrome: Firaxis needs to keep
    receiving its frame-tied events while this happens.
    """
    if mirror_on_screen() is not True:
        return
    target = f"{MIRROR_URL}?instance={server_pid}"
    chrome(f'''tell application "Google Chrome"
      set refreshed to false
      repeat with thisWindow in every window
        repeat with thisTab in every tab of thisWindow
          if not refreshed and (URL of thisTab) contains ":{PORT}" then
            set URL of thisTab to "{target}"
            set refreshed to true
          end if
        end repeat
      end repeat
    end tell''')


def frame_beside_game():
    """Where a NEW mirror window opens: the half of the screen the game is not in.

    Chrome opens a new window where its last one was. Live 2026-12-11 that was
    {0, 55, 864, 597}, on top of the Civilization VI window the climb parks at
    the top left — and a background application's window sits BEHIND the
    foreground one. So the restored mirror was on screen by every check in
    this file, with a viewer and painting each turn, and nobody could see it.

    Only the opening is placed. Where the operator drags the window afterwards
    stays theirs, and `ensure_watching` keeps a replaced tab's window where it
    was. Returns AppleScript bounds `(left, top, right, bottom)`, or None when
    the game's window or the display cannot be read or the game leaves no free
    half; the window then opens where Chrome puts it, as it always did.
    """
    try:
        from civ6_control import macos_window, popup_clear
        game = macos_window.game_window(popup_clear.GAME_PROCESS)
        desktop = macos_window.desktop_size()
    except Exception as exc:
        log(f"could not read where the game is ({exc}); Chrome places the mirror")
        return None
    if not game or not desktop:
        return None
    left, top, width, height = game
    half = desktop[0] // 2
    if width > half or height <= 0:
        return None
    beside = half if left + width / 2 < half else 0
    return beside, top, beside + half, top + height


def ensure_on_screen(misses):
    """Restore a closed mirror only while browser management is opted in.

    Leave placement and sizing to the operator, except where a NEW window
    first appears (`frame_beside_game`). The follower owns the mirror's
    availability, not the desktop layout.

    Deliberately does NOT `activate` Chrome. Civilization VI runs its turn loop
    off frame-tied events and macOS starves a background app of frames, so
    stealing the foreground every few seconds would stop the very game this
    window exists to show (civvis-civ6-computer-control).
    """
    shown = mirror_on_screen(fresh=False)
    if shown:
        close_duplicate_mirror_windows()
        return 0
    if shown is None:
        return 0
    misses += 1
    if misses < 3:                      # ~24s of agreement before acting
        return misses
    # The listing that said "absent" and the window that answers it are two
    # separate calls, and on 2026-11-12 the listing was wrong four times in
    # one game while the page was painting. So the script that opens the
    # window looks for a mirror tab itself first, in the same call, and the
    # log keeps what Chrome had listed.
    frame = frame_beside_game()
    place = ("" if frame is None else
             "set bounds of window 1 to {" + ", ".join(str(int(edge)) for edge in frame) + "}")
    log(f"mirror window is not on screen; restoring it "
        + ("where Chrome puts it " if frame is None else f"beside the game at {frame} ")
        + f"(Chrome listed: {_MIRROR_LAST_LISTING[:160]!r})")
    answer = chrome(f'''tell application "Google Chrome"
      repeat with thisWindow in every window
        repeat with thisTab in every tab of thisWindow
          if (URL of thisTab) contains ":{PORT}" then return "present"
        end repeat
      end repeat
      make new window
      {place}
      set URL of active tab of window 1 to "{mirror_target_url()}"
      return "opened"
    end tell''')
    if answer == "present":
        log("a mirror tab was there after all; no window opened")
    forget_mirror_presence()
    return 0


# Closing is rare and cheap, but it is still desktop automation beside a game
# that needs its frames: at most once a minute.
DEDUPE_HOLDOFF_SECONDS = 60.0
_MIRROR_DEDUPED_AT = 0.0


def close_duplicate_mirror_windows():
    """Keep one mirror window: close the other single-tab mirror windows.

    The follower opens a window when it believes the mirror is gone, and when
    that belief was wrong the windows piled up, each one a second page polling
    the same server (2026-11-12, operator: "many civvis windows are popping
    up ... we roughly just want the ongoing verification civvis window
    showing"). The oldest window, the lowest id, is the one the operator
    placed beside the game, so it is the one kept. Only a window whose single
    tab is the mirror is ever closed: a mirror tab inside a window with other
    tabs is somebody's browsing window and is left alone.
    """
    global _MIRROR_DEDUPED_AT
    if _MIRROR_TAB_COUNT < 2 or not browser_management_enabled():
        return 0
    now = time.monotonic()
    if _MIRROR_DEDUPED_AT and now - _MIRROR_DEDUPED_AT < DEDUPE_HOLDOFF_SECONDS:
        return 0
    _MIRROR_DEDUPED_AT = now
    answer = chrome(f'''tell application "Google Chrome"
      set mirrorIds to {{}}
      repeat with thisWindow in every window
        if (count of tabs of thisWindow) is 1 then
          if (URL of active tab of thisWindow) contains ":{PORT}" then
            set end of mirrorIds to (id of thisWindow)
          end if
        end if
      end repeat
      if (count of mirrorIds) < 2 then return "0"
      set keepId to (item 1 of mirrorIds) as integer
      repeat with windowId in mirrorIds
        if (windowId as integer) < keepId then set keepId to (windowId as integer)
      end repeat
      set closed to 0
      repeat with windowId in mirrorIds
        if (windowId as integer) is not keepId then
          close (first window whose id is (windowId as integer))
          set closed to closed + 1
        end if
      end repeat
      return closed as text
    end tell''')
    closed = int(answer) if answer.isdigit() else 0
    if closed:
        log(f"closed {closed} duplicate mirror window(s); one stays on screen")
        forget_mirror_presence()
    return closed


# A visible healthy tab re-attaches within a couple of seconds of any of this
# module's navigations, so three quarters of a minute of silence is a wedge,
# not a slow boot. An occluded or backgrounded tab also legitimately reads
# zero viewers, which is why revival acts rarely and logs every action.
REVIVE_DEAD_SECONDS = 45.0
REVIVE_HOLDOFF_SECONDS = 300.0


def mirror_viewers():
    """Pages that fetched `/state` within the server's six-second window.

    `/status` `viewers` is the one honest signal that the pane is painting:
    tab presence, port health, and the turn counter all stay green around a
    wedged client. None when the server cannot answer.
    """
    try:
        return json.loads(http_get(PORT, "/status", timeout=5)).get("viewers", 0)
    except Exception:
        return None


def ensure_watching(watch):
    """Revive a mirror tab that is present but not painting.

    A page can wedge while every other check reads green — a boot crash (the
    saved-HUD-layout dead zone held this pane on its veil for four days,
    2026-08-14), a poisoned sessionStorage handoff, a veil no fetch path can
    lift. No `/load` publish can reach the screen through a wedged client, so
    the follower owns liveness the way it owns presence. First re-point the
    tab — a full navigation reboots the client; after two revivals without a
    cure, replace the tab entirely, which also abandons its sessionStorage.
    """
    if not browser_management_enabled():
        watch.update(dead_since=None, last_revival=0.0, revivals=0)
        return
    viewers = mirror_viewers()
    if viewers is None:
        # `/status` is already the server liveness check. Avoid a second HTTP
        # request in the hot path and keep the browser check for the only case
        # where it can make a useful distinction: a present but wedged page.
        watch["dead_since"] = None
        return
    if viewers > 0:
        watch["dead_since"] = None
        watch["revivals"] = 0
        return
    if mirror_on_screen(fresh=False) is not True:
        # No tab, or Chrome could not be enumerated: presence is
        # ensure_on_screen's job, and an unreadable browser is not evidence.
        watch["dead_since"] = None
        return
    now = time.time()
    if watch["dead_since"] is None:
        watch["dead_since"] = now
        return
    if now - watch["dead_since"] < REVIVE_DEAD_SECONDS:
        return
    if now - watch["last_revival"] < REVIVE_HOLDOFF_SECONDS:
        return
    watch["last_revival"] = now
    watch["dead_since"] = now
    target = mirror_target_url()
    if watch["revivals"] >= 2:
        watch["revivals"] = 0
        log("mirror tab still not painting after re-pointing; replacing the tab")
        chrome(f'''tell application "Google Chrome"
          set doomed to {{}}
          set oldBounds to missing value
          repeat with thisWindow in every window
            repeat with thisTab in every tab of thisWindow
              if (URL of thisTab) contains ":{PORT}" then
                set end of doomed to thisTab
                if oldBounds is missing value then set oldBounds to bounds of thisWindow
              end if
            end repeat
          end repeat
          repeat with thisTab in doomed
            close thisTab
          end repeat
          make new window
          if oldBounds is not missing value then set bounds of window 1 to oldBounds
          set URL of active tab of window 1 to "{target}"
        end tell''')
        return
    watch["revivals"] += 1
    log(f"mirror tab is on screen but not painting (viewers 0 for at least "
        f"{int(REVIVE_DEAD_SECONDS)}s); re-pointing it at {target}")
    chrome(f'''tell application "Google Chrome"
      set refreshed to false
      repeat with thisWindow in every window
        repeat with thisTab in every tab of thisWindow
          if not refreshed and (URL of thisTab) contains ":{PORT}" then
            set URL of thisTab to "{target}"
            set refreshed to true
          end if
        end repeat
      end repeat
    end tell''')


def report_shown(run_dir, game_turn, report, status=None):
    """Tell the live game which turn the page has painted (`mirror_sync`).

    The game does not end a played turn until the page shows it, so this is
    asked often (`FAST_POLL_SECONDS`) and the report is rewritten whenever it
    changes and at least once a second besides: a report that stops changing
    is a follower that stopped, and the game stops waiting for it.

    Returns whether the page's server answered. `status` is one it already
    gave (`report_opening`).
    """
    if status is None:
        status = page_status()
    if status is None:
        return False
    viewers = status.get("viewers")
    shown = (os.path.basename(run_dir), game_turn, status.get("turn"),
             status.get("frames_painted"), viewers if isinstance(viewers, int) else None)
    _write_report(shown, report)
    return True


def page_status():
    """The mirror server's `/status`, or None while nothing answers."""
    try:
        status = json.loads(http_get(PORT, "/status", timeout=1))
    except Exception:
        return None
    return status if isinstance(status, dict) else None


def _write_report(shown, report, pending=False):
    now = time.time()
    if shown == report.get("shown") and now - report.get("at", 0.0) < 1.0:
        return
    try:
        mirror_sync.write_shown(*shown, now=now, pending=pending)
    except OSError:
        return
    report["shown"], report["at"] = shown, now


def report_pending(run_dir, game_turn, report):
    """Tell the live game this run's page is coming but shows nothing yet.

    ★ Operator 11-02: the videos "jump from turn 1 to turn 5. 2, 3, 4 should
    all be present. no turns skipped". The server cannot start before the
    game's first map export (turn 1); it then boots and the browser reloads,
    ~4 s the opening played through at ~1 s a turn while this follower said
    nothing -- and no report is "no page", which the game does not wait for.
    Every 11-02 game's page went from turn 1 to turn 3, 4 or 5. A pending
    report shows turn 0 (`mirror_sync.shown_turn`): the game holds turn 1
    until the page paints it.
    """
    _write_report((os.path.basename(run_dir), game_turn, None, None, None),
                  report, pending=True)


def report_opening(run_dir, game_turn, report):
    """`report_shown` while this run's page comes up: pending until it paints.

    A server whose page has not drawn yet (none attached, or the browser still
    reloading) would report its published turn as shown, and release the
    opening before the page drew it. After the handoff `report_shown` alone
    decides, so a seat with no page at all waits only this long.
    """
    status = page_status()
    if (status is not None and status.get("viewers")
            and status.get("frames_painted") is not None):
        report_shown(run_dir, game_turn, report, status)
    else:
        report_pending(run_dir, game_turn, report)


def await_board(run_dir, published_turn, published_size, published_at, report):
    """Wait out one upkeep poll, but return the moment the board moves.

    The main loop's upkeep (window placement, the browser, the newest run)
    stays at `POLL_SECONDS`; the event tail is incremental and cheap, so it is
    read every `FAST_POLL_SECONDS` meanwhile, with the same publish rule the
    loop applies, and the page's painted turn is reported on the same beat.
    """
    until = time.time() + POLL_SECONDS
    game_turn = published_turn
    while True:
        report_shown(run_dir, game_turn, report)
        left = until - time.time()
        if left <= 0:
            return
        time.sleep(min(FAST_POLL_SECONDS, left))
        lines, turn, _, _, _ = read_events(run_dir)
        if lines is None:
            return
        game_turn = turn
        size = getattr(lines, "board_revision", len(lines))
        if turn is not None and turn != published_turn:
            return
        if (published_size is not None and size != published_size
                and time.time() - published_at >= MIN_REPUBLISH_SECONDS):
            return


def write_status(**fields):
    fields["written"] = time.strftime("%FT%TZ", time.gmtime())
    try:
        with open(STATUS, "w") as handle:
            json.dump(fields, handle, indent=2)
    except OSError:
        pass


def main():
    log(f"following {RUNS} -> http://127.0.0.1:{PORT}/")
    current_run, published_turn, published_size, published_at = None, None, None, 0.0
    published_count, misses = 0, 0
    awaiting_export = False
    watch = {"dead_since": None, "last_revival": 0.0, "revivals": 0}
    report, upkept_at = {}, 0.0

    while True:
        if os.path.exists(OPERATOR_HALT):
            # Exit rather than idle: the interactive host restarts the
            # follower with the next session, and an exited follower cannot
            # revive Chrome windows or mirror servers over a halted machine.
            log("operator halt in force; the follower exits with its session")
            if server_alive(PORT):
                stop_visible_server()
            return
        # Window upkeep keeps its own pace: a pass that `await_board` cut
        # short because the board moved goes straight to the publish.
        if time.time() - upkept_at >= POLL_SECONDS:
            misses = ensure_on_screen(misses)
            ensure_watching(watch)
            upkept_at = time.time()
        run_dir, mtime = newest_run()
        if run_dir is None:
            log("no run directory yet")
            time.sleep(POLL_SECONDS)
            continue

        # A game the operator paused is quiet on purpose and is still the game
        # on screen; taking its page down would take the Resume button with it.
        stale = ((time.time() - mtime) > RUN_FRESH_SECONDS
                 and not live_pause.requested())
        if run_dir != current_run:
            log(f"following run {os.path.basename(run_dir)}"
                + (" (already idle; leaving the port free until it says more)"
                   if stale else ""))
            # ⚠ Take the PREVIOUS game down before adopting this one. Leaving it
            # served makes the two windows show different games for as long as
            # the new attempt takes to export a map. See `stop_visible_server`.
            if current_run is not None and server_alive(PORT):
                stop_visible_server()
            current_run, published_turn, published_size = run_dir, None, None
            awaiting_export = False

        # A game we have finished playing and finished studying should not go on
        # occupying the screen. `stale` means this run has written nothing for
        # RUN_FRESH_SECONDS -- it is over, and the supervisor is between games
        # (pulling, building) rather than about to say more. Take it down and
        # leave the port free until the next attempt has a map.
        #
        # ⚠⚠ THE `continue` IS UNCONDITIONAL ON PURPOSE. Until 2026-08-17 this
        # whole branch was gated on `server_alive(PORT)`, so the tick that
        # followed a teardown found the port free, fell through to the start
        # path below -- which has no staleness guard of its own -- and re-served
        # the very game just taken off the screen. The follower then oscillated
        # forever at a fixed cost: take down, start, take down, start, one
        # 21 MB `civvis play` process spawned every ~6 seconds for as long as
        # the seat sat between games. Measured on the idle
        # science-domination-20260817T010000Z seat: the mirror pid advanced
        # 38418 -> 38584 -> 38620 -> 38657 inside 20 seconds, and the browser
        # tab pointing at `?instance=<server_pid>` was stale the moment it
        # loaded, because that pid had already been replaced.
        if stale:
            if server_alive(PORT):
                log(f"run {os.path.basename(run_dir)} has been idle for "
                    f"{int(RUN_FRESH_SECONDS)}s; taking its finished game down")
                stop_visible_server()
            time.sleep(POLL_SECONDS)
            continue

        lines, turn, players, _, tiles = read_events(run_dir)
        if lines is None:
            time.sleep(POLL_SECONDS)
            continue
        # EventLines separates board-changing exports from the mod's diagnostic
        # chatter.  Test doubles and older callers still return a plain list, so
        # their length remains a safe fallback.
        size = getattr(lines, "board_revision", len(lines))

        if not server_alive(PORT):
            # ⚠⚠ SPAWNING HERE BEFORE THE FIRST EXPORT COSTS THE GAME ITS FRAMES.
            #
            # `civvis play --mirror` REFUSES a stage with no revealed plots and
            # exits 2 (`src/main.rs`, "has no tiles to mirror"). That is the
            # ORDINARY state of a run for its first minutes — the mod exports
            # every `TileExportEvery` turns and the game has to generate a map
            # and reach turn 1 first — so this branch used to relaunch a 21 MB
            # binary that loads the whole game database once per POLL_SECONDS,
            # forever, and log a line carrying none of that.
            #
            # Measured on run civvis-20260807T134625Z: 40 spawn-and-die cycles
            # in the four minutes while Civilization VI was still generating its
            # map — precisely the window `docs/CIV6_COMPUTER_CONTROL.md` records
            # as frame-budget-critical, where a background application starved of
            # frames is how this project's turn loop stops dead and reads as a
            # slow machine.
            #
            # `rebuild` has always tolerated this exact condition ("Usually 'no
            # tiles to mirror' on a run that has not exported yet"); only the
            # server-start path did not. The guard is one-directional on purpose:
            # no `tiles` event PROVES `revealed_count() == 0`, so it suppresses
            # only launches that are certain to fail. A stage that has tiles and
            # still refuses goes down the reporting path below, unchanged.
            if not tiles:
                if not awaiting_export:
                    log("waiting for the run's first map export before starting "
                        "the mirror server; the game has exported no tiles yet")
                    awaiting_export = True
                # The game must not play its opening past a page still to come.
                report_pending(run_dir, turn, report)
                time.sleep(POLL_SECONDS)
                continue
            awaiting_export = False
            if start_visible_server(
                    run_dir, players,
                    keep_reporting=lambda: report_opening(run_dir, turn, report)):
                published_turn, published_size = turn, size
                published_at = time.time()
                # Straight on to the next turn's publish: the game holds each
                # opening turn for the page, so a fixed sleep here is a second
                # of turn 2 waiting on nothing.
                await_board(run_dir, published_turn, published_size, published_at, report)
            else:
                log(f"mirror server did not come up on :{PORT}")
                time.sleep(POLL_SECONDS)
            continue

        since = time.time() - published_at
        turn_moved = turn is not None and turn != published_turn
        grew = published_size is not None and size != published_size
        if not (turn_moved or (grew and since >= MIN_REPUBLISH_SECONDS)):
            await_board(run_dir, published_turn, published_size, published_at, report)
            continue

        game, summary = rebuild(run_dir, players)
        if game is None:
            # Usually "no tiles to mirror" on a run that has not exported yet.
            log("rebuild produced no board: " + " | ".join(summary[-2:]))
            published_size = size
            time.sleep(POLL_SECONDS)
            continue

        try:
            body = mirror_frame_body(game, decider_lane(run_dir), rivals_mod(run_dir),
                                     table_seats(run_dir), person_plays(run_dir))
            answer = json.loads(http_post(PORT, "/load", body))
        except Exception as error:
            log(f"could not publish: {error}")
            time.sleep(POLL_SECONDS)
            continue

        if answer.get("error"):
            log(f"server refused the board: {answer['error']}")
            time.sleep(POLL_SECONDS)
            continue

        hold_the_frame()
        published_turn, published_size, published_at = turn, size, time.time()
        published_count += 1
        detail = next((s for s in summary if s.startswith("empire:")), "")
        log(f"turn {answer.get('turn')} on screen — {detail or 'no empire summary'}")
        write_status(
            run=os.path.basename(run_dir), turn=answer.get("turn"),
            cities=len(answer.get("cities") or []), units=len(answer.get("units") or []),
            port=PORT, publishes=published_count, run_idle=stale,
        )
        await_board(run_dir, published_turn, published_size, published_at, report)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(0)
