#!/usr/bin/env python3
"""Compare original Science simulations with the live field on the same victory settings."""
import argparse
from collections import Counter
import csv
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess

from compare import lines, require
from leader_gap import MARKS, FACTORS, summarize
from ledger import ROOT, read_object
from retest import ORIGINAL
from study import write_csv

FLAGS=("diplomatic","religious","conquest","score","technology","culture")
SCIENCE=(0,0,1,1,1,1)


def records(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def settings(repo,folder):
    rows=[]
    with subprocess.Popen(["git","-C",str(repo),"cat-file","--batch"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as batch:
        for game in records(folder/"deity.csv"):
            d=json.loads(read_object(batch,"runs/"+game["tag"]+"/summary.json"))
            victories=(d.get("seat") or {}).get("victories") or {}
            disabled=d.get("victories_off")
            row=dict(tag=game["tag"])
            for key in FLAGS:
                value=victories.get(key)
                if value is None and isinstance(disabled,list):
                    value="VICTORY_"+key.upper() not in disabled
                require(type(value)==bool,"missing victory setting")
                row[key]=int(value)
            rows.append(row)
        batch.stdin.close()
    write_csv(folder/"settings.csv",rows)


def simulated(games):
    out=[]
    for g in games:
        require(g["seat"]==0 and g["victories"]=="science,culture,domination,score","different field")
        for t in MARKS:
            readings=g["marks"].get(str(t),[])
            if not readings or not readings[0]["alive"] or readings[0]["pop"]<=0:
                continue
            us=readings[0]
            known=[s for s in readings[1:] if s["met"] and s["alive"]]
            if not known:
                continue
            top=max(known,key=lambda s:s["science"])
            if min(us["cities"],top["cities"],top["pop"])<=0:
                continue
            out.append(dict(tag=str(g["seed"]),mark=t,turn=t,diplo=0,lane="science",
                            rivals_read=len(known),tied_leaders=sum(s["science"]==top["science"] for s in known),
                            cities=us["cities"],population=us["pop"],science=us["science"],
                            leader_cities=top["cities"],leader_population=top["pop"],leader_science=top["science"]))
    return out


def summarize_field(name,n,wins,sample):
    rows=[]
    for group in summarize(sample):
        if group["lane"]!="science" or group["diplomatic"]!="off":
            continue
        points=[r for r in sample if int(r["mark"])==group["mark"]]
        median=lambda k:statistics.median(float(r[k]) for r in points)
        row=dict(field=name,maps=n,wins=wins,turn=group["mark"],measured=group["games"],
                 rivals_read=median("rivals_read"),science=median("science"),
                 rival_science=median("leader_science"),median_gap=statistics.median(
                     float(r["leader_science"])-float(r["science"]) for r in points),
                 mean_gap=group["mean_gap"])
        for k in FACTORS:
            for prefix in ("our_","leader_","effect_"):
                row[prefix+k]=group[prefix+k]
        rows.append(row)
    return rows


def table(folder,control):
    games=records(folder/"deity.csv")
    setups=records(folder/"settings.csv")
    flags={s["tag"]:tuple(int(s[k]) for k in FLAGS) for s in setups}
    require(len(flags)==len(setups)==len(games)==200 and all(
        flags[g["tag"]][0]==int(g["diplo"]) and set(flags[g["tag"]])<={0,1} for g in games),
        "different live games or settings")
    cohort=[r for r in games if r["lane"]=="science" and flags[r["tag"]]==SCIENCE]
    ids={r["tag"] for r in cohort}
    live=[r for r in records(folder/"leaders.csv") if r["tag"] in ids]
    sim=list(lines(control))
    require(len(sim)==64 and len({r["seed"] for r in sim})==64,"incomplete control comparison")
    proxy=simulated(sim)
    return (summarize_field("Firaxis",len(cohort),sum(int(r["win"]) for r in cohort),live)
            +summarize_field("Simulation",len(sim),sum(int(r["won"]) for r in sim),proxy))


FIRST=812120000
N=12
FIELD=ROOT/"experiments"/"field"
CONTROL=ROOT/"experiments"/"theater"/"race-control.jsonl.gz"


def alternate(control,path):
    seeds=range(FIRST,FIRST+N)
    original={g["seed"]:g for g in lines(control) if g["seed"] in seeds}
    games=list(lines(path))
    require(len(games)==N and set(original)=={g["seed"] for g in games}==set(seeds),"not paired")
    details=[]
    arms=[("calibrated",list(original.values())),("faithful",games)]
    profiles=[]
    for name,sample in arms:
        for game in sorted(sample,key=lambda g:g["seed"]):
            base=original[game["seed"]]
            for k in ["arm","seat","commit","civs","shape","difficulty","barbarians","play_on","victories"]:
                require(game[k]==base[k],f"different {k} in field probe")
            field=game["field"]
            require(field["name"]==name and game["commit"]==ORIGINAL and game["arm"]["hash"]=="4edd6a554ce843e6",
                    "field probe build or arm mismatch")
            if name=="faithful":
                require(field==dict(base["field"],name="faithful",chairs="faithful",rung="emperor",
                                    pace=True,late_science=75),"unexpected faithful settings")
            win=game["first_victory"] or {}
            details.append(dict(model=name,seed=game["seed"],civilization=game["civs"][0],
                                won=game["won"],first_result=win.get("victory"),first_turn=win.get("turn"),
                                landed=game["finish"],eliminated=game["eliminated"]))
        profiles.extend(summarize_field(name,N,sum(int(g["won"]) for g in sample),simulated(sample)))
    return profiles,details


def run(exe,out):
    sha=hashlib.sha256(exe.read_bytes()).hexdigest()
    require(sha==json.loads((ROOT/"data"/"builds.json").read_text())[ORIGINAL]["science_race"],
            "a fresh build needs both fresh arms")
    require(not out.exists(),"refusing to overwrite a saved comparison")
    out.parent.mkdir(exist_ok=True,parents=True)
    subprocess.run([str(exe.resolve()),"--strict-arm","--with",str(ROOT/"reproduce"/"science-live.txt"),
                    "--field","faithful","--start-seed",str(FIRST),"--games",str(N),"--jobs","1",
                    "--out",str(out.resolve())],cwd=out.parent,env={**os.environ,"CIVVIS_COMMIT":ORIGINAL},check=True)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,help="extract and validate all six victory settings from the pinned ledger")
    p.add_argument("--data",type=Path,default=ROOT/"data")
    p.add_argument("--settings-only",action="store_true")
    p.add_argument("--run",type=Path,help="same frozen Science binary as the archived control")
    p.add_argument("--faithful",type=Path,help="local input file or new output file with --run")
    args=p.parse_args()
    folder=args.data
    if args.repo:
        settings(args.repo,folder)
    data=records(folder/"settings.csv")
    print("Live masks",Counter(tuple(x[k] for k in FLAGS) for x in data))
    if not args.settings_only:
        entries=table(folder,CONTROL)
        write_csv(folder/"field-check.csv",entries)
        for row in entries:
            print(row["field"],row["turn"],row["measured"],"of",row["maps"],
                  *[round(row[k],1) for k in ("science","rival_science","median_gap","mean_gap")])
        if args.run:
            require(args.faithful is not None and args.faithful.suffix==".jsonl","choose a new .jsonl destination")
            run(args.run,args.faithful)
        source=args.faithful or FIELD/"faithful.jsonl.gz"
        if source.is_file():
            profiles,details=alternate(CONTROL,source)
            FIELD.mkdir(exist_ok=True)
            write_csv(FIELD/"settings.csv",profiles)
            write_csv(FIELD/"first-results.csv",details)
