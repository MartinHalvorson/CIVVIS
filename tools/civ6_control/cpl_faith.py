"""Match private founders and pantheon opportunities against the actual religion screen."""

from __future__ import annotations

import re


class Devotion:
    def __init__(self):
        self.snapshots = {}
        self.founded = {}
        self.checked = False

    def read(self, parts, review):
        if (len(parts) != 4 or not parts[1].isdigit() or int(parts[1]) in self.snapshots
                or not re.fullmatch("[.ygx]{8}", parts[2])):
            review.incomplete.add("religion snapshot")
            return
        icons = {}
        for item in ([] if parts[3] == "-" else parts[3].split(",")):
            match = re.fullmatch(r"([0-7])=(RELIGION_[A-Z0-9_]+)@(\d+:\d+:[\da-f]+)", item)
            if not match or match[2] == "RELIGION_PANTHEON":
                review.incomplete.add("religion icon")
                return
            seat, religion, art = int(match[1]), match[2], match[3]
            if seat in icons:
                review.incomplete.add("repeated religion founder")
                return
            icons[seat] = (religion, art)
        self.snapshots[int(parts[1])] = parts[2], icons

    def check(self, review, last, observed):
        if not self.snapshots and "religion_icons" not in observed:
            return  # Older recordings contain the religion type only.
        if (observed.get("religion_icons") != "1" or not isinstance(last, int)
                or not 2 <= last <= 251 or set(self.snapshots) != set(range(2, last + 1))):
            review.incomplete.add("religion coverage")
            return
        seen, art_by_type, opportunities = set(), {}, set()
        for turn, (states, icons) in sorted(self.snapshots.items()):
            if "x" in states:
                review.incomplete.add("pantheon eligibility")
            current = {seat for seat, state in enumerate(states) if state == "y"}
            for seat in sorted(current & opportunities):
                review.flags.append(f"turn {turn} check delayed pantheon for seat {seat}")
            opportunities = current
            latest = {}
            for seat, (religion, art) in icons.items():
                if art_by_type.setdefault(religion, art) != art:
                    review.incomplete.add("religion icon changed")
                earlier = latest.setdefault(art, seat)
                if earlier != seat:
                    review.flags.append(f"seats {earlier} and {seat} share a religion icon")
                if (seat, religion) not in self.founded or self.founded[seat, religion] > turn:
                    review.incomplete.add("religion founder differs from log")
                seen.add((seat, religion))
            for (seat, religion), founded in self.founded.items():
                if turn > founded and icons.get(seat, (None,))[0] != religion:
                    review.incomplete.add("religion founder missing")
        if seen != set(self.founded):
            review.incomplete.add("unobserved religion")
        review.counts["religion_snapshots"] = len(self.snapshots)
        review.counts["religion_icons"] = len(art_by_type)
        self.checked = not any("religion" in reason for reason in review.incomplete)
