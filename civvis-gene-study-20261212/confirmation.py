#!/usr/bin/env python3
"""Check frozen historical findings on a later, disjoint publication of original-code games."""
import argparse
import csv
import json
import math
from pathlib import Path
import subprocess

from compare import require
from study import ROOT, write_csv, write_explorer

REV = "884daaa0d688d3308d147316a5ccb96894ab3374"
REPORT = "docs/gene_screens/2026-12-12-standard-continuous-52614-total-seats-20261212T003005Z-08b6.json"


def test_direction(point, error, flag, tests):
    require(error>0 and flag in ("positive","negative") and tests>0,"invalid direction or error")
    z = point/error * (1 if flag=="positive" else -1)
    p = 0.5*math.erfc(z/math.sqrt(2.))
    return dict(same_sign=int(z>0),directional_p=p,bonferroni_p=min(1.,p*tests))


def coverage(folder, table="confirmation.csv"):
    """One entry per flagged family, including singleton policies."""
    with (folder/"genes.csv").open() as f:
        previous={r["gene"]:r for r in csv.DictReader(f)}
    with (folder/table).open() as f:
        results=list(csv.DictReader(f))
    require(set(previous)<={r["gene"] for r in results},"missing coverage entries")
    groups={}
    for r in results:
        tag=r["gene"]
        group=previous.get(tag,{}).get("family") or tag
        groups.setdefault(group,[]).append(r)
    rows=[]
    for family,members in sorted(groups.items()):
        signals=[x for x in members if x["flag"]]
        if not signals:
            continue
        require(len({x["flag"] for x in signals})==1,"opposed signs within family")
        select=lambda key:[x["gene"] for x in members if int(x[key])]
        old,new=select("original_deployment"),select("revised_deployment")
        require(len(old)<=1 and len(new)<=1,"two versions in a default genome")
        rows.append(dict(family=family,flag=signals[0]["flag"],versions=len(signals),
            flagged=" ".join(x["gene"] for x in signals),
            original_default=" ".join(old),revised_default=" ".join(new),
            original_force_list=" ".join(select("live")),
            confirmed=" ".join(x["gene"] for x in signals if x["bonferroni_p"] and float(x["bonferroni_p"])<.05)))
    return rows


