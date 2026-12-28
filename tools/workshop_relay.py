#!/usr/bin/env python3
"""Replay one stopped Single Player desktop session through a trusted Workshop build.

    python3 tools/workshop_relay.py STAGE/content CIVVIS_ORDERS SESSION

Run before the app next tidies its old order databases. Compare every planner
row with the desktop decision, then apply the same government guard and compare
the published rows and last ready frame of each turn. This measures decisions
on recorded observations. The game can still refuse a published action.
"""
from __future__ import annotations

import argparse
from collections import Counter
from contextlib import closing
import hashlib
from itertools import zip_longest
import json
from pathlib import Path
import shutil
import sqlite3
import tempfile

import civ6_brain as brain
import civ6_embedded_orders as worker
import civ6_solo as app
from civ6_control import install, solo
import workshop_benchmark as benchmark
import workshop_campaign as campaign
import workshop_dispatch as dispatch


def setup(folder: Path, db: sqlite3.Connection) -> tuple[str, dict[int, tuple[str, str]]]:
    with (folder / "events.jsonl").open("rb") as log:
        games, restored = [], set()
        for event in map(json.loads, log):
            if event["kind"] == "solo_game":
                games.append(event)
            elif event["kind"] == "solo_alive":
                restored.update(event["alive_seats"])
    if len(games) != 1:
        raise ValueError("expected one game load in this desktop recording")
    game = games[0]
    tag, seats, choice = game["run"], game["seats"], game["lineup"]
    if not isinstance(tag, str) or not tag or "/" in tag or "\\" in tag:
        raise ValueError("invalid desktop session")
    if (not isinstance(seats, list) or not seats or any(type(s) is not int or s not in solo.SEATS for s in seats)
            or len(set(seats)) != len(seats)):
        raise ValueError("invalid computer seats")
    # A defeated rival still counts for the draw and the other seats' tables.
    # Require a replay for every rival alive on load or liberated later.
    active = set(game.get("alive_seats", seats)) | restored
    if not active or not active <= set(seats):
        raise ValueError("inconsistent active seats")
    load = game["load_id"]
    if not load or list(db.execute("SELECT run, load_id FROM solo_load")) != [(tag, load)]:
        raise ValueError("orders database belongs to another load")
    lanes = solo.planner_lanes()
    if choice in app.GOAL_LINEUPS:
        # The app records the assigned specialists in the load transaction.
        # An adaptive slot has no saved victory.
        saved = list(db.execute("SELECT seat,plan FROM solo_plans WHERE load_key=?", (load,)))
        choices = dict(saved)
        if (len(choices) != len(saved) or not choices.keys() <= set(seats)
                or not set(choices.values()) <= set(app.AGENT_FOR_GOAL.values())):
            raise ValueError("inconsistent assigned seats")
        agents = {s: choices.get(s, "jack") for s in seats}
    elif choice == "site" or choice in lanes:
        drawn = game["site_agents"] if choice == "site" else {str(s): choice for s in seats}
        if not isinstance(drawn, dict) or not all(drawn.get(str(s)) in lanes for s in seats):
            raise ValueError("missing strategy for a computer seat")
        agents = app.Table.site_agents(seats, dict(game, site_agents=drawn))
    else:
        raise ValueError("unknown Workshop lineup")
    live = game.get("live_rules", False)
    if type(live) is not bool or not set(agents.values()) <= lanes.keys():
        raise ValueError("invalid Workshop plan")
    plans = {}
    for seat in active:
        name = agents[seat]
        table = app.told(agents, seat, game.get("no_religion", ()))
        plans[seat] = (lanes[name] if live else "workshop:" + name, table)
    return tag, plans


def compare(rows, other, where: str) -> None:
    for index, (a, b) in enumerate(zip_longest(rows, other)):
        if a != b:
            raise ValueError(f"{where} differs at row {index + 1}")


