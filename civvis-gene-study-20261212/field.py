#!/usr/bin/env python3
"""Paired development checkpoints and indicative live sample sizes. All records are historical."""
from collections import Counter
import csv
import json
import math
from statistics import NormalDist, median

from study import ROOT, write_csv


def interval(wins,n):
    """Two-sided Wilson interval, percentages."""
    z=NormalDist().inv_cdf(.975)
    half=z*math.sqrt(wins*(1-wins/n)+z*z/4)
    center=wins+z*z/2
    return [100*max(0,center-half)/(n+z*z),100*min(n+z*z,center+half)/(n+z*z)]


def sample_size(old,new):
    """Planning approximation for two independent, equally sized cohorts."""
    if not 0<old<new<1:
        raise ValueError("Use distinct probabilities inside (0,1)")
    center=(old+new)/2
    critical=NormalDist().inv_cdf(.975)
    power=NormalDist().inv_cdf(.80)
    return math.ceil(((critical*math.sqrt(2*center*(1-center))
                      +power*math.sqrt(old*(1-old)+new*(1-new)))/(new-old))**2)


def cohort(games):
    n=len(games)
    won=sum(int(g["win"]) for g in games)
    endings=Counter()
    for g in games:
        if g["win"]=="1":
            endings["wins"]+=1
        elif g["result"]=="defeat":
            endings["eliminations"]+=1
        elif g["victory"]=="technology":
            endings["science"]+=1
        elif g["victory"]=="culture":
            endings["culture"]+=1
        else:
            endings["other"]+=1
    stats={}
    for k in ("science","production","cities","population","military"):
        data=[]
        for t in (50,75,100,150):
            col=k+str(t)
            paired=[(float(g[col]),float(g["rival_"+col])) for g in games
                    if g[col] and g["rival_"+col]]
            us=[x for x,y in paired]
            rival=[y for x,y in paired]
            med=lambda a:round(median(a),3) if a else None
            data.append(dict(turn=t,games=len(paired),ours=med(us),rival=med(rival),
                             difference=med([x-y for x,y in paired]),
                             at_parity=sum(x>=y for x,y in paired)))
        stats[k]=data
    return dict(games=n,wins=won,interval=interval(won,n),endings=dict(endings),milestones=stats)


def settings(folder):
    with (folder/"settings.csv").open() as f:
        return {r["tag"]:int(r["religious"]) for r in csv.DictReader(f)}


def variants(game,religious):
    if int(game["diplo"]):
        return "all","on"
    if religious is None:
        return "all","off"
    return "all","off","diploOnly" if religious[game["tag"]] else "bothOff"


def calculate(folder):
    with (folder/"deity.csv").open() as f:
        games=list(csv.DictReader(f))
    religious=settings(folder)
    groups={}
    milestones=[]
    design=[]
    for lane in ["all",*sorted({g["lane"] for g in games})]:
        for setting in ("all","on","off","diploOnly","bothOff"):
            selected=[g for g in games if (lane=="all" or g["lane"]==lane) and
                      setting in variants(g,religious)]
            if not selected:
                continue
            g=cohort(selected)
            groups[lane+"-"+setting]=g
            for k,values in g["milestones"].items():
                for row in values:
                    milestones.append(dict(lane=lane,diplomatic=setting,metric=k,**row))
            if g["games"]>=50 and 0<g["wins"]<g["games"]:
                base=g["wins"]/g["games"]
                for lift in (.03,.05,.08,.10):
                    design.append(dict(lane=lane,diplomatic=setting,games=g["games"],wins=g["wins"],
                                       base_percent=100*base,lift_pp=100*lift,
                                       per_arm=sample_size(base,base+lift)))
    return groups,milestones,design


def main():
    groups,milestones,design=calculate(ROOT/"data")
    write_csv(ROOT/"data"/"milestones.csv",milestones)
    write_csv(ROOT/"data"/"sample_sizes.csv",design)
    (ROOT/"data"/"field.json").write_text(json.dumps(groups,indent=2,allow_nan=False)+"\n")
    print(len(groups),"cohorts,",len(milestones),"development checkpoints")


if __name__=="__main__":
    main()