def calculate(d, deployment, folder, rev=REV, report=REPORT, games=8769):
    with (folder/"genes.csv").open() as f:
        previous = {r["gene"]:r for r in csv.DictReader(f)}
    with (folder/"batches.csv").open() as f:
        batches = list(csv.DictReader(f))
    with (folder/"registry.csv").open() as f:
        registry = {r["gene"]:r for r in csv.DictReader(f)}
    flags = {k:r["screen_flag"] for k,r in previous.items() if r["screen_flag"]}
    require(len(flags)==53 and len(batches)==20,"discovery selection drift")
    h = d["profile"]
    b = h["batch"]
    lo,hi = b["seed_first"],b["seed_last"]
    require(hi>=lo and all(hi<int(r["seed_first"]) or lo>int(r["seed_last"]) for r in batches),
            "overlapping seed ranges")
    require((d["games"],d["seats"],d["shape"],d["cost_clock"])==(games,games*6,"standard","cpu"),
            "unexpected report")
    expected=dict(players=6,map="continents",difficulty="prince",width=74,height=46,speed="online",
                  turns=250,all_seats=True,design="independent",city_states=9,native_competitions=True,
                  player_contract="observed-player-v1",victory_mask="cycle:none,diplomatic,diplomatic+religious",
                  target_mix="civvis,science,culture,religion,diplomatic,domination,score")
    require(not h["build"]["dirty"] and all(h[k]==v for k,v in expected.items()),"incompatible shape")
    latest = {r["tag"]:r for r in d["genes"]}
    require(len(latest)==len(d["genes"]) and all(r["n_on"]+r["n_off"]==d["seats"] for r in latest.values()),
            "invalid per-tag counts")
    def marked(k):
        return dict(gene=k,flag=flags.get(k,""),live=int(registry.get(k,{}).get("live_force_list",0)),
                    original_deployment=int(registry.get(k,{}).get("deployment_list",0)),
                    revised_deployment=int(k in deployment))
    results = []
    for k in sorted(set(registry)|set(latest)|set(deployment)):
        entry = latest.get(k,{})
        m,e = entry.get("adjusted_pp"),entry.get("adjusted_se_pp")
        pace=entry.get("science_pace") or {}
        row = dict(**marked(k), original_pp=previous.get(k,{}).get("win_pp"),
                   next_pp=m,next_se_pp=e,next_cpu_pct=entry.get("compute_cost_pct"),
                   next_cpu_se_pct=entry.get("compute_cost_se_pct"),
                   next_techs=pace.get("diff"),next_techs_se=pace.get("se"),
                   next_seats_on=entry.get("n_on"),next_seats_off=entry.get("n_off"),
                   same_sign=None,directional_p=None,bonferroni_p=None)
        if k in flags and m is not None and e is not None:
            row.update(test_direction(m,e,flags[k],len(flags)))
        results.append(row)
    def count(group):
        valid=[r for r in group if r["same_sign"] is not None]
        return dict(selected=len(group),tested=len(valid),same=sum(r["same_sign"] for r in valid),
                    directional=sum(r["directional_p"]<0.05 for r in valid),
                    corrected=sum(r["bonferroni_p"]<0.05 for r in valid))
    focus = [r for r in results if r["flag"]]
    negative = [r for r in focus if r["flag"]=="negative"]
    live = [r for r in negative if r["live"]]
    summary = dict(revision=rev,source=report,build=h["build"],games=d["games"],seats=d["seats"],
                   seed_first=lo,seed_last=hi,versions=len(latest),new=sorted(set(latest)-set(previous)),
                   mask=h["victory_mask"],counts={"all":count(focus),"negative":count(negative),
                       "positive":count([r for r in focus if r["flag"]=="positive"]),"negative_live":count(live)},
                   live_flags=live,confirmed=[r["gene"] for r in focus
                                            if r["bonferroni_p"] is not None and r["bonferroni_p"]<.05],
                   deployment_before=sum(r["original_deployment"] for r in results),
                   deployment_after=len(deployment),
                   on=[r["gene"] for r in results if r["revised_deployment"]>r["original_deployment"]],
                   off=[r["gene"] for r in results if r["revised_deployment"]<r["original_deployment"]])
    direct=[r for f in d["families"] for r in f["contrasts"]
            if r["a"]=="lane-delegates-production" and r["b"]=="lane-delegates-production-2"]
    require(len(direct)==1,"missing direct comparison")
    summary["direct"]=direct[0]
    return summary,results


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,required=True)
    p.add_argument("--data",type=Path,default=ROOT/"data")
    args=p.parse_args()
    def read(path):
        return json.loads(subprocess.check_output(["git","-C",str(args.repo),"show",REV+":"+path]))
    deployment=set(read("docs/gene_ledger.json")["rules"]["deployment_genome"])
    summary,results=calculate(read(REPORT),deployment,args.data)
    write_csv(args.data/"confirmation.csv",results)
    write_csv(args.data/"coverage.csv",coverage(args.data))
    (args.data/"confirmation.json").write_text(json.dumps(summary,indent=2,allow_nan=False)+"\n")
    if (args.data/"genes.html").exists():
        template=(ROOT/"explorer.html.in").read_text()
        marker='<script id="study-data" type="application/json">'
        data=json.loads((args.data/"genes.html").read_text().split(marker,1)[1].split("</script>",1)[0])
        data["confirmation"]={r["gene"]:[r[k] for k in
            ("next_pp","next_se_pp","next_cpu_pct","revised_deployment","bonferroni_p")] for r in results}
        data["latest"]=summary
        write_explorer(args.data,template,data)
    print(summary["counts"],summary["direct"])
    for r in summary["live_flags"]:
        print(r["gene"],round(r["next_pp"],3),round(r["next_se_pp"],3),round(r["bonferroni_p"],4))


if __name__=="__main__":
    main()
