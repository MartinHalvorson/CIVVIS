"""Read-only review of turn records from a private CPL practice game."""

import re
from collections import defaultdict, deque


class Suzerainty:
    """Amani has a cooldown only if the move caused the loss of suzerainty."""

    def __init__(self):
        self.turns = {}
        self.changes = defaultdict(list)
        self.invalid = False

    def read(self, parts, review):
        def invalid():
            self.invalid = True
            review.incomplete.add("suzerainty evidence")

        if len(parts) < 3 or not parts[1].isdigit():
            return invalid()
        turn = int(parts[1])
        name = r"CIVILIZATION_\w+"
        state = rf"(?:{name}(?::[0-7])?|gone|none|unknown)"
        if parts[0] == "CPLSHIFT":
            if (len(parts) != 5 or not re.fullmatch(name, parts[2])
                    or not all(re.fullmatch(state, value) for value in parts[3:])):
                return invalid()
            self.changes[turn, parts[2]].append(tuple(parts[3:]))
            return
        if len(parts) != 4 or turn in self.turns or parts[2] != "4":
            return invalid()
        entries = parts[3].split(",")
        if len(entries) != 12 or not all(re.fullmatch(rf"{name}={state}", entry) for entry in entries):
            return invalid()
        self.turns[turn] = dict(entry.split("=") for entry in entries)
        if len(self.turns[turn]) != 12:
            return invalid()

    def possible_loss(self, owner, minor, departed):
        """Return True for either a recorded loss or insufficient coverage."""
        before = self.turns.get(departed, {}).get(minor)
        after = self.turns.get(departed + 1, {}).get(minor)
        if self.invalid or before in (None, "unknown") or after in (None, "unknown"):
            return True
        for turn in (departed, departed + 1):
            for previous, new in self.changes.get((turn, minor), ()):
                if "unknown" in (previous, new) or (previous == owner and new != owner):
                    return True
        return before == owner and after != owner


class Transfers:
    """A missing cultural identity log needs independent turn-by-turn evidence."""

    def __init__(self):
        self.watch = {}
        self.events = []
        self.intact = []
        self.invalid = False

    def read(self, parts, review):
        if parts[0] == "CPLWATCH":
            if (len(parts) != 4 or not all(x.isdigit() for x in parts[1:])
                    or int(parts[1]) in self.watch or int(parts[2]) != 3):
                self.invalid = True
                review.incomplete.add("city transfer observer")
                return
            self.watch[int(parts[1])] = int(parts[3])
            return
        intact = None
        if len(parts) == 6 and parts[2] == "removed" and re.fullmatch("[0-7]", parts[3]):
            entries = parts[5].split(",")
            if len(entries) == 12 and all(re.fullmatch(r"CIVILIZATION_\w+=\d+", item) for item in entries):
                intact = dict(entry.split("=") for entry in entries)
                parts = parts[:5]
        if (len(parts) != 5 or parts[2] not in ("transfer", "removed", "liberated")
                or not all(x.isdigit() for x in (parts[1], parts[3], parts[4]))):
            self.invalid = True
            review.incomplete.add("city transfer event")
            return
        turn, action, owner, city = parts[1:]
        if intact is not None:
            self.intact.append((int(turn), intact))
        self.events.append((int(turn), action, owner, city))
        review.counts["city_events"] += 1
        if action == "liberated":
            review.flags.append(f"turn {turn} confirm prior ownership and survival for liberation {owner}/{city}")

    def quiet(self, last, holds):
        """No city-state transfers, even between successive turn readings."""
        if self.invalid or not isinstance(last, int) or last < 2 or last > 251:
            return False
        if set(holds) != set(self.watch) or set(self.watch) != set(range(2, last + 1)):
            return False
        # Each event must be a major losing a city, with all twelve
        # city-state plots checked in the callback and on both sides.
        # Pre-witness archives with any removal still need the CSV.
        if len(self.events) != len(self.intact):
            return False
        index = 0
        for turn in range(2, last + 1):
            if self.watch[turn] != index:
                return False
            while index < len(self.intact) and self.intact[index][0] == turn:
                snapshot = self.intact[index][1]
                if snapshot != holds[turn] or snapshot != holds.get(turn + 1):
                    return False
                index += 1
        if index != len(self.events):
            return False
        owners = {}
        for turn in sorted(holds):
            if len(holds[turn]) != 12:
                return False
            for key, slot in holds[turn].items():
                if slot == "empty" and key not in owners:
                    continue
                if not slot.isdigit() or int(slot) < 8 or owners.setdefault(key, slot) != slot:
                    return False
        return len(owners) == 12 and len(set(owners.values())) == 12

    def check(self, review, last):
        if not self.events and not self.watch:
            return  # Archives from before the independent witness.
        if not isinstance(last, int) or not 2 <= last <= 251 or set(self.watch) != set(range(2, last + 1)):
            review.incomplete.add("city transfer coverage")
            return
        previous = 0
        for turn in sorted(self.watch):
            # TurnBegin occurs before actions but host events can straddle the boundary.
            if not previous <= self.watch[turn] <= len(self.events):
                review.incomplete.add("city transfer counts")
            previous = self.watch[turn]
        if any(turn < 1 or turn > last for turn, *_ in self.events):
            review.incomplete.add("city transfer dates")


