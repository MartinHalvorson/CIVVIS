"""Reconcile live recurring Gold with enacted deals in private Premier practice."""

from collections import Counter
import re
from typing import NamedTuple


class Payment(NamedTuple):
    source: int
    target: int
    amount: int
    first: int
    term: int

    def active(self, turn):
        return self.first <= turn < self.first + self.term


class Payments:
    def __init__(self):
        self.enacted = Counter()
        self.snapshots = {}
        self.warnings = Counter()
        self.coverage = {}
        self.declared = False

    def enact(self, turn, source, target, line):
        match = re.search(r", amount ([1-9]\d*), duration ([1-9]\d*)\s*$", line)
        if match and 0 <= source < 8 and 0 <= target < 8 and source != target:
            self.enacted[Payment(source, target, int(match[1]), turn, int(match[2]))] += 1

    def read(self, parts, review):
        self.declared = True
        if len(parts) != 4 or not parts[1].isdigit() or int(parts[1]) in self.snapshots:
            review.incomplete.add("gold payment snapshot")
            return
        turn = int(parts[1])
        fields = parts[2].split(",")
        if len(fields) != 8 or not all(re.fullmatch(r"x|-?\d{1,10}(?:\.\d{1,12})?", x) for x in fields):
            review.incomplete.add("net income readings")
            return
        net = {i: float(x) for i, x in enumerate(fields) if x != "x"}
        active = Counter()
        for field in [] if parts[3] == "-" else parts[3].split(","):
            if not re.fullmatch(r"[0-7]:[0-7]:[1-9]\d*:[1-9]\d*:[1-9]\d*", field):
                review.incomplete.add("gold payment terms")
                return
            item = Payment(*map(int, field.split(":")))
            if (not item.active(turn) or item.source == item.target
                    or item.source not in net or item.target not in net):
                review.incomplete.add("inactive gold payment")
                return
            active[item] += 1
        self.snapshots[turn] = net, active

    def check(self, review, last, observed, teams):
        if not self.declared and "payments" not in observed:
            return None  # Preserve the exact verdict of earlier observers.
        if (observed.get("payments") != "v1" or not isinstance(last, int) or not 2 <= last <= 251
                or set(self.snapshots) != set(range(2, last + 1))
                or self.coverage.keys() != self.snapshots.keys()):
            review.incomplete.add("gold payment coverage")
            return None
        if sum(self.enacted.values()) != review.counts["gold_per_turn_items"]:
            review.incomplete.add("recurring gold enactment")
        warnings = set()
        episodes = []
        ongoing = {}
        for turn in range(2, last + 1):
            net, active = self.snapshots[turn]
            court = review.court.turns.get(turn)
            alive = {int(actor.split(":")[1]) for actor, state in court[1].items()
                     if state != "gone"} if court else set()
            if not net or alive != set(net) or self.coverage[turn] != len(net):
                review.incomplete.add("treasury roster")
            if active - self.enacted:
                review.incomplete.add("unmatched recurring gold")
            # Opponents can terminate a deal by declaring war. Teammates
            # cannot. Do not infer a missed instalment on its signing turn.
            for p, copies in self.enacted.items():
                if (p.first >= turn or not p.active(turn) or p.target not in net
                        or teams[p.source] != teams[p.target]):
                    continue
                if p.source not in net:
                    if turn == p.first + 1 or p.source in self.snapshots.get(turn - 1, ({},))[0]:
                        review.flags.append(f"turn {turn} check prior gold from fallen teammate "
                                            f"{p.source} to seat {p.target}")
                elif active[p] != copies:
                    review.incomplete.add("unaccounted teammate payments")
            review.counts["active_gold_items"] += sum(active.values())
            for p in active:
                if net[p.target] < 0:
                    warnings.add((turn, p.target, "incoming"))
                if net[p.source] < 0 and teams[p.source] == teams[p.target]:
                    warnings.add((turn, p.source, "outgoing"))
            # A later inflow can explain a recovery. Only an official can
            # decide whether it was an immediate, unintentional correction.
            for slot in range(8):
                if any((turn, slot, kind) in warnings for kind in ("incoming", "outgoing")):
                    if slot not in ongoing:
                        ongoing[slot] = dict(seat=slot, first=turn, minimum=net[slot], following="unobserved")
                        episodes.append(ongoing[slot])
                    row = ongoing[slot]
                    row.update(last=turn, minimum=min(row["minimum"], net[slot]))
                elif slot in ongoing:
                    row = ongoing.pop(slot)
                    row["following"] = ("gone" if slot not in net else
                                        "still negative" if net[slot] < 0 else "nonnegative")
                    row["new_incoming"] = sum(p.amount * count for p, count in active.items()
                                              if p.target == slot and p.first == turn - 1)
        if Counter(warnings) != self.warnings:
            review.incomplete.add("gold warnings disagree")
        return episodes
