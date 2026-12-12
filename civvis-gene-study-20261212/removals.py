#!/usr/bin/env python3
"""Check one-at-a-time removals in the unchanged historical Science build."""
from pathlib import Path
import argparse
import csv
import hashlib
import json
import os
import subprocess

from compare import except_fields, read_race, require, race_metrics, summaries, write_result
from retest import ORIGINAL, ROOT
from study import write_csv

FOLDER = ROOT/"experiments"/"removals"
CONCERNS = {
    "plaza":["plaza-in-the-district-list"],
    "denial":["denial-outranks-expansion"],
    "theaters":["culture-defense-theater","culture-defense-theater-2"],
    "chop":["chop-for-expansion"],
    "housing":["neighborhood-houses-the-capped-city"],
}
START = 812120000
N = 12


def plan(key):
    remove=CONCERNS[key]
    base=(ROOT/"reproduce"/"science-live.txt").read_text().splitlines()
    version=FOLDER/("without-"+key+".txt")
    changed=version.read_text().splitlines()
    require(len(base)==731 and all(base.count(t)==1 for t in remove),"unexpected Science plan")
    require([t for t in base if t not in remove]==changed,"other settings changed")
    with (ROOT/"data"/"registry.csv").open() as f:
        rows={r["gene"]:r for r in csv.DictReader(f)}
    require(all(rows[t]["deployment_list"]=="0" for t in remove),"removed gene already deployed")
    return version


def run(exe,out):
    digest=hashlib.sha256(exe.read_bytes()).hexdigest()
    recorded=json.loads((ROOT/"data"/"builds.json").read_text())[ORIGINAL]["science_race"]
    require(digest==recorded,"a different binary needs fresh baseline games")
    out.mkdir(exist_ok=True,parents=True)
    for key in CONCERNS:
        field=plan(key)
        dest=out/(key+".jsonl")
        if dest.exists():
            read_race(dest,range(START,START+N))
            continue
        print("Removing",key,flush=True)
        with dest.with_suffix(".log").open("w") as log:
            subprocess.run([str(exe.resolve()),"--strict-arm","--with",str(field),"--start-seed",
                            str(START),"--games",str(N),"--jobs","1","--out",str(dest.resolve())],
                           cwd=out,stdout=log,stderr=log,env={**os.environ,"CIVVIS_COMMIT":ORIGINAL},check=True)
        read_race(dest,range(START,START+N))
        print("Completed",key,flush=True)


def contrast(control_file,removed_file,key):
    plan(key)
    baseline,h=read_race(control_file,range(START,START+64))
    changed,q=read_race(removed_file,range(START,START+N))
    require(except_fields(h,{"arm"})==except_fields(q,{"arm"}),"change in field")
    require(h["arm"]["hash"]=="4edd6a554ce843e6" and h["arm"]["hash"]!=q["arm"]["hash"]
            and q["arm"]["forced"]==540-len(CONCERNS[key])
            and q["arm"]["treatments"]==876-len(CONCERNS[key]) and q["arm"]["withheld"]==0
            and q["arm"]["already_deployed"]==191 and q["arm"]["label"]=="without-"+key,
            "unexpected treatment change")
    rows=[]
    for seed in sorted(changed):
        a,b=baseline[seed],changed[seed]
        require(a["commit"]==b["commit"]==ORIGINAL,"source changed")
        require(a["civs"]==b["civs"],"rivals changed")
        clean=lambda g:except_fields(g,{"secs","arm"})
        row=dict(seed=seed,civ=a["civs"][0],changed=clean(a)!=clean(b))
        for label,game in [("control",a),("candidate",b)]:
            row.update({label+"_"+k:v for k,v in race_metrics(game).items() if k!="wall_seconds"})
        rows.append(row)
    metrics=summaries(rows,["restricted_landing","win","landed","science100","cities100","science150","production150"])
    result=dict(removed=CONCERNS[key],arm=q["arm"],games=N,changed=sum(r["changed"] for r in rows),
                original_wins=sum(r["control_win"] for r in rows),
                wins_after_removal=sum(r["candidate_win"] for r in rows),metrics=metrics)
    return result,rows


def summary_row(data,key):
    record={k:v for k,v in data.items() if k not in ("arm","metrics","removed")}
    record.update(behavior=key,**{"landing_"+k:v for k,v in data["metrics"]["restricted_landing"].items()})
    return record


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--run",type=Path,help="original pinned science_race binary")
    p.add_argument("--input",type=Path,default=FOLDER,help="new working folder for --run or archived trials")
    p.add_argument("--control",type=Path,default=ROOT/"experiments"/"theater"/"race-control.jsonl.gz")
    p.add_argument("--out",type=Path,default=FOLDER)
    a=p.parse_args()
    if a.run:
        run(a.run,a.input)
    results=[]
    for key in CONCERNS:
        name=a.input/(key+".jsonl")
        file=name if name.exists() else name.with_suffix(".jsonl.gz")
        data,rows=contrast(a.control,file,key)
        write_result(a.out/key,data,rows)
        record=summary_row(data,key)
        results.append(record)
        print(record)
    write_csv(a.out/"summary.csv",results)


if __name__=="__main__":
    main()
