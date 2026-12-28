"""Check a planner's next-turn verdicts against its own earlier orders.

The unit queue and the dispatcher have separate counts. These are the
postconditions in src/bin/civvis_orders/verification.rs. Policy rows can
also get a positive verdict, so keep them out of unit action counts.
"""
from __future__ import annotations

from collections import Counter, defaultdict
import json
import re

import civ6_embedded_orders as worker

SUMMARY = re.compile(r"issued=(\d+) verified=(\d+) failed=(\d+) unverifiable=(\d+)")
VERDICTS = {"turn_verified", "order_verified", "order_failed"}


def label(row):
    """Same identity as IssuedOrder::label. A verdict does not carry the target tile."""
    return row["kind"] + (":" + row["verb"] if row["verb"] else "")


def category(name):
    """Keep tactical verbs separate. Never copy offers or free text into reports."""
    kind, _, verb = name.partition(":")
    if kind == "unit" and re.fullmatch("[A-Z][A-Z0-9_]*", verb):
        return name
    return kind


# Refusal messages can contain free text. Publish only known signals.
REFUSALS = {
    "builder_barbarian_capture_hold": "builder_safety_hold",
    "settler_barbarian_combat_capture_hold": "settler_escort_hold",
    "move_no_moves_this_turn": "no_moves", "move_unit_spent": "unit_spent",
    "move_no_path": "no_path",
}
NOOPS = {"no_path": "no_path", "zoc": "zone_of_control"}
MOVE_FAILURES = {"did_not_move", "moved_away", "unit_gone", "superseded_by_move",
                 "host_noop_no_path", "host_noop_zoc", "host_refused_no_path",
                 "host_refused_impassable", "host_noop_capped_no_path"}


def move_signals(request, seat, turn, moves, signals):
    """Only earlier orders of this seat can explain events in the new request.

    Receipts can arrive in a replan or with the next turn. A verdict names
    no target, so never infer which verdict a receipt explains.
    """
    unmatched = 0
    for line in request.partition(b"\n")[2].splitlines():
        if b'"order_refused"' not in line and b'"move_noop"' not in line:
            continue
        event = json.loads(line)
        kind = event.get("kind")
        if kind != "move_noop" and not (kind == "order_refused" and event.get("verb") == "MOVE_TO"):
            continue
        unit, frame, to = event.get("unit"), event.get("issued_frame"), event.get("issued_want")
        if (type(event.get("turn")) is not int or event["turn"] != turn
                or event.get("run", f"embedded-p{seat}") != f"embedded-p{seat}"
                or event.get("after_fallback", False) is not False
                or type(unit) is not int or type(frame) is not int
                or not isinstance(to, list) or len(to) != 2 or any(type(x) is not int for x in to)
                or moves.get(unit, ()).count((frame, tuple(to))) != 1):
            unmatched += 1
            continue
        reason = event.get("why")
        if not isinstance(reason, str):
            reason = ""
        label = (NOOPS.get(reason, "other_noop") if kind == "move_noop"
                 else REFUSALS.get(reason, "other_refusal"))
        signals[seat, turn, frame, unit, tuple(to)].add(label)
    return unmatched


def check_redirects(seat, turn, request, moves, rows):
    """A movement verdict names a unit but loses the destination. Inspect
    changed routes separately, without crediting an earlier missed order."""
    missed = {row["subject"] for row in rows if row["kind"] == "order_failed"
              and (row["verb"] or "").startswith("unit:MOVE_TO ")}
    candidates = {}
    for unit in missed:
        path = moves.get(unit, ())
        if not path or len({entry[0] for entry in path}) != len(path):
            continue  # Several moves in one frame may be a planned chain.
        if len({entry[1] for entry in path}) > 1:
            candidates[unit] = path[-1][1]
    if not candidates:
        return []
    board = json.loads(request.rstrip().rsplit(b"\n", 1)[-1])
    positions = {u["id"]: (u["x"], u["y"]) for u in board["units"]}
    return [dict(seat=seat, turn=turn, unit=unit,
                 at_final_target=positions[unit] == target if unit in positions else None)
            for unit, target in sorted(candidates.items())]


