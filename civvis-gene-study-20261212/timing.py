#!/usr/bin/env python3
"""Rebuild or reuse the two preservation players and alternate who runs first per seed."""
import argparse
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys

from compare import read_screen, require
from retest import UNIT, MASK, cache_flags, executable, identity, prerequisites
from speed import quantify
from study import write_csv


def plan(seed,games,out):
    for i in range(games):
        turn=seed+i
        for arm in (("control","candidate") if i%2==0 else ("candidate","control")):
            dest=out/f"unit-{arm}-{turn}.jsonl"
            flags=["--genes",UNIT.gene,"--p-on","0.99","--p-default-on","0.5","--games","1",
                   "--jobs","1","--start-seed",str(turn),"--victory-mask",MASK,"--out",str(dest)]
            yield arm,turn,dest,flags


def counters(text,seed,arm):
    out=dict(seed=seed,arm=arm)
    for k,v in [("instructions","instructions retired"),("cycles","cycles elapsed"),
                ("peak_bytes","peak memory footprint")]:
        readings=re.findall(r"^\s*(\d+)\s+"+v+r"\s*$",text,re.M)
        if len(readings)==1:
            out[k]=int(readings[0])
    return out


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,default=Path.cwd())
    p.add_argument("--out",type=Path)
    p.add_argument("--seed",type=int,default=UNIT.screen[0])
    p.add_argument("--games",type=int,default=UNIT.screen[1])
    p.add_argument("--build-jobs",type=int,default=2)
    p.add_argument("--run",action="store_true")
    cache_flags(p)
    args=p.parse_args()
    if args.seed<0 or min(args.games,args.build_jobs)<1:
        p.error("Use a nonnegative seed and positive game and worker counts")
    if args.run and not args.out:
        p.error("Use a new --out directory for a run")
    out=args.out.resolve() if args.out else Path("output")
    tool="gene_screen"
    builds={}
    if args.run:
        known=prerequisites(p,args,UNIT,tool)
        out.mkdir(parents=True,exist_ok=False)
        for label in ("control","candidate"):
            rev=getattr(UNIT,label)
            builds[label]=executable(args,known,rev,tool,out,label)
        require(builds["control"][1]!=builds["candidate"][1],"same binary in both arms")
        record={label:identity(getattr(UNIT,label),tool,pair[1]) for label,pair in builds.items()}
        (out/"launch.json").write_text(json.dumps(record,indent=2)+"\n")
    for arm,seed,dest,flags in plan(args.seed,args.games,out):
        rev=getattr(UNIT,arm)
        print("CIVVIS_COMMIT="+rev,shlex.join([tool,*flags]),flush=True)
        if not args.run:
            continue
        binary,digest=builds[arm]
        cmd=[str(binary),*flags]
        if sys.platform=="darwin":
            cmd=["/usr/bin/time","-lp",*cmd]
        log=dest.with_suffix(".log")
        with log.open("x") as output:
            subprocess.run(cmd,cwd=out,stdout=output,stderr=subprocess.STDOUT,check=True,
                           env={**os.environ,"CIVVIS_COMMIT":rev})
        if sys.platform=="darwin":
            observed=counters(log.read_text(),seed,arm)
            dest.with_suffix(".counters.json").write_text(json.dumps(observed)+"\n")
        _,header=read_screen(dest,range(seed,seed+1))
        build=header["build"]
        require(build["commit"]==rev and build["binary_sha256"]==digest,"different executable")
    if args.run:
        rows,summary=quantify(out,args.seed,args.games)
        write_csv(out/"speed.csv",rows)
        (out/"speed.json").write_text(json.dumps(summary,indent=2,allow_nan=False)+"\n")
        print(summary["matching_seats"],"identical gameplay records")
        print("CPU per turn",summary["cpu_turn_geometric_pct"])


if __name__=="__main__":
    main()