def governors(review, capitals):
    """Find candidate returns even where a reassignment emits no unassignment."""
    current, departed = {}, {}
    previous = -1
    fields = ["Turn", "EventType", "GovernorName", "Owner", "City"]
    for turn, row in review.rows("Governors.csv", fields):
        event, name, owner, city = row[1:5]
        if turn < previous or event not in ("Governor Appointed", "Governor Promoted", "Governor Assigned",
                                            "Governor Established", "Governor Unassigned"):
            review.incomplete.add("Governors.csv")
        previous = turn
        if event not in ("Governor Assigned", "Governor Unassigned"):
            continue
        if not name or not owner or city in ("NO CITY", ""):
            review.incomplete.add("Governors.csv")
            continue
        owner = review.court.owner(review, current, turn, event, name, owner, city)
        key = (owner, name)
        if event == "Governor Unassigned":
            if current.get(key) == city:
                del current[key]
            departed[key, city] = turn
            continue
        review.counts["governor_assignments"] += 1
        origin = current.get(key)
        if origin == city:
            continue
        if origin:
            departed[key, origin] = turn
        current[key] = city
        left = departed.pop((key, city), None)
        if left is None:
            continue
        if name == "LOC_GOVERNOR_THE_DEFENDER_NAME" and left == turn:
            review.flags.append(f"turn {turn} check Victor's Embrasure and extra shots at {city} for {owner}")
        if name == "LOC_GOVERNOR_THE_AMBASSADOR_NAME" and city in capitals and turn - left <= 5:
            review.counts["quick_amani_returns"] += 1
            if not review.suzerainty.possible_loss(owner, capitals[city], left):
                continue
            review.flags.append(f"turn {turn} check voluntary Amani removal and lost suzerainty at {city} "
                                f"for {owner} on turn {left}")


def independent_trader(review, minor, opened, ended):
    """Prove the origin remained an independent minor throughout this route.

    The host snapshots ownership before actions. Require the next snapshot
    as well and the transfer observer throughout, including same-turn changes.
    A city name alone would also match a conquered city-state.
    """
    transfers = review.transfers
    if not minor or transfers.invalid or review.suzerainty.invalid:
        return False
    if ended not in (opened, opened + 1) or any(
            opened <= turn <= ended for turn, *_ in transfers.events):
        return False
    first = transfers.watch.get(opened)
    seat = review.holds.get(opened, {}).get(minor, "")
    if first is None or not seat.isdigit() or not 8 <= int(seat) < 64:
        return False
    for turn in range(opened, ended + 2):
        owners = review.holds.get(turn, {})
        changes = review.suzerainty.changes.get((turn, minor), ())
        if (transfers.watch.get(turn) != first or owners.get(minor) != seat
                or any(state in ("unknown", "gone") for pair in changes for state in pair)
                or list(owners.values()).count(seat) != 1
                or review.suzerainty.turns.get(turn, {}).get(minor) in (None, "unknown", "gone")):
            return False
    return True


def routes(review, capitals=None):
    """The route log identifies the two endpoints and the stated reason for ending."""
    starts = defaultdict(deque)
    previous = -1
    fields = ["Turn", "Event", "Origin City", "Destination City"]
    for turn, row in review.rows("Game_TradeManager.csv", fields):
        event, origin, destination = row[1:4]
        key = (origin, destination)
        if turn < previous or not origin or not destination:
            review.incomplete.add("Game_TradeManager.csv")
        previous = turn
        if event == "Route Started":
            starts[key].append(turn)
            review.counts["routes_started"] += 1
            continue
        if not event.startswith("Route Ended") or not starts[key]:
            review.incomplete.add("Game_TradeManager.csv")
            continue
        opened = starts[key].popleft()
        if event in ("Route Ended (Plundered)", "Route Ended (City Destroyed)", "Route Ended (Expired)"):
            continue
        if event in ("Route Ended (War Declared)", "Route Ended (Canceled)") and turn > opened + 1:
            continue
        # A city-state's trader can be sent home when a player attacks it.
        # The restriction on sending a trader then resetting it applies to
        # the sender. Keep every player-origin and uncertain case for review.
        if (event == "Route Ended (War Declared)" and capitals
                and independent_trader(review, capitals.get(origin), opened, turn)):
            review.counts["independent_trader_wars"] += 1
            continue
        review.flags.append(f"turn {turn} check trader reset for {origin} to {destination} "
                            f"started on turn {opened} ({event})")
