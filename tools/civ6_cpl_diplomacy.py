#!/usr/bin/env python3
"""Find corroborating evidence for a private game's disputed peace, trade and route records.

Run on one archived match directory. This does not rewrite a receipt or clear any review.
"""

from __future__ import annotations

import argparse
import csv
import json
from pathlib import Path
import re

from civ6_control import cpl_conduct

TRADE = re.compile(r"turn (\d+) (city trade|check city cession|spy transfer) between seats (\d+) and (\d+)")
ROUTE = re.compile(r"turn (\d+) check trader reset for (.+) to (.+) started on turn (\d+) \((.+)\)")
DEAL = re.compile(r"Turn (\d+), Enacting Deal id (\d+) for player (\d+) and (\d+)")
ITEM = re.compile(r", Enacting Deal Item ID (\d+), from player (\d+), to player (\d+), type ([^,]+), "
                  r"subType [^,]*, value type ([^,]*), amount (-?\d+), duration (\d+)")
SUMMARY = ["Game Turn", "Initiator", "Recipient", "Action", "Details"]
MANAGER = ["Game Turn", "From", "To", "Initiator", "Type"]
IDENTITY = ["Turn", "EventType", "CityName", "Owner"]


def enacted(review):
    """Keep the full bundle, including consideration in the reverse direction."""
    path = review.path / "DiplomacyDeals.log"
    if not path.is_file():
        review.incomplete.add(path.name)
        return []
    groups, deal = [], None
    with path.open(encoding="utf-8-sig") as lines:
        for line in lines:
            if line.startswith("Turn "):
                header = DEAL.fullmatch(line.rstrip())
                deal = None
                if header:
                    turn, number, a, b = map(int, header.groups())
                    deal = dict(turn=turn, deal=number, parties=[a, b], items=[])
                    groups.append(deal)
                elif "Enacting Deal" in line:
                    review.incomplete.add(path.name)
            elif "Enacting Deal Item" in line:
                item = ITEM.fullmatch(line.rstrip())
                if (not item or not deal or {int(item[2]), int(item[3])} != set(deal["parties"])
                        or any(row["id"] == int(item[1]) for row in deal["items"])):
                    review.incomplete.add(path.name)
                    continue
                deal["items"].append(dict(id=int(item[1]), source=int(item[2]), destination=int(item[3]),
                                          kind=item[4], value=item[5], amount=int(item[6]), duration=int(item[7])))
    return groups


def last_capture(city, turn, changes):
    """A location name provides a lead, never proof of a unique city or uninterrupted ownership."""
    prior = [(t, row) for t, row in changes if row[2] == city and t < turn]
    if not prior:
        return None
    when, row = max(prior, key=lambda item: item[0])
    if (row[1] != "City Captured" or not row[3].isdigit()
            or sum(t == when for t, _ in prior) != 1):
        return None
    return dict(turn=when, seat=int(row[3]))


def terms(flag, deals, changes, summary, review):
    turn, reason, a, b = int(flag[1]), flag[2], int(flag[3]), int(flag[4])
    pairs = []
    for deal in deals:
        if deal["turn"] != turn or set(deal["parties"]) != {a, b}:
            continue
        parts = [item for item in deal["items"] if (item["source"], item["destination"]) == (a, b)]
        for item in parts:
            if reason not in cpl_conduct.restricted_terms(item["kind"], item["value"]):
                continue
            expected = [f"{v['amount']} {v['kind']} for {v['duration']} turns from {v['source']} to {v['destination']}"
                        for v in deal["items"]]
            matched = [row[3] for t, row in summary if t == turn and set(row[1:3]) == {str(a), str(b)}
                       and row[3] in ("Deal Proposed", "Deal Accepted")
                       and [p.strip() for p in row[4].split(";") if p.strip()] == expected]
            entry = dict(**deal, subject=item["id"], corroborated=matched)
            if reason == "check city cession":
                city = item["kind"][:-len(" Ceded")]
                earlier = last_capture(city, turn, changes)
                peace = {(v["source"], v["destination"]) for v in deal["items"] if v["kind"] == "Peace"}
                entry.update(prior_capture=earlier, recipient_previously_captured=bool(earlier and earlier["seat"] == b),
                             bilateral_peace=peace == {(a, b), (b, a)},
                             same_turn_city_events=[row[1:4] for t, row in changes if t == turn and row[2] == city],
                             same_turn_callbacks=sum(t == turn for t, *_ in review.transfers.events))
            pairs.append(entry)
    return pairs


