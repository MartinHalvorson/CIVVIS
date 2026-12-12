#!/usr/bin/env python3
"""Freeze Deity game counts and development checkpoints from the CIVVIS ledger."""
import argparse
import collections
import csv
import json
from pathlib import Path
from statistics import median
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
LEDGER = "7d682d80dcabce28d395ad43c11832cada64c123"
START = "2026-12-06"
METRICS = ("cities", "population", "campuses", "districts", "science", "production",
           "military", "housing_capped", "amenity_short", "trade_routes", "trade_capacity",
           "rival_cities", "rival_population", "rival_production", "rival_military", "rival_science")
TECHS = ("writing", "apprenticeship", "education", "industrialization", "chemistry",
         "rocketry", "satellites", "nanotechnology", "smart_materials", "offworld_mission")
POLICIES = ("natural_philosophy", "rationalism", "international_space_agency", "urban_planning",
            "five_year_plan", "colonization", "serfdom", "craftsmen", "public_works")


def read_object(batch, name):
    batch.stdin.write((LEDGER+":"+name+"\n").encode())
    batch.stdin.flush()
    head = batch.stdout.readline().split()
    if len(head)!=3 or head[1]!=b"blob":
        raise ValueError(f"Missing {name}")
    raw = batch.stdout.read(int(head[-1]))
    if batch.stdout.read(1)!=b"\n":
        raise ValueError("Unexpected Git response")
    return raw


def flatten(g, record):
    r = g["row"]
    seat = record.get("seat") or {}
    conditions = seat.get("victories") or {}
    diplomatic = conditions.get("diplomatic")
    if diplomatic is None and record.get("victories_off") is not None:
        diplomatic = "VICTORY_DIPLOMATIC" not in record["victories_off"]
    if diplomatic is None:
        raise ValueError("Missing diplomatic setting for "+r["tag"])
    row = dict(tag=r["tag"], lane=r["target"], civilization=r["civ"],
               diplo=int(diplomatic), win=int(r["outcome"]=="win"), result=r["outcome"],
               victory=(r["victory"] or "").removeprefix("VICTORY_").lower(),
               turns=r["turns"], city_two=record.get("city_two_turn"), cities60=record.get("cities_at_60"))
    for t in (50,75,100,150):
        mark = (record.get("economy_marks") or {}).get(str(t)) or {}
        for k in METRICS:
            row[k+str(t)] = mark.get(k)
    for t in (100,150):
        for group,keys in (("tech_marks", ("techs","rival_techs")),
                           ("culture_marks",("domestic","tourists","rival_tourists"))):
            mark = (record.get(group) or {}).get(str(t)) or {}
            for k in keys:
                row[k+str(t)] = mark.get(k)
        boost = (record.get("boosts") or {}).get("at_t"+str(t)) or {}
        for k in ("techs_boosted","civics_adopted","civics_inspired"):
            row[k+str(t)] = boost.get(k)
    for k in ("spaceport_turn","launches_completed","offworld_turn","last_launch_turn",
              "flight_speed","rival_flight_speed"):
        row[k] = (record.get("launch_marks") or {}).get(k)
    for k in ("cities_lost","cities_taken","losses","kills","lost_when_salvageable"):
        row[k] = (record.get("combat") or {}).get(k)
    row["invasion"] = (record.get("first_invasion") or {}).get("turn")
    for k in ("offered","ours"):
        row["space_people_"+k] = (record.get("space_person_marks") or {}).get(k)
    policies = record.get("policy_tech_marks") or {}
    for tech in TECHS:
        row[tech] = (policies.get("techs") or {}).get("TECH_"+tech.upper())
    for policy in POLICIES:
        intervals = (policies.get("policies") or {}).get("POLICY_"+policy.upper()) or []
        row["first_"+policy] = intervals[0][0] if intervals else None
    return row


def describe(records):
    def stats(key):
        x = [r[key] for r in records if type(r[key]) in (float,int)]
        return {"n":len(x), "median":round(median(x),3) if x else None}
    return dict(games=len(records), wins=sum(r["win"] for r in records),
                outcomes=dict(collections.Counter(r["result"]+" "+(r["victory"] or "eliminated")
                                                  for r in records)),
                observations={key:stats(key) for key in records[0] if key not in
                              ("tag","lane","civilization","diplo","win","result","victory")})


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", required=True, type=Path)
    p.add_argument("--out", type=Path, default=ROOT/"data")
    args = p.parse_args()
    sys.path.insert(0, str(args.repo.resolve()/"tools"))
    import live_status as live
    with subprocess.Popen(["git","-C",str(args.repo),"cat-file","--batch"],
                          stdin=subprocess.PIPE,stdout=subprocess.PIPE) as batch:
        raw = live.parse_rows(read_object(batch,"results.jsonl").decode("utf8"))
        games = [g for g in live.games(raw) if g["launched"] >= START
                 and live.benchmark_setup(g["row"]) and live.level(g["row"].get("difficulty"))==8]
        records = [flatten(g,json.loads(read_object(batch, "runs/"+g["row"]["tag"]+"/summary.json")))
                   for g in games]
        batch.stdin.close()
    if (len(records),sum(r["win"] for r in records),sum(r["diplo"] for r in records),
        sum(r["win"] for r in records if not r["diplo"])) != (200,33,73,7):
        raise ValueError("Check the extraction against the frozen live_status report")
    groups = {"all":records}
    for lane in sorted(set(r["lane"] for r in records)):
        groups[lane]=[r for r in records if r["lane"]==lane]
    for name,group in list(groups.items()):
        for diplo in (0,1):
            subset=[r for r in group if r["diplo"]==diplo]
            if subset:
                groups[name+("_open" if diplo else "_no_diplo")]=subset
    report={"ledger":LEDGER,"start_utc":START,"groups":{k:describe(v) for k,v in groups.items()}}
    args.out.mkdir(exist_ok=True, parents=True)
    with (args.out/"deity.csv").open("w",newline="") as f:
        w=csv.DictWriter(f,fieldnames=records[0].keys())
        w.writeheader()
        w.writerows(records)
    (args.out/"deity.json").write_text(json.dumps(report,indent=2)+"\n")
    for k,v in report["groups"].items():
        print(k,v["wins"],"/",v["games"])

if __name__ == "__main__":
    main()
