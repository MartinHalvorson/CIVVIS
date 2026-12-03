#!/usr/bin/env python3
"""Audit T9 Deity turn-one coverage without starting, stopping, or uploading a capture."""

import argparse
import json
import re
from datetime import datetime
from pathlib import Path


RUN = re.compile(r"civvis-t9-\d{8}T\d{6}Z")
RECORDER = re.compile(r"^(\S+) \[recorder (\d+)\] (.+)$")
SEGMENT = re.compile(r" → .*/staging/(\S+?)/(\S+?)\.(\d+)\.mp4(?: |$)")
REFUSAL = re.compile(r"^(\S+) \[keeper\] (\S+): (NOT recording .+|cannot start recorder: .+)$")
VICTORIES = {"conquest": True, "score": True, "culture": False,
             "diplomatic": False, "religious": False, "technology": False}
PROFILE = ("difficulty", "map", "size", "speed", "players", "victories")
IDENTITY = (*PROFILE, "leader", "game_seed", "map_seed")
T9_DEITY = ("DIFFICULTY_DEITY", "Pangaea.lua", "MAPSIZE_DUEL", "GAMESPEED_ONLINE", 2, VICTORIES)


def clock(value):
    if isinstance(value, str):
        try:
            stamp = datetime.fromisoformat(value.replace("Z", "+00:00"))
            return stamp if stamp.tzinfo is not None else None
        except ValueError:
            pass
    return None


def lines(path):
    try:
        with path.open(encoding="utf-8", errors="replace") as handle:
            for line in handle:
                if line.endswith("\n"):
                    yield line.rstrip("\n")
    except FileNotFoundError:
        pass


def rows(path, wanted):
    for line in lines(path):
        if not wanted(line):
            continue
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict):
            yield row


def native_board(events, tag):
    seat = board = outcome = None
    for row in rows(events, lambda line: '"seat"' in line or '"victory"' in line
                    or (board is None and '"state"' in line)):
        if row.get("ctx") != "agent" or row.get("run") != tag or not clock(row.get("utc")):
            continue
        kind = row.get("kind")
        if kind == "seat" and row.get("is_human") is True and seat is None:
            seat = row
        if kind == "state" and board is None and type(row.get("turn")) is int and row["turn"] >= 1:
            board = {"turn": row["turn"], "utc": row["utc"]}
        if kind == "victory" and type(row.get("won")) is bool:
            outcome = {key: row.get(key) for key in ("won", "turn", "victory_type", "utc")}
    return seat, board, outcome


def continued_outcome(run_root, root_tag, original_seat):
    """Follow only a saved-game link backed by the original native seat identity."""
    previous = root_tag
    while True:
        path = run_root / previous / "native-recovery-save/manifest.json"
        try:
            receipt = json.loads(path.read_text())
        except (FileNotFoundError, ValueError):
            return None, None
        if (not isinstance(receipt, dict) or receipt.get("schema") != 1
                or receipt.get("root_tag") != root_tag or receipt.get("frozen_tag") != previous):
            return None, None
        child = receipt.get("continuation_tag")
        ordinal = int(previous.rsplit("-cont", 1)[1]) + 1 if previous != root_tag else 1
        if child != f"{root_tag}-cont{ordinal}":
            return None, None
        seat, _, outcome = native_board(run_root / child / "events.jsonl", child)
        if seat is None or any(seat.get(key) != original_seat.get(key) for key in IDENTITY):
            return None, None
        if outcome:
            return child, outcome
        previous = child


def recorder_sessions(path, tags):
    sessions = {tag: [] for tag in tags}
    active = {}
    for line in lines(path):
        match = RECORDER.match(line)
        if not match:
            continue
        stamp, pid, message = match.groups()
        if message.startswith("recording "):
            active.pop(pid, None)  # A later, unrelated recording can reuse a PID.
            target = SEGMENT.search(message)
            if target and target[1] == target[2] and target[2] in sessions and clock(stamp):
                row = {"pid": int(pid), "segment": int(target[3]), "started_at": stamp,
                       "native_window_spans": []}
                active[pid] = row
                sessions[target[2]].append(row)
        if pid not in active or clock(stamp) is None:
            continue
        row = active[pid]
        spans = row["native_window_spans"]
        attaches = message.startswith("civ: capturing window ")
        stops = message.startswith(("civ: stream stopped", "civ: window resized", "stopping:", "finished:"))
        if (attaches or stops) and spans and "detached_at" not in spans[-1]:
            spans[-1]["detached_at"] = stamp
        if attaches:
            spans.append({"attached_at": stamp})
        if message.startswith("finished:"):
            del active[pid]
    return sessions


