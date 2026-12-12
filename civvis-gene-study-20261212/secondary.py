#!/usr/bin/env python3
"""Exploratory checks of historical CPU per turn and research pace on disjoint seeds."""
import csv
import json
import math
from pathlib import Path

from compare import require
from study import write_csv

ROOT=Path(__file__).resolve().parent


def statistic(m,se,log):
    if m is None or se is None or se<=0:
        return None
    if log:
        require(m>-100,"expected positive timing ratio")
        return math.log1p(m/100)*(100+m)/se
    return m/se


def number(v):
    return float(v) if v else None


def evidence(directory):
    def rows(name):
        with (directory/name).open() as f:
            return {r["gene"]:r for r in csv.DictReader(f)}
    original=rows("genes.csv")
    a,b=rows("confirmation.csv"),rows("repeat.csv")
    total=2*len(original)
    candidates=[]
    for key,kind in [("cpu_pct","cpu"),("science_pace","techs")]:
        for gene,row in original.items():
            z=number(row[key+"_z"])
            if z is None:
                continue
            p=min(1.,math.erfc(abs(z)/math.sqrt(2))*total)
            if p>=.05:
                continue
            candidates.append(dict(gene=gene,metric=kind,original=float(row[key]),
                                   se=float(row[key+"_se"]),original_adjusted_p=p,
                                   live=int(row["listed_live"]),deployment=int(row["deployed"]),
                                   adjusted_win_pp=float(row["win_pp"]),win_flag=row["screen_flag"]))
    summary={"initial_comparisons":total,"original_signals":len(candidates)}
    for entry in candidates:
        timing=entry["metric"]=="cpu"
        direction=1 if entry["original"]>0 else -1
        tests=[]
        for source,name in [(a,"first"),(b,"second")]:
            row=source.get(entry["gene"],{})
            mean=number(row.get("next_cpu_pct" if timing else "next_techs"))
            se=number(row.get("next_cpu_se_pct" if timing else "next_techs_se"))
            z=statistic(mean,se,timing)
            p=None if z is None else min(1.,.5*math.erfc(direction*z/math.sqrt(2))*len(candidates))
            entry.update({name:mean,name+"_se":se,name+"_adjusted_p":p})
            if z is not None:
                tests.append((direction*z>0,p<.05))
        entry["measured_both"]=int(len(tests)==2)
        entry["sign_both"]=int(len(tests)==2 and all(t[0] for t in tests))
        entry["passed_both"]=int(len(tests)==2 and all(t[1] for t in tests))
    for kind in ("cpu","techs"):
        subset=[r for r in candidates if r["metric"]==kind]
        summary[kind]=dict(selected=len(subset),tested=sum(r["measured_both"] for r in subset),
                           direction=sum(r["sign_both"] for r in subset),
                           passed=sum(r["passed_both"] for r in subset),
                           passed_positive=sum(r["passed_both"] and r["original"]>0 for r in subset))
    return sorted(candidates,key=lambda r:(r["metric"],-r["original"])),summary


if __name__=="__main__":
    data=ROOT/"data"
    checks,report=evidence(data)
    write_csv(data/"secondary.csv",checks)
    (data/"secondary.json").write_text(json.dumps(report,indent=2)+"\n")
    print(report)
    for field in ("cpu","techs"):
        winners=[r for r in checks if r["metric"]==field and r["passed_both"]]
        for r in winners[:4]+winners[-4:]:
            print(field,r["gene"],*(round(r[k],3) for k in ("original","first","second","adjusted_win_pp")))
