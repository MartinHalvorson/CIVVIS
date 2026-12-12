#!/usr/bin/env python3
"""Identify the paired maps that move a self-play estimate and reconstruct their commands."""
import argparse
import csv
import json
import math
from pathlib import Path

from compare import read_race, read_screen, require
from retest import ROOT, TRIALS
from study import write_csv


def ending(winner,civs,on,victory,turn):
    if winner is not None:
        require(type(winner)==int and 0<=winner<len(civs),"unexpected winning seat")
    return dict(winner=winner,civilization=civs[winner] if winner is not None else "",
                group=("enabled" if on[winner] else "other") if winner is not None else "undecided",
                victory=victory or "",turn=turn)


def pair(row,mode,control,candidate,on,civs):
    n,k=len(on),sum(on)
    require(len(civs)==n==6 and all(t in (0,1) for t in on),"different map size or draw")
    share=k/n
    if mode=="race":
        require(list(on)==[1,0,0,0,0,0],"unexpected race seat")
        share=0
    def value(arm):
        return 0 if arm["winner"] is None else on[arm["winner"]]-share
    flips=value(candidate)-value(control)
    row.update(enabled=k,weight=(1 if mode=="race" else k*(n-k)/n),
               change_numerator=flips,changed_winner=int(control["winner"]!=candidate["winner"]),
               changed_group=int(control["group"]!=candidate["group"]),
               enabled_seats=" ".join(str(i) for i,x in enumerate(on) if x),
               enabled_civs=", ".join(c for c,x in zip(civs,on) if x))
    for name,info in (("control",control),("candidate",candidate)):
        row.update({name+"_"+field:v for field,v in info.items()})
    return row


def detail(a,b,gene,mode):
    if mode=="race":
        require(a["civs"]==b["civs"],"different race civilizations")
        civs=a["civs"]
        on=[1,0,0,0,0,0]
        def race_end(game):
            first=game["first_victory"] or {}
            seat=first.get("seat")
            require(bool(game["won"])==(seat==0),"first winner changed")
            return ending(seat,civs,on,first.get("victory"),first.get("turn") or game["turn_end"])
        return race_end(a),race_end(b),on,civs
    covars=lambda group:[(v["seat"],v["genome"],v["civ"],v["player_target"]) for v in group]
    require(covars(a)==covars(b),"different seats")
    civs=[g["civ"] for g in a]
    on=[int(g["genome"][gene]) for g in a]
    def selfplay(group):
        first=group[0]
        return ending(first["winner"],civs,on,first["victory"],first["turn"])
    return selfplay(a),selfplay(b),on,civs


def explain(folder,name,t,mode):
    start,n=t.batch(mode)
    seeds=range(start,start+n)
    with (folder/(mode+".csv")).open() as f:
        inputs=list(csv.DictReader(f))
    result=json.loads((folder/(mode+".json")).read_text())
    require(result["games"]==n and [int(g["seed"]) for g in inputs]==list(seeds),"partial input")
    def extract(arm):
        path=folder/(mode+"-"+arm+".jsonl.gz")
        if mode=="race":
            return read_race(path,seeds)
        return read_screen(path,seeds,t.culture_only)
    a,h=extract("control")
    b,q=extract("candidate")
    gene=None
    if mode=="screen":
        require(h["genes"]==q["genes"] and h["screened"]==q["screened"]==[t.gene],"different switch")
        gene=h["genes"].index(t.gene)
    rows=[]
    for g,seed in zip(inputs,seeds):
        args=detail(a[seed],b[seed],gene,mode)
        base=dict(trial=name,mode=mode,seed=seed,pr=t.pr,changed=int(g["changed"]=="True"),
                  blocked=g.get("mask","diplomatic+religious"))
        row=pair(base,mode,*args)
        key="win" if mode=="race" else "win_contrast"
        wanted=float(g["candidate_"+key])-float(g["control_"+key])
        require(math.isclose(wanted,row["change_numerator"],abs_tol=1e-12),"wrong winner attribution")
        require(row["changed"] or not row["changed_winner"],"unexplained changed winner")
        rows.append(row)
    numerator=math.fsum(r["change_numerator"] for r in rows)
    total=math.fsum(r["weight"] for r in rows)
    target=result["metrics"]["win"]["delta"] if mode=="race" else result["metrics"]["win_pp"]["delta"]/100
    require(total>0 and math.isclose(numerator/total,target,abs_tol=1e-12),"wrong aggregate")
    return rows


def table(available=False):
    rows=[]
    for name,t in TRIALS.items():
        for mode in ("screen","race"):
            folder=ROOT/"experiments"/name
            if not t.batch(mode) or available and not (folder/(mode+".json")).exists():
                continue
            group=explain(folder,name,t,mode)
            rows.extend(group)
    require(len(rows)==len({r["seed"] for r in rows}),"reused seed in primary trial")
    return rows


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--available",action="store_true",help="only completed comparisons")
    rows=table(p.parse_args().available)
    write_csv(ROOT/"data"/"seeds.csv",rows)
    for case in sorted({(r["trial"],r["mode"]) for r in rows}):
        sub=[r for r in rows if (r["trial"],r["mode"])==case]
        print(*case,len(sub),"maps, changed winner",sum(r["changed_winner"] for r in sub),
              "positive",sum(r["change_numerator"]>0 for r in sub),
              "negative",sum(r["change_numerator"]<0 for r in sub))