def settle(seat, turn, pending, rows, counts, failures, failed_moves):
    """A single tally covers every decision frame of the preceding turn."""
    context = f"seat {seat}, turn {turn}"
    tallies = [row for row in rows if row["kind"] == "turn_verified"]
    if len(tallies) != 1 or tallies[0]["subject"] != turn:
        raise ValueError(f"missing, duplicate or misplaced verdict tally for {context}")
    match = SUMMARY.fullmatch(tallies[0]["verb"] or "")
    if not match:
        raise ValueError(f"malformed verdict tally for {context}")
    remaining = Counter({key: len(frames) for key, frames in pending.items()})
    issued = sum(remaining.values())
    successes = {(row["subject"], row["verb"]) for row in rows if row["kind"] == "order_verified"}
    verified = failed = 0
    for row in rows:
        if row["kind"] == "turn_verified":
            continue
        name = row["verb"] or ""
        subject = row["subject"]
        if row["x"] != turn or row["y"] != -1:
            raise ValueError(f"misplaced order verdict for {context}")
        if row["kind"] == "order_failed":
            # The host appends a reason after a space. Match the full label
            # and subject first, including a verb that itself contains spaces.
            choices = [key for key, n in remaining.items() if n and key[0] == subject
                       and name.startswith(key[1] + " ") and name[len(key[1]):].strip()]
            if len(choices) != 1:
                raise ValueError(f"unmatched or ambiguous failed order for {context}")
            _, name = choices[0]
        key = subject, name
        if not remaining[key]:
            raise ValueError(f"unmatched order verdict for {context}")
        remaining[key] -= 1
        group = category(name)
        if row["kind"] == "order_verified":
            verified += 1
            counts[group]["verified"] += 1
        else:
            failed += 1
            counts[group]["failed"] += 1
            # A replan after founding can choose a different technology.
            # Require the stated replacement on the next board, a verified
            # order for it and an unambiguously later frame in this turn.
            reason = row["verb"][len(name) + 1:]
            if group == "unit:MOVE_TO":
                failed_moves[reason if reason in MOVE_FAILURES else "other"] += 1
            field, _, choice = reason.partition("=")
            replacement = subject, field + ":" + choice
            superseded = (group in ("research", "civic") and field == group and bool(choice)
                          and replacement in successes and replacement in pending
                          and min(pending[replacement]) > max(pending[key]))
            failures[seat, turn, group, superseded] += 1
    if tuple(map(int, match.groups())) != (issued, verified, failed, sum(remaining.values())):
        raise ValueError(f"verdict totals disagree for {context}")
    for (_, name), n in remaining.items():
        if n:
            counts[category(name)]["unverifiable"] += n
    pending.clear()


def inspect(streams: dict) -> dict:
    """Read the captured replies before the native comparison consumes them."""
    counts = defaultdict(Counter)
    failures = Counter()
    redirects = []
    failed_moves = Counter()
    signals = defaultdict(set)
    unmatched = checked = 0
    for seat, frames in streams.items():
        pending = defaultdict(list)
        moves = defaultdict(list)
        previous = None
        for request, reply in frames:
            stamp = json.loads(request.partition(b"\n")[0])
            turn = stamp["turn"]
            if stamp["seat"] != seat or (previous is not None and turn < previous):
                raise ValueError("wrong seat or out-of-order turn in verdict trace")
            unmatched += move_signals(request, seat, previous, moves, signals)
            rows = worker.tsv_orders(reply, stamp)
            verdicts = [row for row in rows if row["kind"] in VERDICTS]
            if previous is not None and turn != previous:
                settle(seat, previous, pending, verdicts, counts, failures, failed_moves)
                redirects.extend(check_redirects(seat, previous, request, moves, verdicts))
                moves.clear()
                checked += 1
            elif verdicts:
                raise ValueError(f"verdict without a preceding turn at seat {seat}")
            for row in rows:
                if row["kind"] == "unit" and row["verb"] == "MOVE_TO":
                    moves[row["subject"]].append((stamp["frame"], (row["x"], row["y"])))
                if row["kind"] not in VERDICTS:
                    pending[row["subject"], label(row)].append(stamp["frame"])
            previous = turn
        # No next board in this recording. A reload starts a new stream.
        for (_, name), visits in pending.items():
            counts[category(name)]["pending"] += len(visits)
    matched = Counter(next(iter(row)) if len(row) == 1 else "multiple_reasons" for row in signals.values())
    return dict(move_signals=dict(matched=dict(matched), unmatched=unmatched, failed=dict(failed_moves)),
                seat_turns_checked=checked, by_kind=dict(counts), redirects=redirects,
                failures=[dict(seat=seat, turn=turn, kind=kind, count=n, superseded=later)
                          for (seat, turn, kind, later), n in sorted(failures.items())])