def state_seat(review, city, opened, end):
    if not city.startswith("LOC_CITY_NAME_"):
        return None
    name = city.removeprefix("LOC_CITY_NAME_")
    key = "CIVILIZATION_" + ("JAKARTA" if name == "BANDAR_BRUNEI" else name)
    if end not in (opened, opened + 1) or review.transfers.invalid:
        return None
    seats = {review.holds.get(t, {}).get(key, "") for t in range(opened, end + 2)}
    if len(seats) == 1 and (seat := seats.pop()).isdigit() and 8 <= int(seat) < 64:
        return int(seat)
    return None


def route(flag, changes, summary, manager, review):
    end, source, dest, opened = int(flag[1]), flag[2], flag[3], int(flag[4])
    origin = state_seat(review, source, opened, end)
    destination = state_seat(review, dest, opened, end)
    prior = last_capture(source, opened, changes)
    seats = {str(seat) for seat in (origin, destination) if seat is not None}
    # At War includes cascades from allies and city-states. SET_WAR_STATE
    # identifies the separate request logged by the diplomacy manager.
    wars = {(row[1], row[2], row[4]) for t, row in summary if t == end and row[3] == "At War"
            and seats.intersection(row[1:3])}
    orders = {(row[1], row[2]) for t, row in manager if t == end and row[4] == "SET_WAR_STATE"}
    return dict(origin_minor=origin, destination_minor=destination, prior_origin_capture=prior,
                minor_war_records=sorted(wars), turn_war_requests=sorted(orders))


def evidence(review, flags):
    """Report every flagged bundle separately, even if the original flag was deduplicated."""
    incidents = []
    if not any(TRADE.fullmatch(f) or ROUTE.fullmatch(f) for f in flags):
        return incidents
    summary = list(review.rows("DiplomacySummary.csv", SUMMARY))
    changes = (list(review.rows("Cultural_Identity.csv", IDENTITY))
               if (review.path / "Cultural_Identity.csv").exists() else [])
    deals = enacted(review) if any(TRADE.fullmatch(f) for f in flags) else []
    manager = (list(review.rows("DiplomacyManager.csv", MANAGER))
               if any(ROUTE.fullmatch(f) for f in flags) else [])
    for flag in flags:
        if match := TRADE.fullmatch(flag):
            found = terms(match, deals, changes, summary, review)
            if not found:
                review.incomplete.add("unmatched deal flag")
            incidents.append(dict(flag=flag, deals=found))
        elif match := ROUTE.fullmatch(flag):
            incidents.append(dict(flag=flag, **route(match, changes, summary, manager, review)))
    return incidents


def inspect(directory):
    reviewer = cpl_conduct.Review(directory)
    result = reviewer.run()
    incidents = evidence(reviewer, result["review"])
    return dict(scope="private diagnostics only", review=result["review"], incidents=incidents,
                incomplete=sorted(reviewer.incomplete), unverified=result["unverified"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    try:
        result = inspect(args.directory)
    except (OSError, csv.Error, ValueError, KeyError, TypeError, AttributeError) as error:
        parser.error(str(error))
    print(json.dumps(result, indent=2, sort_keys=True))
    return int(bool(result["review"] or result["incomplete"]))


if __name__ == "__main__":
    raise SystemExit(main())
