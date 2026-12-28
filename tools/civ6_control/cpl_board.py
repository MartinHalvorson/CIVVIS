"""Read the private turn-one BBM grid and verify a local replay file."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
from pathlib import Path

FORMAT = "cpl-bbm-board-1"
DEPLOYED = "cpl-bbm-board-2"
FILE = "opening.json"
KINDS = {"t": "TERRAIN_", "f": "FEATURE_", "r": "RESOURCE_", "i": "IMPROVEMENT_"}
FIELDS = ("terrain", "feature", "resource", "quantity", "continent", "rivers", "cliffs",
          "flags", "lowland", "improvement")


def require(ok, reason):
    if not ok:
        raise ValueError(f"invalid opening grid ({reason})")


def read_grid(text, board):
    """Recompute the observer's independent rolling fingerprint in plot order."""
    match = re.fullmatch(r"(\d+)x(\d+)/(\d+)", board)
    require(match, "missing host fingerprint")
    width, height, expected = map(int, match.groups())
    require(0 < width <= 256 and 0 < height <= 256, "grid size")
    wrap, complete, checksum = None, False, 0
    cells, kinds, used, names = [], {}, set(), set()
    for line in text.splitlines():
        if not line.startswith(("CPLGRID", "CPLTYPE", "CPLTILES")):
            continue
        key, *args = line.split()
        require(not complete, "more than one grid")
        if key == "CPLGRID":
            require(wrap is None and len(args) == 4 and args[:3] == ["1", str(width), str(height)]
                    and args[3] in ("0", "1"), "unexpected header")
            wrap = args[3] == "1"
            continue
        require(wrap is not None, "missing header")
        if key == "CPLTYPE":
            require(len(args) == 3, "type fields")
            kind, number, name = args
            require(kind in KINDS and number.isdecimal() and name.startswith(KINDS[kind])
                    and re.fullmatch(r"[A-Za-z0-9_]+", name), "unknown type")
            code = kind, int(number)
            require(code not in kinds and name not in names, "duplicate type")
            kinds[code] = name
            names.add(name)
        elif key == "CPLGRIDEND":
            require(args == [str(width * height)] and len(cells) == width * height, "truncated grid")
            complete = True
        elif key == "CPLTILES":
            require(2 <= len(args) <= 13 and args[0] == str(len(cells)), "missing or repeated plots")
            for word in args[1:]:
                fields = word.split(",")
                require(len(fields) == len(FIELDS) and len(cells) < width * height, "plot fields")
                t, f, r, n, continent, river, cliff, flags, lowland, imp = map(int, fields)
                require(t >= 0 and min(f, r, imp, continent) >= -1 and 0 <= n <= 65535
                        and 0 <= river < 8 and 0 <= cliff < 8 and 0 <= flags < 32
                        and -1 <= lowland <= 2, "out of range plot")
                for value in (t, f, r, n, flags & 1):
                    checksum = (checksum * 65599 + value + 1) % 2147483647
                resolved = []
                for code in (("t", t), ("f", f), ("r", r), ("i", imp)):
                    if code[1] < 0:
                        resolved.append(None)
                    else:
                        require(code in kinds, f"unresolved type {code}")
                        used.add(code)
                        resolved.append(kinds[code])
                cells.append([*resolved[:3], n, continent, river, cliff, flags, lowland, resolved[3]])
        else:
            raise ValueError("unknown opening grid record")
    require(complete and kinds.keys() == used, "incomplete grid or unused types")
    require(checksum == expected, "board fingerprint mismatch")
    return dict(width=width, height=height, wrap_x=wrap, fields=list(FIELDS), tiles=cells)


def armies(observed, board):
    """Canonical host order, even if minor player IDs are sparse."""
    seats = list(enumerate(board["starts"]))
    seats.extend((slot, board["minors"][name]) for slot, name in board["minor_seats"])
    keys = {name for name in observed if name.startswith("army.")}
    require(keys == {f"army.{i}" for i, _ in seats}, "missing or extra starting army")
    result, military = [], set()
    for seat, anchor in seats:
        fields = observed[f"army.{seat}"].split(",")
        require(fields == sorted(fields) and len(fields) == (2 if seat < 8 else 3), "unexpected army size or order")
        entries = []
        anchors = []
        for field in fields:
            match = re.fullmatch(r"(CITY|UNIT_[A-Z0-9_]+)@(0|[1-9][0-9]?):(0|[1-9][0-9]?)", field)
            require(match, "invalid army record")
            name, x, y = match.groups()
            x, y = int(x), int(y)
            require(x < board["width"] and y < board["height"], "army outside grid")
            if name in ("CITY", "UNIT_SETTLER"):
                require(seat >= 8 or name == "UNIT_SETTLER", "settled major")
                anchors.append([x, y])
            else:
                require(name in {"UNIT_WARRIOR", "UNIT_GAUL_GAESATAE", "UNIT_AZTEC_EAGLE_WARRIOR",
                                 "UNIT_CVS_TAINO_UU"} and (seat < 8 or name == "UNIT_WARRIOR"),
                        "unexpected opening soldier")
                require((x, y) not in military, "overlapping soldiers")
                military.add((x, y))
            entries.append([name, x, y])
        require(anchors == [anchor], "army disagrees with starting plot")
        result.append(entries)
    return result


