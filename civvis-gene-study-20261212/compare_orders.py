#!/usr/bin/env python3
"""Audit matched local CIVVIS order replays. No changes to any game state."""
import argparse
import collections
import csv
import json
from pathlib import Path


def read(path):
    data = {}
    for line in path.read_text().splitlines():
        row = json.loads(line)
        key = row["tag"], row["turn"], row["frame"]
        if key in data:
            raise ValueError(f"Duplicate replay at {key}")
        data[key] = row
    return data


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder",type=Path)
    parser.add_argument("trial",choices=["theater","housing"])
    parser.add_argument("--out",type=Path,required=True)
    a=parser.parse_args()
    target={"theater":{"DISTRICT_THEATER","DISTRICT_ACROPOLIS"},
            "housing":{"DISTRICT_NEIGHBORHOOD","DISTRICT_MBANZA"}}[a.trial]
    arms=["control","candidate","control-off","candidate-off"]
    left,right,off_left,off_right=[read(a.folder/f"{a.trial}-{k}-orders.jsonl") for k in arms]
    if not left or not left.keys()==right.keys()==off_left.keys()==off_right.keys():
        raise ValueError("Missing or incongruent replay file")
    selection=json.loads((a.folder/f"{a.trial}-replay.json").read_text())
    expected={(tag,int(turn),0):names for tag,turns in selection.items() for turn,names in turns.items()}
    if expected != {k:x["expected"] for k,x in left.items()}:
        raise ValueError("Replay is missing a selected city, frame or game")
    if left[next(iter(left))]["binary"]==right[next(iter(left))]["binary"]:
        raise ValueError("The builds must differ")
    if any(len({r["binary"] for r in arm.values()})!=1 for arm in (left,right)):
        raise ValueError("Mixed replay builds")
    rows=[]
    for key,old in sorted(left.items()):
        new,lo,ro = (d[key] for d in [right,off_left,off_right])
        for item in (new,lo,ro):
            if (old["sha256"],old["expected"])!=(item["sha256"],item["expected"]):
                raise ValueError(f"Replay input mismatch at {key}")
        if old["binary"]!=lo["binary"] or new["binary"]!=ro["binary"]:
            raise ValueError("Different build used for a control")
        if any(x["off"] for x in (old,new)) or not all(x["off"] for x in (lo,ro)):
            raise ValueError("Mislabeled replay")
        if lo["orders"] != ro["orders"]:
            raise ValueError(f"Off-arm orders diverged at {key}")
        old_cities={c["id"]:c for c in old["cities"]}
        new_cities={c["id"]:c for c in new["cities"]}
        if old_cities.keys()!=new_cities.keys():
            raise ValueError("City IDs changed between arms")
        for c in old_cities.values():
            town = new_cities[c["id"]]
            if len(c["orders"])>1 or len(town["orders"])>1:
                raise ValueError("More than one final production order for a city")
            hit = c["name"] in old["actual"] and bool(target.intersection(c["orders"]))
            rows.append(dict(tag=key[0],turn=key[1],frame=key[2],city=c["name"],city_id=c["id"],
                             control_reproduced=hit,food_surplus=c["food"],population=c["pop"],
                             housing=c["housing"],queue=c["item"],control_claim=c["name"] in old["actual"],
                             candidate_claim=c["name"] in new["actual"],
                             control_order=" ".join(c["orders"]),candidate_order=" ".join(town["orders"]),
                             orders_changed=old["orders"]!=new["orders"],
                             off_orders_match=lo["orders"]==ro["orders"],prefix_sha256=old["sha256"]))
    hits=[r for r in rows if r["control_reproduced"]]
    report=dict(trial=a.trial,games=len({k[0] for k in left}),frames=len(left),
                changed_frames=sum(left[k]["orders"]!=right[k]["orders"] for k in left),
                identical_off=len(left),target_city_observations=len(rows),
                control_reproduced=len(hits),remaining_claims=sum(r["candidate_claim"] for r in hits),
                changed_target_orders=sum(r["control_order"]!=r["candidate_order"] for r in hits),
                replacements=dict(collections.Counter(r["candidate_order"] or "no new order" for r in hits)))
    print(json.dumps(report))
    a.out.parent.mkdir(parents=True,exist_ok=True)
    a.out.with_suffix(".json").write_text(json.dumps(report,indent=2)+"\n")
    with a.out.with_suffix(".csv").open("w",newline="") as f:
        w=csv.DictWriter(f,fieldnames=rows[0].keys())
        w.writeheader()
        w.writerows(rows)

if __name__ == "__main__":
    main()
