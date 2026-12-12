#!/usr/bin/env python3
"""Report how much leverage one game has, and prospective precision at larger map counts."""
import argparse
import csv
import json
import math
from pathlib import Path
from statistics import NormalDist

from compare import bootstrap, require
from retest import ROOT,TRIALS
from study import write_csv


def exact_discordant(gains,losses):
    """Two-sided binomial test on paired first-result win flips, conditional on the flip count."""
    n=gains+losses
    if not n:
        return None
    return min(1.0,2*sum(math.comb(n,i) for i in range(min(gains,losses)+1))/(2**n))


def leverage(num,weights):
    """Map-level change in a ratio of totals with a one-map deletion check."""
    require(len(num)==len(weights) and all(v>=0 for v in weights),"invalid paired sample")
    n=len(weights)
    a,b=math.fsum(num),math.fsum(weights)
    require(b>0 and n>1,"insufficient pairs")
    delta=a/b
    loo=[(a-s)/(b-w) for s,w in zip(num,weights) if b-w>1e-10]
    changes=sum(abs(v)>1e-10 for v in num)
    se=math.sqrt(n/(n-1)*math.fsum((s-w*delta)**2 for s,w in zip(num,weights)))/b
    out=dict(games=n,informative=sum(w>1e-10 for w in weights),changed_contrast=changes,
             delta=delta,leave_one_out_min=min(loo,default=None),leave_one_out_max=max(loo,default=None),
             paired_se=se if se>1e-10 else None)
    # The pilot cannot reliably predict the variance of very rare disagreements.
    # Leave that projection blank rather than assigning a zero-width interval.
    stable=changes>=5 and se>1e-10
    for m in (96,384,1536):
        out[f"half_width_{m}"]=NormalDist().inv_cdf(.975)*se*math.sqrt(n/m) if stable else None
    return out