def check_seat(folder: Path, db: sqlite3.Connection, planner: worker.PackagedPlanner, seat: int,
               name: str, plan: str, table: str, binary: str, controller: str) -> dict:
    log = folder / name / "events.jsonl"
    # The game supplies a slot number and a normalized hash of the Lua
    # controller the desktop connection actually used.
    with log.open("rb") as stream:
        for event in map(json.loads, stream):
            if event["kind"] == "seat":
                if (event["local_player"] != seat or event["run"] != name
                        or event.get("agent_body_sha256") != controller):
                    raise ValueError(f"seat {seat} controller or session changed")
                break
            if event["kind"] == "state":
                raise ValueError(f"seat {seat} has a board before setup")
        else:
            raise ValueError(f"seat {seat} has no setup")
    planner.start_match(seat)
    governments = set()
    ready = {}
    counts = Counter(frames=0, replans=0, rows=0, unit=0, government_held=0)
    digest = hashlib.sha256()
    with (folder / name / "decisions.jsonl").open("rb") as decisions:
        for frame, logged in zip_longest(worker.frames(log, 0), map(json.loads, decisions)):
            if frame is None or logged is None:
                raise ValueError(f"seat {seat} has unmatched decisions and observations")
            stamp, events = frame
            turn, number = stamp["turn"], stamp["frame"]
            where = f"seat {seat} turn {turn} frame {number}"
            decision = logged["decision"]
            if (stamp["seat"] != seat or logged["run"] != name or logged["binary_on_disk_sha256"] != binary
                    or (decision["turn"], decision["frame"]) != (turn, number)):
                raise ValueError(f"{where} desktop worker or decision changed")
            state = json.loads(events.rstrip().rsplit(b"\n", 1)[-1])
            if state["run"] != name or not 0 <= number < 990:
                raise ValueError(f"{where} invalid board identity")
            if number != ready.get(turn, (-1, 0))[0] + 1:
                raise ValueError(f"{where} missing earlier frame")
            reply = planner.ask(dict(stamp, format="tsv", plan=plan, table=table), events)
            rows = dispatch._rows(reply, stamp)
            recorded = [tuple(q[k] for k in ("kind", "subject", "verb", "x", "y")) for q in logged["orders"]]
            compare(rows, recorded, where + " desktop decision")
            sent, held = brain.guard_government_orders(state, rows, governments)
            published = db.execute(
                "SELECT seq,kind,subject,verb,x,y FROM orders WHERE run=? AND turn=? AND frame=? ORDER BY seq",
                (name, turn, number))
            start = number * brain.FRAME_SEQ_STRIDE
            compare(((start + i, *row) for i, row in enumerate(sent)), published, where + " database")
            ready[turn] = (number, len(sent))
            counts.update(frames=1, replans=int(number > 0), rows=len(sent), unit=sum(row[0] == "unit" for row in sent),
                          government_held=len(held))
            digest.update(json.dumps([turn, number, sent], separators=(",", ":")).encode() + b"\n")
    actual = list(db.execute("SELECT turn,frame,count FROM ready WHERE run=? ORDER BY turn", (name,)))
    if not ready or actual != [(t, *value) for t, value in sorted(ready.items())]:
        raise ValueError(f"seat {seat} ready frames differ")
    return dict(plan=plan, **counts, orders_sha256=digest.hexdigest())


def verify(content: Path, native: Path, folder: Path) -> dict:
    controller = solo.body_sha256(content)
    if not controller:
        raise ValueError("missing Workshop controller")
    binary = campaign.digest(native)
    scripts = benchmark.identity(content)
    # A read-only SQLite connection can still create sidecar files. Work
    # on a copy, including the WAL of the stopped session when present.
    with tempfile.TemporaryDirectory() as scratch:
        dbfile = Path(scratch) / "orders.sqlite"
        shutil.copyfile(folder / dbfile.name, dbfile)
        wal = folder / "orders.sqlite-wal"
        if wal.exists():
            shutil.copyfile(wal, dbfile.with_name(wal.name))
        with closing(sqlite3.connect(dbfile.as_uri() + "?mode=ro", uri=True)) as db:
            tag, plans = setup(folder, db)
            results = {}
            with worker.PackagedPlanner(content) as planner:
                for seat, (plan, table) in sorted(plans.items()):
                    name = install.hotseat_seat_tag(tag, seat)
                    results[seat] = check_seat(folder, db, planner, seat, name, plan, table, binary, controller)
            runs = {install.hotseat_seat_tag(tag, s) for s in plans}
            recorded = {run for run, in db.execute("SELECT DISTINCT run FROM ready")}
            # Frames 990 and above are out-of-band harness messages.
            count, = db.execute("SELECT count(*) FROM orders WHERE frame < 990").fetchone()
            if runs != recorded or count != sum(q["rows"] for q in results.values()):
                raise ValueError("unmatched published orders or seats")
    if (scripts != benchmark.identity(content) or controller != solo.body_sha256(content)
            or binary != campaign.digest(native)):
        raise ValueError("worker or Workshop files changed during replay")
    return dict(**scripts, agent_body_sha256=controller, native_sha256=binary, seats=results)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("content", type=Path)
    ap.add_argument("native", type=Path, help="the recorded desktop worker, checked by digest only")
    ap.add_argument("session", type=Path)
    args = ap.parse_args()
    try:
        print(json.dumps(verify(args.content, args.native, args.session), indent=2, sort_keys=True))
    except (KeyError, OSError, TypeError, ValueError, RuntimeError, sqlite3.Error) as exc:
        ap.error(str(exc))


if __name__ == "__main__":
    main()
