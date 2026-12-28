"""Keep two leaders of one civilization distinct in private governor reviews."""

from collections import defaultdict, deque
import re

from . import cpl_draft

AMANI = "LOC_GOVERNOR_THE_AMBASSADOR_NAME"
VICTOR = "LOC_GOVERNOR_THE_DEFENDER_NAME"
SUBJECTS = (AMANI, VICTOR)
ACTOR = r"CIVILIZATION_[A-Z0-9_]+:[0-7]"
STATE = r"gone|unassigned|none|\d+:\d+:[01]:\d+"


class Court:
    def __init__(self):
        self.roster = set()
        self.turns = {}
        self.events = []
        self.away = set()
        self.moves = defaultdict(deque)
        self.known = defaultdict(set)
        self.enabled = False

    def read(self, parts, review):
        self.enabled = True
        if len(parts) < 3 or not parts[1].isdigit():
            review.incomplete.add("governor observer")
            return
        turn = int(parts[1])
        if parts[0] == "CPLGOV":
            if (len(parts) != 8 or parts[2] not in ("assigned", "ejected")
                    or not re.fullmatch(ACTOR, parts[3]) or not parts[4].startswith("LOC_GOVERNOR_")
                    or not parts[5].isdigit() or not parts[6].isdigit() or parts[7] == "unknown"):
                review.incomplete.add("governor callback")
                return
            event, actor, name, _, _, city = parts[2:]
            self.events.append((turn, actor))
            if event == "assigned":
                if name == AMANI and actor.split(":")[1] != parts[5]:
                    self.away.add((turn, actor))
                if name in SUBJECTS:
                    self.moves[turn, name, actor.split(":")[0], city].append(actor)
            else:
                review.counts["governor_ejections"] += 1
            return
        if len(parts) != 5 or parts[2] != "2" or not parts[3].isdigit() or turn in self.turns:
            review.incomplete.add("governor snapshot")
            return
        fields = parts[4].split(",")
        if len(fields) != 8 or not all(re.fullmatch(f"({ACTOR})=({STATE})", row) for row in fields):
            review.incomplete.add("Amani status")
            return
        seats = dict(row.split("=") for row in fields)
        if ({actor.split(":")[1] for actor in seats} != set("01234567")
                or self.roster and self.roster != set(seats)):
            review.incomplete.add("governor roster")
            return
        if int(parts[3]) != len(self.events):
            review.incomplete.add("governor event count")
        self.roster = set(seats)
        self.turns[turn] = int(parts[3]), seats

    def check(self, review, last, observed):
        for slot in range(8):
            leader = observed.get(f"leader.{slot}")
            civ = cpl_draft.CIVILIZATIONS.get(leader)
            if civ:
                self.known[civ].add(f"{civ}:{slot}")
        states = [value for snapshot in review.suzerainty.turns.values() for value in snapshot.values()]
        states.extend(value for changes in review.suzerainty.changes.values() for pair in changes for value in pair)
        domestic = observed.get("amani_city_states") == "0"
        if domestic and not self.enabled:
            review.incomplete.add("domestic Amani requires governor coverage")
        if not self.enabled:
            if any(":" in state for state in states):
                review.incomplete.add("governor coverage")
            return
        if (not isinstance(last, int) or not 2 <= last <= 251
                or set(self.turns) != set(range(2, last + 1))):
            review.incomplete.add("governor coverage")
            return
        if self.roster != set().union(*self.known.values()):
            review.incomplete.add("governor roster differs from draft")
        if any(actor not in self.roster or not 1 <= turn <= last for turn, actor in self.events):
            review.incomplete.add("governor event seats")
        if any(actor.startswith("CIVILIZATION_") and actor not in self.roster for actor in states):
            review.incomplete.add("suzerain seat")
        review.counts["governor_snapshots"] = len(self.turns)
        review.counts["governor_events"] = len(self.events)
        if domestic:
            for turn, (_, posts) in self.turns.items():
                for actor, post in posts.items():
                    if ":" in post and post.split(":")[0] != actor.split(":")[1]:
                        self.away.add((turn, actor))
            for turn, actor in sorted(self.away):
                review.flags.append(f"turn {turn} foreign Amani posting for {actor} in domestic practice")

    def owner(self, review, current, turn, event, name, civ, city):
        if name not in SUBJECTS:
            return civ
        candidates = self.known[civ]
        if not self.enabled:
            if len(candidates) > 1:
                review.incomplete.add("duplicate civilization without governor seats")
            return civ
        if event == "Governor Assigned":
            seats = self.moves[turn, name, civ, city]
            if seats:
                return seats.popleft()
        else:
            matches = [key for key in candidates if current.get((key, name)) == city]
            if len(matches) == 1:
                return matches[0]
        review.incomplete.add("unresolved governor seat")
        return civ
