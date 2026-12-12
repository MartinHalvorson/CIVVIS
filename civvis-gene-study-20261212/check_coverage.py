#!/usr/bin/env python3
"""Verify that every previously uncovered eligible tag received both states."""
from pathlib import Path
import argparse
import csv
import gzip
import json
import math
from compare import read_screen, require
from study import write_csv


def settings(publication):
    if publication:
        return ("46c920a8c954daa9b2a6a6548bce4f0c357c2b01",range(812200000,812200012),
                4,"now_deployed","now_forced")
    return ("342f7659d859f774d910b0930709efd7103586d5",range(812170000,812170048),
            19,"deployment_list","live_force_list")


def check(path, registry, publication=False):
    commit,seeds,count,deployed,forced=settings(publication)
    games,h=read_screen(path,seeds)
    require(h["build"]["commit"]==commit, "off-revision trial")
    with registry.open() as f:
        rows={r["gene"]:r for r in csv.DictReader(f) if int(r["screenable"])}
    require(set(rows)==set(h["genes"]), "registry mismatch")
    missing=({k for k,row in rows.items() if row["new"]=="1"} if publication else
             {k for k,row in rows.items() if row["reports"]=="0"})
    require(len(missing)==count and sorted(missing)==sorted(h["screened"]), "wrong tag set")
    for i,tag in enumerate(h["genes"]):
        expected=0.5 if tag in missing else int(rows[tag][deployed])
        require(h["prior"][i]==expected, f"wrong prior for {tag}")
    result=[]
    for gene in h["screened"]:
        i=h["genes"].index(gene)
        n=[sum(int(r["genome"][i]) for r in game) for game in games.values()]
        require(0<sum(n)<6*len(n),f"missing one arm for {gene}")
        result.append(dict(gene=gene,seats_on=sum(n),seats_off=6*len(n)-sum(n),
                           games_with_both_states=sum(0<x<6 for x in n),
                           live_force_list=int(rows[gene][forced])))
    return result


def estimates(folder,registry,builds,publication=False):
    raw=folder/"screen.jsonl.gz"
    sample=check(raw,registry,publication)
    _,seeds,count,_,_=settings(publication)
    games,h=read_screen(raw,seeds)
    require(h["build"]["binary_sha256"]==builds[h["build"]["commit"]]["gene_screen"],
            "unexpected binary for extra draws")
    with gzip.open(folder/"screen-fit.json.gz","rt") as f:
        fit=json.load(f)
    by_tag={g["tag"]:g for g in fit["genes"]}
    require(len(by_tag)==len(fit["genes"])==count and fit["games"]==len(seeds) and
            fit["seats"]==6*len(seeds) and set(by_tag)==set(h["screened"]) and
            not fit["batch"]["partial"] and fit["batch"]["seed_window_played"]==[seeds[0],seeds[-1]],
            "incomplete extra-gene analyzer output")
    results=[]
    for item in sample:
        name=item["gene"]
        index=h["genes"].index(name)
        g=by_tag[name]
        wins={}
        for arm,bit in (("on","1"),("off","0")):
            rows=[p for game in games.values() for p in game if p["genome"][index]==bit]
            wins["wins_"+arm]=total=sum(p["win"] for p in rows)
            require(g["n_"+arm]==len(rows)==item["seats_"+arm] and
                    math.isclose(total/len(rows),g["win_"+arm],abs_tol=1e-10),
                    "analyzer arm mismatch for "+name)
        delta=100*(g["win_on"]-g["win_off"])
        require(math.isclose(delta,g["win_delta_pp"],abs_tol=1e-10),"wrong margin for "+name)
        results.append(dict(**item,**wins,raw_pp=delta,raw_se_pp=g["win_se_pp"],
                            adjusted_pp=g.get("adjusted_pp"),adjusted_se_pp=g.get("adjusted_se_pp"),
                            cpu_pct=g.get("compute_cost_pct"),cpu_se_pct=g.get("compute_cost_se_pct")))
    return results


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("rows",type=Path)
    p.add_argument("--registry",type=Path,default=Path(__file__).with_name("data")/"registry.csv")
    p.add_argument("--out",type=Path,required=True)
    args=p.parse_args()
    result=check(args.rows,args.registry)
    args.out.parent.mkdir(exist_ok=True,parents=True)
    write_csv(args.out,result)
    print(len(result),"genes with both arms",min(x[k] for x in result for k in ("seats_on","seats_off")),
          "minimum observations per arm")
