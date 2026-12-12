#!/usr/bin/env python3
"""Check the Culture policy occupancy probe on four small self-play maps."""
from collections import Counter
from pathlib import Path
import csv
import json
from compare import require

SEEDS = range(7361200,7361204)
KINDS = ("writer","artist")
ROOT = Path(__file__).resolve().parent/"experiments"/"cards"


def spells(blocked):
    """One continuous run per map, seat and card even when the offered creator changes."""
    histogram=Counter()
    for seed,turn,pid,kind in blocked:
        if (seed,turn-1,pid,kind) in blocked:
            continue
        t=turn+1
        while (seed,t,pid,kind) in blocked:
            t+=1
        histogram[t-turn]+=1
    require(sum(k*v for k,v in histogram.items())==len(blocked),"lost blocked turns")
    return dict(periods=sum(histogram.values()),longest=max(histogram,default=0),
                single_turns=histogram[1],repeat_turns=len(blocked)-sum(histogram.values()),
                lengths={str(k):histogram[k] for k in sorted(histogram)})


def occupancy(file):
    counts={k:Counter(observations=0,held=0,no_slots=0,funded_without_slots=0,exhausted=0)
            for k in KINDS}
    keys=set()
    occupied=set()
    per_map=Counter()
    with file.open() as f:
        for row in csv.DictReader(f):
            seed,turn,pid=[int(row[k]) for k in ("seed","turn","seat")]
            kind=row["kind"]
            key=(seed,turn,pid,kind)
            require(seed in SEEDS and 1<=turn<=145 and pid in range(4) and kind in KINDS,
                    f"unexpected Culture case {key}")
            require(key not in keys,"duplicate card observation")
            keys.add(key)
            bucket=counts[kind]
            bucket["observations"]+=1
            gate=row["recruit"]
            require(row["card"] in ("0","1") and
                    (row["card"]=="1")==bool(gate in ("ready","no_slots","exhausted")) and
                    (row["card"]=="0")==bool(gate=="unprobed"),"inconsistent recruitment probe")
            blocked=gate=="no_slots"
            due=blocked and float(row["points"])>=float(row["price"])
            if due:
                occupied.add(key)
            bucket["held"]+=int(row["card"])
            bucket["exhausted"]+=int(gate=="exhausted")
            bucket["no_slots"]+=int(blocked)
            bucket["funded_without_slots"]+=int(due)
            per_map[str(seed)]+=int(due)
    require(set(per_map)==set(map(str,SEEDS)),"missing Culture map")
    for seed,turn,pid,kind in keys:
        require(all((seed,turn,pid,k) in keys for k in KINDS),"missing class at one observation")
    return dict(**counts,per_map=per_map,major_turns=len(keys)//2,blocked_periods=spells(occupied),
                held=sum(v["held"] for v in counts.values()),funded_without_slots=sum(per_map.values()))


def end_counts(file):
    with file.open() as f:
        rows=list(csv.DictReader(f))
    require(len(rows)==16 and {(int(r["seed"]),int(r["seat"])) for r in rows}==
            {(s,p) for s in SEEDS for p in range(4)},"missing final Culture seat")
    return {k:sum(int(r[k]) for r in rows) for k in KINDS}


def summary(folder):
    before=occupancy(folder/"discovery"/"card-control.csv")
    require((before["held"],before["funded_without_slots"])==(1627,321),"discovery changed")
    totals={"discovery":before}
    for suffix in ("policy","people"):
        a,b=[folder/f"cards-{arm}-off-{suffix}.csv" for arm in ("control","candidate")]
        require(a.read_bytes()==b.read_bytes(),"off-arm Culture observations changed")
    for arm in ("control","candidate"):
        for switch in ("on","off"):
            name=f"{arm}-{switch}"
            metrics=occupancy(folder/f"cards-{name}-policy.csv")
            metrics["creators"]=end_counts(folder/f"cards-{name}-people.csv")
            totals[name]=metrics
    return totals


if __name__=="__main__":
    results=summary(ROOT)
    (ROOT/"diagnostic.json").write_text(json.dumps(results,indent=2)+"\n")
    print(json.dumps(results))
