#!/usr/bin/env python3
"""Trace paired seat groups at fixed turns and check the stock analyzer's win rates."""
import argparse
import csv
import gzip
import json
import math
from collections import defaultdict

from compare import read_screen, require
from retest import ROOT, TRIALS

CHECKPOINTS=tuple(range(25,176,25))
METRICS=("cities","science","culture","techs","civics","alive","military","wars")


def means(group):
    """Each observation is map weight, old enabled, old disabled, new enabled, new disabled."""
    if not group:
        return None
    n=len(group)
    total=math.fsum(g[0] for g in group)
    require(total>0 and all(g[0]>0 for g in group),"need positive map weights")
    a,b,c,d=(math.fsum(g[0]*g[k] for g in group)/total for k in range(1,5))
    delta=(c-a)-(d-b)
    residual=math.fsum((w*((z-x)-(v-y)-delta))**2 for w,x,y,z,v in group)
    return dict(mixed_maps=n,old_on=a,old_off=b,new_on=c,new_off=d,
                change_on=c-a,change_off=d-b,paired_change=delta,
                paired_se=math.sqrt((n/(n-1))*residual)/total if n>1 else None)


def values(rows,turn):
    points=[]
    for r in rows:
        matches=[m for m in r["trajectory"] if m["turn"]==turn]
        require(len(matches)<=1,"duplicate observation at checkpoint")
        if not matches:
            return None
        points.append(matches[0])
    return points


def timeline(a,b,index):
    require(a.keys()==b.keys(),"different seed windows")
    grouped=defaultdict(list)
    mixed=0
    for seed in a:
        old,new=a[seed],b[seed]
        ids=lambda rows:[(r["seat"],r["genome"],r["civ"],r["player_target"]) for r in rows]
        require(ids(old)==ids(new),"strategy or assignment drift")
        on=[r["genome"][index]=="1" for r in old]
        k=sum(on)
        if not 0<k<len(on):
            continue
        mixed+=1
        weight=k*(len(on)-k)/len(on)
        for turn in CHECKPOINTS:
            pair=[values(rows,turn) for rows in (old,new)]
            if None in pair:
                continue
            for metric in METRICS:
                group=[weight]
                for points in pair:
                    for flag in (True,False):
                        sample=[m[metric] for m,t in zip(points,on) if t==flag]
                        require(all(math.isfinite(v) for v in sample),"non-finite checkpoint")
                        scale=100 if metric=="alive" else 1
                        group.append(scale*math.fsum(sample)/len(sample))
                grouped[turn,metric].append(group)
    return [dict(turn=turn,metric=key,missing_mixed_maps=mixed-len(group),**means(group))
            for (turn,key),group in sorted(grouped.items())]


def standard(fit,seats,index,gene):
    n=len(seats)
    total=sum(len(rows) for rows in seats.values())
    require(fit["kind"]=="gene_screen_analysis" and not fit["batch"]["partial"] and
            fit["games"]==n and fit["seats"]==total and
            fit["batch"]["seed_window_played"]==[min(seats),max(seats)],"wrong analyzer input")
    require(len(fit["genes"])==1 and fit["genes"][0]["tag"]==gene,"wrong analyzer tag")
    g=fit["genes"][0]
    info={}
    for label,bit in (("on","1"),("off","0")):
        subset=[r for rows in seats.values() for r in rows if r["genome"][index]==bit]
        count=sum(r["win"] for r in subset)
        require(len(subset)==g["n_"+label] and len(subset)>0 and
                math.isclose(count/len(subset),g["win_"+label],abs_tol=1e-10),"stock rate differs")
        info.update({label+"_seats":len(subset),label+"_wins":count,label+"_win_pct":100*count/len(subset)})
    require(math.isclose(info["on_win_pct"]-info["off_win_pct"],g["win_delta_pp"],abs_tol=1e-10),
            "stock marginal win difference disagrees with screen")
    return dict(games=n,**info,marginal_pp=g["win_delta_pp"],marginal_se_pp=g["win_se_pp"],
                adjusted_pp=g["adjusted_pp"],adjusted_se_pp=g["adjusted_se_pp"])


def tables(available=False):
    stock,profiles=[],[]
    for key,spec in TRIALS.items():
        if not spec.screen:
            continue
        folder=ROOT/"experiments"/key
        fits=[folder/f"screen-{arm}-fit.json.gz" for arm in ("control","candidate")]
        if available and (not (folder/"screen.json").exists() or not all(f.is_file() for f in fits)):
            continue
        start,n=spec.screen
        games=[]
        summary=json.loads((folder/"screen.json").read_text())
        for arm,file in zip(("control","candidate"),fits):
            rows,h=read_screen(folder/f"screen-{arm}.jsonl.gz",range(start,start+n),spec.culture_only)
            require(h["screened"]==[spec.gene] and h["build"]["commit"]==getattr(spec,arm),"wrong revision")
            index=h["genes"].index(spec.gene)
            if games:
                require(first==index,"gene index drift")
            first=index
            games.append(rows)
            with gzip.open(file,"rt") as f:
                fit=json.load(f)
            result=standard(fit,rows,index,spec.gene)
            stock.append(dict(trial=key,gene=spec.gene,arm=arm,**result,
                              within_map_pp=summary["metrics"]["win_pp"][arm]))
        for row in timeline(*games,index):
            metric=row["metric"]+"100"
            if row["turn"]==100 and metric in summary["metrics"]:
                v=summary["metrics"][metric]
                require(row["mixed_maps"]==v["informative"] and
                        math.isclose(row["paired_change"],v["delta"],abs_tol=1e-9),
                        "turn 100 disagrees with independent comparison")
            profiles.append(dict(trial=key,gene=spec.gene,**row))
    return stock,profiles


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--available",action="store_true",help="check completed pairs without writing tables")
    args=p.parse_args()
    for file,table in zip(["standard.csv","trajectories.csv"],tables(args.available)):
        if not args.available:
            with (ROOT/"data"/file).open("w",newline="") as f:
                out=csv.DictWriter(f,fieldnames=table[0])
                out.writeheader()
                out.writerows(table)
        print(len(table),file)