def splits(name,rows):
    """Descriptive post hoc slices of the same pairs. Never count these as replications."""
    masks=("none","diplomatic","diplomatic+religious")
    ordered=sorted(rows,key=lambda r:int(r["seed"]))
    n=len(ordered)
    require(n%6==0 and n>0 and len({r["seed"] for r in rows})==n,"incomplete seed split")
    groups=[("seed half","first",ordered[:n//2]),("seed half","last",ordered[n//2:])]
    for mask in masks:
        group=[r for r in ordered if r["mask"]==mask]
        require(len(group)==n//3,"unbalanced victory masks")
        groups.append(("disabled victories",mask,group))
    for axis,label,part in groups:
        weights=[float(r["weight"]) for r in part]
        w=math.fsum(weights)
        changes=[float(r["candidate_win_contrast"])-float(r["control_win_contrast"]) for r in part]
        require(all(z>=0 and (z or abs(c)<1e-10) for z,c in zip(weights,changes)),"all-on or all-off change")
        yield dict(trial=name,split=axis,group=label,games=len(part),mixed=sum(z>0 for z in weights),
                   first_seed=part[0]["seed"],last_seed=part[-1]["seed"],total_weight=w,
                   positive=sum(c>1e-10 for c in changes),negative=sum(c< -1e-10 for c in changes),
                   change_pp=100*math.fsum(changes)/w if w else None)


def arm_intervals(rows,weights,metric):
    """Resample whole maps, estimating the gap within each build separately."""
    out={}
    for arm,label in (("control","before"),("candidate","after")):
        numerator=[100*float(r[arm+"_win_contrast"]) for r in rows]
        result=bootstrap([0]*len(rows),numerator,weights)
        require(math.isclose(result["delta"],metric[arm],abs_tol=1e-9),"within-build contrast mismatch")
        out[label+"_low95"]=result["low95"]
        out[label+"_high95"]=result["high95"]
    return out


def seat_result(rows,state):
    """Wins per assigned seat, preserving all chairs from a sampled game together."""
    require(state in ("on","off"),"unexpected state")
    seats=[int(r["enabled"]) if state=="on" else 6-int(r["enabled"]) for r in rows]
    old,new=([int(r[f"{arm}_wins_{state}"]) for r in rows] for arm in ("control","candidate"))
    require(all(0<=n<=6 and 0<=a<=min(1,n) and 0<=b<=min(1,n)
                for n,a,b in zip(seats,old,new)) and sum(seats)>0,"invalid seat count")
    result=bootstrap(old,new,seats,lambda p:100*p)
    return dict(seats=sum(seats),wins_before=sum(old),wins_after=sum(new),
                before_pct=result["control"],after_pct=result["candidate"],
                delta_pp=result["delta"],low95=result["low95"],high95=result["high95"])


def seat_changes(folder,available=False):
    entries=[]
    for name,t in TRIALS.items():
        path=folder/name/"screen.csv"
        if not t.screen or (available and not path.exists()):
            continue
        with path.open() as f:
            rows=list(csv.DictReader(f))
        require(len(rows)==t.screen[1],"incomplete comparison")
        sample=json.loads(path.with_suffix(".json").read_text())["sample"]
        for state in ("on","off"):
            stats=seat_result(rows,state)
            require(stats["seats"]==sample["seats_"+state] and
                    stats["wins_before"]==sample["control_wins_"+state] and
                    stats["wins_after"]==sample["candidate_wins_"+state],
                    "different assignment counts")
            entries.append(dict(trial=name,state=state,maps=len(rows),**stats))
    return entries


def partitions(folder,available=False):
    entries=[]
    for name,t in TRIALS.items():
        path=folder/name/"screen.csv"
        if not t.screen or (available and not path.exists()):
            continue
        with path.open() as f:
            rows=list(csv.DictReader(f))
        start,n=t.screen
        require([int(r["seed"]) for r in rows]==list(range(start,start+n)),"seed split drift")
        parts=list(splits(name,rows))
        delta=json.loads(path.with_suffix(".json").read_text())["metrics"]["win_pp"]["delta"]
        for subset in [parts[:2],parts[2:]]:
            total=math.fsum(r["total_weight"] for r in subset)
            recovered=math.fsum(r["total_weight"]*(r["change_pp"] or 0) for r in subset)/total
            require(math.isclose(recovered,delta,abs_tol=1e-9),"slice reconstruction failed")
        entries.extend(parts)
    return entries


def table(folder,available=False):
    entries=[]
    for name,t in TRIALS.items():
        for mode in ["screen","race"]:
            if not t.batch(mode):
                continue
            path=folder/name/(mode+".csv")
            if available and not path.exists():
                continue
            ref=json.loads(path.with_suffix(".json").read_text())
            with path.open() as f:
                rows=list(csv.DictReader(f))
            require(len(rows)==ref["games"]==t.batch(mode)[1],"partial pilot")
            if mode=="race":
                diffs=[int(r["candidate_win"])-int(r["control_win"]) for r in rows]
                p=exact_discordant(diffs.count(1),diffs.count(-1))
                weights=[1.]*len(rows)
                nums=[100*v for v in diffs]
                wins=ref["metrics"]["win"]["delta"]*100
                extra=dict(gained_wins=diffs.count(1),lost_wins=diffs.count(-1),sign_p=p)
            else:
                weights=[float(r["weight"]) for r in rows]
                nums=[100*(float(r["candidate_win_contrast"])-float(r["control_win_contrast"])) for r in rows]
                wins=ref["metrics"]["win_pp"]["delta"]
                extra=dict(gained_wins=None,lost_wins=None,sign_p=None)
            v=leverage(nums,weights)
            require(math.isclose(wins,v["delta"],abs_tol=1e-9),"different win estimates")
            m=ref["metrics"]["win" if mode=="race" else "win_pp"]
            extra.update(arm_intervals(rows,weights,m) if mode=="screen" else
                         dict(before_low95=None,before_high95=None,after_low95=None,after_high95=None))
            scale=100 if mode=="race" else 1
            entries.append(dict(trial=name,mode=mode,pr=t.pr,gene=t.gene,first_seed=ref["first_seed"],
                                last_seed=ref["last_seed"],changed_games=ref["changed"],
                                before_pp=m["control"]*scale,after_pp=m["candidate"]*scale,
                                low95=m["low95"]*scale,high95=m["high95"]*scale,**v,**extra,
                                control=t.control,candidate=t.candidate,
                                plan=f"python3 retest.py {name} {mode}"))
    return entries


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--available",action="store_true",help="show only complete trials during collection")
    args=parser.parse_args()
    out=table(ROOT/"experiments",args.available)
    write_csv(ROOT/"data"/"precision.csv",out)
    write_csv(ROOT/"data"/"splits.csv",partitions(ROOT/"experiments",args.available))
    write_csv(ROOT/"data"/"seat-changes.csv",seat_changes(ROOT/"experiments",args.available))
    for r in out:
        print(r["trial"],r["mode"],"delta pp",round(r["delta"],2),"influenced on",
              r["changed_contrast"],"of",r["games"])