def keeper_refusals(path, tags):
    result = {tag: [] for tag in tags}
    for line in lines(path):
        if "NOT recording" not in line and "cannot start recorder:" not in line:
            continue
        match = REFUSAL.match(line)
        if match and match[2] in result and clock(match[1]):
            result[match[2]].append({"utc": match[1], "reason": match[3]})
    return result


def export_covering(win, exports):
    if not win or win["won"] is not True or type(win["turn"]) is not int or win["turn"] < 1:
        return None
    final = win["turn"]
    for entry in reversed(exports):
        proof = entry.get("quality")
        if not isinstance(proof, dict) or proof.get("schema") != "civvis_full_game_video/v2":
            continue
        if (proof.get("game_id") != entry.get("game_id") or proof.get("all_turns") is not True
                or proof.get("first_turn") != 1 or proof.get("final_turn") != final
                or proof.get("covered_turns") != final):
            continue
        offsets = proof.get("turn_offsets_seconds")
        if not isinstance(offsets, dict) or not all(str(turn) in offsets for turn in range(1, final + 1)):
            continue
        path = entry.get("master")
        file_proof = proof.get("master_file")
        matches = False
        if isinstance(path, str) and isinstance(file_proof, dict):
            try:
                stat = Path(path).stat()
                matches = (stat.st_size, stat.st_mtime_ns) == (
                    file_proof.get("size_bytes"), file_proof.get("mtime_ns"))
            except OSError:
                pass
        return {"master": path, "current_file_matches_receipt": matches,
                "first_turn": 1, "final_turn": final, "receipt_utc": entry.get("utc")}
    return None


def audit(run_root, recorder_log, keeper_log, publish_log, tags):
    sessions = recorder_sessions(recorder_log, tags)
    refusals = keeper_refusals(keeper_log, tags)
    exports = {tag: [] for tag in tags}
    for entry in rows(publish_log, lambda line: "civvis-t9-" in line):
        game_id = entry.get("game_id")
        if isinstance(game_id, str) and game_id in exports:
            exports[game_id].append(entry)
    for tag in tags:
        seat, board, outcome = native_board(run_root / tag / "events.jsonl", tag)
        terminal_segment = tag if outcome else None
        if not outcome and seat:
            terminal_segment, outcome = continued_outcome(run_root, tag, seat)
        spans = [span for s in sessions[tag] for span in s["native_window_spans"]]
        entered = clock(board["utc"]) if board else None
        if seat is None:
            status = "awaiting-native-seat"
        elif tuple(seat.get(key) for key in PROFILE) != T9_DEITY:
            status = "outside-t9-deity"
        elif entered is None:
            status = "awaiting-native-turn1"
        elif board["turn"] != 1:
            status = "turn1-not-exported-by-native-host"
        elif any(clock(span["attached_at"]) <= entered
                 and (not span.get("detached_at") or entered < clock(span["detached_at"]))
                 for span in spans):
            status = "native-window-attached-at-turn1"
        elif spans:
            status = "no-native-window-attached-at-turn1"
        elif sessions[tag]:
            status = "recorder-started-without-native-window-evidence"
        elif any(clock(row["utc"]) <= entered for row in refusals[tag]):
            status = "keeper-refused-before-turn1"
        else:
            status = "no-recorder-evidence-at-turn1"
        yield {"tag": tag, "leader": seat.get("leader") if seat else None, "opening": status,
               "first_native_board": board, "terminal_segment": terminal_segment,
               "native_outcome": outcome, "recorder_sessions": sessions[tag],
               "refusals": refusals[tag], "full_export": export_covering(outcome, exports[tag])
               if status not in ("outside-t9-deity", "awaiting-native-seat") else None}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    runs = Path.home() / "civvis-civ6-runs"
    parser.add_argument("tags", nargs="+", help="exact native T9 game tags")
    parser.add_argument("--control", type=Path, default=runs / "control")
    parser.add_argument("--recorder-log", type=Path, default=runs / "clips/recorder.log")
    parser.add_argument("--keeper-log", type=Path, default=Path.home() / "Library/Logs/civvis-clip-keeper.log")
    parser.add_argument("--publish-log", type=Path, default=runs / "clips/youtube.jsonl")
    args = parser.parse_args()
    if any(not RUN.fullmatch(tag) for tag in args.tags):
        parser.error("use exact root T9 run tags such as civvis-t9-20261203T111548Z")
    print(json.dumps(list(audit(args.control, args.recorder_log, args.keeper_log,
                                args.publish_log, list(dict.fromkeys(args.tags)))), indent=2))


if __name__ == "__main__":
    main()
