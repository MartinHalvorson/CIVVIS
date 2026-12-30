"""Review archived Firaxis evidence against selected Premier League rules.

This reads one private match directory. It never alters the archive, gives a
ruling, or converts a gameplay outcome into a competition result.
"""

from __future__ import annotations

import argparse
import csv
import json
import re
from collections import Counter, defaultdict
from pathlib import Path

from . import cpl_events, cpl_faith, cpl_governors, cpl_payments, cpl_records

# Resolved Gathering Storm GameplayDB.EmergencyAlliances. The same log
# also contains scored competitions that are allowed in the Premier League.
MISSIONS = {
    "MILITARY", "SETTLED_CITY", "CAPTURE_CITY_STATE", "RELIGIOUS", "NUCLEAR", "BACKSTAB",
    "SEND_AID", "SEND_MILITARY_AID",
}
COMPETITIONS = {
    "NOBEL_PRIZE_LITERATURE", "NOBEL_PRIZE_PEACE", "NOBEL_PRIZE_PHYSICS",
    "WORLDS_FAIR", "SPACE_STATION", "CLIMATE_ACCORDS", "WORLD_GAMES",
}
LOBBY = (0, 1, 1, 0, 1, 0, 0, 1)


def block_missions(nobody):
    """Use the game's inactive trigger and the verified empty player set."""
    ids = ", ".join(repr("EMERGENCY_" + kind) for kind in sorted(MISSIONS))
    return f"""
UPDATE EmergencyAlliances
SET "Trigger"='EMERGENCY_TRIGGER_NONE', MemberRequirementSet='{nobody}'
WHERE EmergencyType IN ({ids});
"""


def check_missions(db, nobody):
    rows = {key.removeprefix("EMERGENCY_"): (trigger, members)
            for key, trigger, members in db.execute(
                'SELECT EmergencyType,"Trigger",MemberRequirementSet FROM EmergencyAlliances')}
    if set(rows) != MISSIONS | COMPETITIONS:
        raise ValueError("unrecognized emergency or competition pool")
    if any(rows[k] != ("EMERGENCY_TRIGGER_NONE", nobody) for k in MISSIONS):
        raise ValueError("aid or emergency missions available")
    for kind in COMPETITIONS:
        trigger, members = rows[kind]
        if trigger != "EMERGENCY_TRIGGER_WORLD_CONGRESS" or not members or members == nobody:
            raise ValueError("scored competition disabled")
    return {"disabled_missions": len(MISSIONS), "active_competitions": len(COMPETITIONS)}


def full_housing(observed, slot, report):
    """Use the first actual capital on the start, before later housing gains."""
    water = observed.get(f"water.{slot}")
    if water not in ("true", "false"):
        return False
    # Gathering Storm CITY_POPULATION_RIVER_LAKE = 5 and the Palace adds 1.
    # Australia can meet that standard on the coast without fresh water.
    row = re.search(rf"^CPLHOME [23] {slot} (\d+,\d+) (\d+(?:\.\d+)?) (\d+(?:\.\d+)?)$", report, re.M)
    if not row or row[1] != observed.get(f"start.{slot}"):
        return water == "true"
    # Both Mayab leaders ignore fresh water. At the start they receive
    # two base housing, the Palace and one from BBG_MAYA_CAPITAL_HOUSING.
    if observed.get(f"leader.{slot}") in ("LEADER_LADY_SIX_SKY", "LEADER_LL_TEKINICH_II"):
        return float(row[3]) >= 4
    return float(row[2]) >= 5 and float(row[3]) >= 6


def restricted_terms(kind, value):
    """Firaxis can put the city or captive's localized name in either field."""
    kind = kind.upper()
    labels = {kind, value.upper()}
    if labels & {"CITY", "CITIES", "DEAL_ITEM_CITIES"} or kind.startswith("LOC_CITY_NAME_"):
        yield "check city cession" if kind.endswith(" CEDED") else "city trade"
    if labels & {"CAPTIVE", "CAPTIVES", "SPY", "SPIES", "DEAL_ITEM_CAPTIVE",
                 "UNIT_SPY", "LOC_UNIT_SPY_NAME"}:
        yield "spy transfer"


