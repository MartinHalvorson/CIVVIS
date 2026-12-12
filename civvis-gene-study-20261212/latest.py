#!/usr/bin/env python3
"""Evaluate the frozen signals against the later #7152 publication separately."""
import argparse
import csv
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess

from compare import require
from confirmation import calculate, coverage
from registry_update import DATA, by_name, outline, snapshot, THIRD_REV as REV, THIRD_REPORT as REPORT
from study import ROOT, write_csv

ARCHIVE=ROOT/"reports"/"23.json.gz"
REGISTRY=DATA/"registry-7152.csv"
META=DATA/"registry-7152.json"

def get(file):
    return json.loads(file.read_text())

def capture(repo):
    raw=subprocess.check_output(["git","-C",str(repo),"show",REV+":"+REPORT])
    require(not re.search(br"/(?:Users|private/tmp|home|var/folders)/|\S+@\S+\.\w+",raw),"check report privacy")
    if not ARCHIVE.exists():
        ARCHIVE.write_bytes(gzip.compress(raw,compresslevel=4,mtime=0))
    require(gzip.decompress(ARCHIVE.read_bytes())==raw,"snapshot changed")
    rows,meta=snapshot(repo,REV)
    write_csv(REGISTRY,rows)
    META.write_text(json.dumps(meta,indent=2)+"\n")

def assess():
    raw=gzip.decompress(ARCHIVE.read_bytes())
    d=json.loads(raw)
    require(d["profile"]["batch"]["target_games"]==10000 and d["batch"]["complete_games"]==8829 and
            d["victory_masks"]["by_mask"]=={"none":2941,"diplomatic":2944,"diplomatic+religious":2944},
            "the latest completed sample changed")
    old=by_name("registry-update.csv")
    registry=by_name(REGISTRY.name)
    published=get(META)
    derived=outline(list(registry.values()))
    require(published["revision"]==REV and {k:published[k] for k in derived}==derived,
            "bad registry metadata")
    variable={n for n,r in registry.items() if int(r["screenable"])}
    require(len(variable)==1219 and len(registry)==1254 and old.keys()<=registry.keys(),"registry drift")
    new=sorted(registry.keys()-old.keys())
    probes=[r for r in published["probes"] if r["gene"] in new]
    require(len(probes)==len(new)==2 and all(not r["dirty"] and r["games"]==6 and
            r["on"]==2 and r["off"]==4 and r["rival_chairs"]==5 for r in probes),"different entry checks")
    deploy={n for n,r in registry.items() if int(r["now_deployed"])}
    before={n for n,r in old.items() if int(r["now_deployed"])}
    summary,rows=calculate(d,deploy,DATA,REV,REPORT,8829)
    require(d["profile"]["build"]["commit"]=="4f84e4c9d00e4fa254eee2ab8085f4fe637d540b" and
            len(deploy)==350 and len(before)==334 and all(get(DATA/(n+".json"))["seed_last"]<summary["seed_first"]
             for n in ("confirmation","repeat")),"overlap or wrong deployment")
    prior=by_name("both-checks.csv")
    focus={r["gene"]:r for r in rows if r["flag"]}
    require(focus.keys()==prior.keys() and all(v["same_sign"] is not None for v in focus.values()),
            "third test does not use the original list")
    matching=[n for n,r in focus.items() if r["same_sign"] and int(prior[n]["matches_both"])]
    passing=[n for n,r in focus.items() if r["bonferroni_p"]<.05 and int(prior[n]["confirmed_both"])]
    seen={v["gene"] for v in rows if v["next_pp"] is not None}
    require(published["publication_report"]==REPORT and published["original_gaps"]==[] and
            seen=={k for k,v in registry.items() if int(v["third_measured"])},
            "latest report and measured registry differ")
    seen.update(n for n,r in registry.items() if any(int(r[k]) for k in ("reports","first_measured","second_measured")))
    require(seen<=variable,"a fixed setting entered the estimates")
    missing=sorted(variable-seen)
    with (DATA/"report-sources.csv").open() as f:
        previous=sum(int(r["games"]) for r in csv.DictReader(f))
    require(previous==79725 and len(seen)==published["continuous"]==len(variable)-len(missing),"unexpected coverage")
    summary.update(archive=str(ARCHIVE.relative_to(ROOT)),sha256=hashlib.sha256(raw).hexdigest(),
                   games_total=previous+summary["games"],entries=len(registry),variable=len(variable),
                   force_count=published["force_count"],matching_three=len(matching),passing_three=passing,
                   changed_on=sorted(deploy-before),changed_off=sorted(before-deploy),
                   estimates=len(seen),no_standard_estimate=missing,added=new,small_probes=probes)
    return summary,rows

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo",type=Path,help="Capture or recheck the pinned publication from Git")
    args=parser.parse_args()
    if args.repo:
        capture(args.repo)
    summary,rows=assess()
    (DATA/"third.json").write_text(json.dumps(summary,indent=2,allow_nan=False)+"\n")
    write_csv(DATA/"third.csv",rows)
    write_csv(DATA/"third-coverage.csv",coverage(DATA,"third.csv"))
    print(summary["counts"]["all"],summary["matching_three"],summary["passing_three"])
    print(summary["games_total"],summary["estimates"],summary["no_standard_estimate"])
    print(len(summary["changed_on"]),len(summary["changed_off"]))

if __name__=="__main__":
    main()