def opening(text, observed, requested):
    require(observed.get("opening_turn") == "1" and observed.get("grid") == "v1", "wrong turn or version")
    grid = read_grid(text, observed["board"])
    occupied = set()

    def start(coords):
        x, y = map(int, coords)
        require(0 <= x < grid["width"] and 0 <= y < grid["height"], "plot outside grid")
        require((x, y) not in occupied, "duplicate starting plot")
        occupied.add((x, y))
        return [x, y]

    leaders, starts = [], []
    for seat in range(8):
        leader = observed[f"leader.{seat}"]
        require(re.fullmatch("LEADER_[A-Z0-9_]+", leader) and leader not in leaders, "duplicate or unknown leader")
        require(int(observed[f"team.{seat}"]) == requested["Teams"][seat], "team drift")
        leaders.append(leader)
        starts.append(start(observed[f"start.{seat}"].split(",")))
    require(leaders == requested.get("DraftLeaders", leaders), "draft drift")
    minors = {}
    for row in observed["minors"].split(","):
        name, coords = row.split("@")
        require(re.fullmatch("CIVILIZATION_[A-Z0-9_]+", name) and name not in minors, "bad city-state")
        minors[name] = start(coords.split(":"))
    require(len(minors) == 12, "city-state count")
    minor_seats = {}
    for row in observed["minor_seats"].split(","):
        ident, name = row.split(":")
        seat = int(ident)
        require(8 <= seat < 64 and seat not in minor_seats and name in minors, "bad city-state seat")
        minor_seats[seat] = name
    require(set(minor_seats.values()) == set(minors) and len(minor_seats) == 12, "city-state seat count")
    features = {tile[1] for tile in grid["tiles"]}
    wonders = observed["wonders"].split(",")
    require(all(w in features for w in wonders) and not features.intersection(
        requested["GameValues"]["EXCLUDE_NATURAL_WONDERS"]), "natural wonder drift")
    require(str(requested["MapSeed"]) == observed["seed"]
            and str(requested["GameSeed"]) == observed["sync_seed"], "seed drift")
    board = dict(format=FORMAT, map=requested["PracticeMap"], board=observed["board"],
                 map_seed=requested["MapSeed"], game_seed=requested["GameSeed"],
                 teams=list(requested["Teams"]), leaders=leaders, starts=starts,
                 minors=minors, minor_seats=[[n, minor_seats[n]] for n in sorted(minor_seats)],
                 wonders=wonders, **grid)
    if any(key.startswith("army.") for key in observed):
        board.update(format=DEPLOYED, armies=armies(observed, board))
    return board


def archive(out: Path, game: dict, *, verify=False):
    records = (out / "Automation.log").read_text(errors="replace")
    settings = {}
    for line in records.splitlines():
        if line.startswith("CIVVISCPL "):
            key, separator, value = line[10:].partition("=")
            require(separator and key not in settings, "repeated opening setting")
            settings[key] = value
    require(settings == game["observed"], "opening readback differs from the log")
    data = opening(records, settings, game["requested"])
    raw = (json.dumps(data, sort_keys=True, separators=(",", ":")) + "\n").encode("utf-8")
    receipt = dict(format=data["format"], tiles=len(data["tiles"]), sha256=hashlib.sha256(raw).hexdigest())
    file = out / FILE
    if verify:
        require(receipt == game.get("opening") and file.read_bytes() == raw, "archive differs from the opening")
    else:
        fd = os.open(file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "wb") as stream:
            stream.write(raw)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    arg = parser.parse_args()
    try:
        game = json.loads((arg.directory / "match.json").read_text())
        print(json.dumps(archive(arg.directory, game, verify=True)))
    except (ValueError, TypeError, KeyError, IndexError, OSError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
