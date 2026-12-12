#!/usr/bin/env python3
"""Count the switches actually reported by the first saved decider in each live game."""
import argparse
import collections
import csv
import gzip
import json
from pathlib import Path
import re
import subprocess

from compare import lines, require
from ledger import ROOT, read_object
from port_frames import matched
from study import write_csv

DATA=ROOT/"data"
SOURCE=DATA/"startup.jsonl.gz"
KEYS=("treatments","forced","ledger_withheld")


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def save(repo,path):
    # Only carry the recorded gene lists and count of distinct code revisions.
    # No user-supplied labels, runtime paths or full gameplay events.
    with subprocess.Popen(["git","-C",str(repo),"cat-file","--batch"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as batch, gzip.open(path,"xt") as f:
        for g in read(DATA/"deity.csv"):
            record=json.loads(read_object(batch,"runs/"+g["tag"]+"/summary.json"))
            switches=record.get("genome_treatments") or {}
            row=dict(tag=g["tag"],revisions=len(set(record.get("decider_revisions") or [])))
            for key in KEYS:
                selected=switches.get(key)
                if selected is not None:
                    require(isinstance(selected,list) and all(re.fullmatch(r"[a-z0-9-]+",s) for s in selected),
                            "unexpected gene spelling")
                row[key]=selected
            print(json.dumps(row,separators=(",",":")),file=f)
        batch.stdin.close()
        require(batch.wait()==0,"incomplete summary extraction")


def counts(entries,group):
    included=[r for r in entries if r["tag"] in group]
    require(group and len(group)==len(included)==len({r["tag"] for r in included}),
            "missing or duplicated game")
    totals=dict(games=len(included),multiple_revisions=sum(r["revisions"]>1 for r in included))
    result={}
    for k in KEYS:
        available=[r[k] for r in included if r[k] is not None]
        totals[k]=len(available)
        result[k]=collections.Counter(t for tags in available for t in set(tags))
    return totals,result


def tables():
    entries=list(lines(SOURCE))
    games=read(DATA/"deity.csv")
    root={g["tag"] for g in games}
    require(len(entries)==len(root)==len(games)==200,"different study group")
    tags={r["gene"] for r in read(DATA/"registry.csv")}
    for row in entries:
        for name in KEYS:
            tags.update(row[name] or [])
    groups={"all":root,"matched":{g["tag"] for g in matched()}}
    for lane in sorted({g["lane"] for g in games}):
        groups[lane]={g["tag"] for g in games if g["lane"]==lane}
    summary={}
    by_gene={t:dict(gene=t) for t in sorted(tags)}
    for label,group in groups.items():
        meta,tallies=counts(entries,group)
        summary[label]=meta
        for gene,row in by_gene.items():
            for k in KEYS:
                row[label+"_"+k]=tallies[k][gene]
    return list(by_gene.values()),summary


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,help="fetch the original lists into a new archive")
    p.add_argument("--out",type=Path,default=SOURCE)
    a=p.parse_args()
    if a.repo:
        save(a.repo,a.out)
        if a.out!=SOURCE:
            raise SystemExit(0)
    rows,metadata=tables()
    write_csv(DATA/"startup.csv",rows)
    (DATA/"startup.json").write_text(json.dumps(metadata,indent=2)+"\n")
    print(len(rows),"gene names",metadata["all"],metadata["matched"])