class Review:
    def __init__(self, directory: Path):
        self.path = directory
        self.counts = Counter()
        self.flags = []
        self.incomplete = set()
        self.captures = []
        self.holds = {}
        self.transfers = cpl_events.Transfers()
        self.suzerainty = cpl_events.Suzerainty()
        self.court = cpl_governors.Court()
        self.devotion = cpl_faith.Devotion()
        self.payments = cpl_payments.Payments()

    def rows(self, filename, columns):
        file = self.path / filename
        if not file.is_file():
            self.incomplete.add(filename)
            return
        with file.open(encoding="utf-8-sig", newline="") as source:
            reader = csv.reader(source, skipinitialspace=True, strict=True)
            header = next(reader, [])
            if header[:len(columns)] != columns:
                self.incomplete.add(filename)
                return
            for row in reader:
                if len(row) < len(columns) or not row[0].isdigit():
                    self.incomplete.add(filename)
                    continue
                yield int(row[0]), row

    def missions(self):
        for turn, row in self.rows("Game_Emergencies.csv", ["Game Turn", "Emergency Type", "Action"]):
            if row[2] != "STARTED":
                continue
            event = row[1].removeprefix("EMERGENCY_")
            if event in COMPETITIONS:
                self.counts["competitions"] += 1
            elif event in MISSIONS:
                self.flags.append(f"turn {turn} aid or emergency mission {event}")
            else:
                self.incomplete.add(f"unknown emergency {event}")

    def faith(self):
        religions, beliefs, pantheons = {}, {}, set()
        for turn, row in self.rows("Game_Religion.csv", ["Game Turn", "Player", "Action", "Belief"]):
            action, key = row[2:4]
            if action not in ("Found Religion", "Found Pantheon") and not action.startswith("Add belief to "):
                continue
            if not row[1].isdigit() or int(row[1]) >= len(LOBBY) or key in ("", "N/A"):
                self.incomplete.add("Game_Religion.csv")
                continue
            slot = int(row[1])
            if action == "Found Pantheon":
                if slot in pantheons:
                    self.flags.append(f"turn {turn} seat {slot} founded a second pantheon")
                pantheons.add(slot)
            if action == "Found Religion":
                if any(player == slot for player, _ in self.devotion.founded):
                    self.flags.append(f"turn {turn} seat {slot} founded a second religion")
                self.devotion.founded[slot, key] = turn
                self.counts["religions"] += 1
                previous = religions.setdefault(key, slot)
            else:
                self.counts["beliefs"] += 1
                previous = beliefs.setdefault((LOBBY[slot], key), slot)
            if previous != slot:
                self.flags.append(f"turn {turn} seats {previous} and {slot} share {key}")

    def trades(self):
        path = self.path / "DiplomacyDeals.log"
        if not path.is_file() or not path.stat().st_size:
            self.incomplete.add(path.name)
            return
        turn = None
        with path.open(encoding="utf-8-sig") as source:
            for line in source:
                if line.startswith("Turn "):
                    event = re.match(r"Turn (\d+), Enacting Deal id \d+ for player \d+ and \d+", line)
                    turn = int(event[1]) if event else None
                    if "Enacting Deal" in line and not event:
                        self.incomplete.add(path.name)
                elif "Enacting Deal Item" in line:
                    item = re.search(r"from player (\d+), to player (\d+), type ([^,]+),", line)
                    if not item or turn is None:
                        self.incomplete.add(path.name)
                        continue
                    self.counts["deal_items"] += 1
                    kind = item[3].upper()
                    # The first type may be a localized name such as
                    # LOC_CITY_NAME_... Ceded. Read the value type too.
                    value = re.search(r", value type ([^,]*),", line)
                    labels = {kind, value[1].upper() if value else ""}
                    for reason in restricted_terms(kind, value[1] if value else ""):
                        self.flags.append(f"turn {turn} {reason} between seats {item[1]} and {item[2]}")
                    if turn < 20 and ("RELIC" in line.upper() or "GREATWORK" in line.upper().replace(" ", "")):
                        self.flags.append(f"turn {turn} check early relic trade from seat {item[1]}")
                    if labels & {"GOLD", "YIELD_GOLD"} and re.search(r"duration [1-9]\d*", line):
                        self.counts["gold_per_turn_items"] += 1
                        self.payments.enact(turn, int(item[1]), int(item[2]), line)
        if not self.counts["deal_items"]:
            self.incomplete.add(path.name)

    def witnesses(self, last, capitals):
        """Read only the private observer's records. A missing turn is never a pass."""
        path = self.path / "Automation.log"
        if not path.is_file() or not isinstance(last, int) or last < 2:
            self.incomplete.add("turn observations")
            return
        funds = set()
        with path.open(encoding="utf-8-sig", errors="replace") as source:
            for line in source:
                if line.startswith("CPLPAY "):
                    self.payments.read(line.split(), self)
                    continue
                if line.startswith("CPLFAITH "):
                    self.devotion.read(line.split(), self)
                    continue
                if line.startswith(("CPLCOURT ", "CPLGOV ")):
                    self.court.read(line.split(), self)
                    continue
                if line.startswith(("CPLLEAD ", "CPLSHIFT ")):
                    self.suzerainty.read(line.split(), self)
                    continue
                if line.startswith(("CPLWATCH ", "CPLCITY ")):
                    self.transfers.read(line.split(), self)
                    continue
                if not line.startswith(("CPLHOLD ", "CPLNET ", "CPLFUNDS ")):
                    continue
                parts = line.split()
                if len(parts) < 3 or not parts[1].isdigit():
                    self.incomplete.add("invalid turn record")
                    continue
                turn = int(parts[1])
                if parts[0] == "CPLHOLD":
                    pairs = parts[2].split(",")
                    if len(parts) != 3 or len(pairs) != 12 or turn in self.holds or not all(
                            re.fullmatch(r"CIVILIZATION_\w+=(?:\d+|empty|replaced|unknown)", item) for item in pairs):
                        self.incomplete.add("invalid city-state snapshot")
                        continue
                    holds = dict(item.split("=") for item in pairs)
                    if set(holds) != set(capitals.values()) or "unknown" in holds.values():
                        self.incomplete.add("incomplete city-state readings")
                        continue
                    self.holds[turn] = holds
                elif parts[0] == "CPLNET":
                    if (len(parts) != 4 or parts[2] not in "01234567" or len(parts[2]) != 1
                            or parts[3] not in ("incoming", "outgoing")):
                        self.incomplete.add("gold agreement readings")
                        continue
                    self.payments.warnings[turn, int(parts[2]), parts[3]] += 1
                    self.flags.append(f"turn {turn} seat {parts[2]} negative income with {parts[3]} gold per turn")
                elif (len(parts) != 4 or not parts[2].isdigit() or parts[2] != parts[3]
                      or not 1 <= int(parts[2]) <= len(LOBBY) or turn in funds):
                    self.incomplete.add("invalid gold coverage")
                else:
                    funds.add(turn)
                    self.payments.coverage[turn] = int(parts[2])
                    self.counts["treasury_checks"] += int(parts[2])
        if last > 251:
            raise ValueError("invalid turn count")
        expected = set(range(2, last + 1))
        leads = self.suzerainty.turns
        if self.transfers.watch or leads or self.court.enabled:
            if set(leads) != expected or any(set(row) != set(capitals.values()) for row in leads.values()):
                self.incomplete.add("suzerainty coverage")
            self.counts["suzerainty_snapshots"] = len(leads)
        if expected - funds:
            self.incomplete.add("missing gold checks")
        if expected - self.holds.keys():
            self.incomplete.add("missing city-state snapshots")
        self.counts["city_state_snapshots"] = len(self.holds)

    def cities(self, observed, last):
        # CivilizationLeaders.CapitalName follows the civilization's suffix
        # for the current city-state roster except for the renamed Jakarta.
        capitals = {}
        for entry in observed.get("minors", "").split(","):
            match = re.fullmatch(r"CIVILIZATION_(\w+)@\d+:\d+", entry)
            if match:
                name = "BANDAR_BRUNEI" if match[1] == "JAKARTA" else match[1]
                capitals["LOC_CITY_NAME_" + name] = "CIVILIZATION_" + match[1]
        self.witnesses(last, capitals)
        self.transfers.check(self, last)
        self.court.check(self, last, observed)
        self.devotion.check(self, last, observed)
        cpl_events.governors(self, capitals)
        if any(self.court.moves.values()):
            self.incomplete.add("unmatched governor assignment")
        cpl_events.routes(self, capitals)
        if len(capitals) != 12:
            self.incomplete.add("city-state roster")
            return
        production = defaultdict(list)
        for turn, row in self.rows("City_BuildQueue.csv", ["Game Turn", "City", "Production Added"]):
            if row[1] in capitals:
                production[row[1]].append(turn)
        if (not (self.path / "Cultural_Identity.csv").exists()
                and self.transfers.quiet(last, self.holds)):
            if self.transfers.events:
                self.counts["verified_major_removals"] = len(self.transfers.events)
                self.counts["verified_turns_without_city_state_transfers"] = last - 1
            else:
                self.counts["verified_turns_without_transfers"] = last - 1
            return
        changes = []
        for turn, row in self.rows("Cultural_Identity.csv", ["Turn", "EventType", "CityName", "Owner"]):
            if row[2] not in capitals:
                continue
            if not row[3].isdigit():
                self.incomplete.add("Cultural_Identity.csv")
                continue
            changes.append((turn, row[1], row[2], int(row[3])))
        previous = {}
        retained = {}
        for i, (turn, action, city, owner) in enumerate(changes):
            last_turn, last_owner = previous.get(city, (-1, None))
            previous[city] = turn, owner
            if owner >= len(LOBBY):
                continue
            if action != "City Captured":
                self.counts["other_city_state_transfers"] += 1
                continue
            if (last_owner is not None and last_owner < len(LOBBY) and last_turn < turn
                    and LOBBY[owner] != LOBBY[last_owner]):
                self.counts["former_city_states_taken_from_opponents"] += 1
                continue
            end = next((t for t, _, other, _ in changes[i + 1:] if other == city), None)
            after = next((t for t in production[city] if t > turn and (end is None or t < end)), None)
            # Do not infer razing from absent production or from a plot
            # which never held that city-state. Minors sometimes move first.
            key = capitals[city]
            before = self.holds.get(turn, {}).get(key, "")
            following = self.holds.get(turn + 1, {}).get(key)
            status = "unknown"
            if following == str(owner):
                status = "held"
            elif before.isdigit() and int(before) >= len(LOBBY) and following in ("empty", "replaced"):
                status = "gone"
            if after is not None:
                if status == "gone":
                    self.flags.append(f"turn {turn} conflicting records for {city}")
                status = "held"
            self.captures.append(dict(turn=turn, slot=owner, city=city, later_production=after, status=status))
            if status == "held":
                if owner in retained:
                    self.flags.append(f"turn {turn} seat {owner} kept both {retained[owner]} and {city}")
                retained.setdefault(owner, city)
        by_owner = Counter(item["slot"] for item in self.captures)
        for item in self.captures:
            if by_owner[item["slot"]] > 1 and item["status"] == "unknown":
                self.flags.append(f"turn {item['turn']} confirm the disposition of {item['city']}")

    def run(self, game=None):
        recheck = game is None
        if game is None:
            game = json.loads((self.path / "match.json").read_text())
        observed = game["observed"]
        if [str(observed.get(f"team.{i}")) for i in range(8)] != list(map(str, LOBBY)):
            raise ValueError("requires the eight uncast Premier League seats")
        self.missions()
        self.faith()
        self.trades()
        requested = game.get("requested", {})
        if requested.get("ImmediateGold") and self.counts["gold_per_turn_items"]:
            self.flags.append("recurring gold exchanged under the immediate-only policy")
        if recheck and ("ImmediateGold" in requested or "turn_saves" in game):
            try:
                self.incomplete.update(cpl_records.verify(self.path, game))
            except (OSError, ValueError, KeyError, TypeError):
                self.incomplete.add("invalid turn archive")
        self.cities(observed, game.get("last_turn"))
        episodes = self.payments.check(self, game.get("last_turn"), observed, LOBBY)
        return {
            **({"gold_deficits": episodes} if episodes is not None else {}),
            "scope": "selected private practice logs",
            "counts": dict(self.counts),
            "captures": self.captures,
            "review": sorted(set(self.flags)),
            "incomplete": sorted(self.incomplete),
            "unverified": ["intra-turn corrections and dead teammate income",
                           *([] if self.devotion.checked else ["religion icons"]),
                           "unlogged and same-turn actions", "human procedure"],
        }


def summarize(directory, game):
    try:
        return Review(directory).run(game)
    except (OSError, csv.Error, ValueError, KeyError, TypeError, AttributeError) as error:
        return {"incomplete": [f"conduct records unreadable ({type(error).__name__})"], "review": []}


def pending(games):
    return [game["side"] for game in games if not game.get("conduct") or
            game["conduct"].get("review", True) or game["conduct"].get("incomplete", True)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    try:
        result = Review(args.directory).run()
    except (OSError, csv.Error, ValueError, KeyError, TypeError, AttributeError) as error:
        parser.error(str(error))
    print(json.dumps(result, indent=2, sort_keys=True))
    return int(bool(result["review"] or result["incomplete"]))


if __name__ == "__main__":
    raise SystemExit(main())
