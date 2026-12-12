#!/usr/bin/env python3
"""Recompute the play-by-play motivation from the 200 archived Deity games."""
from collections import Counter
import csv
import json
from pathlib import Path
from compare import lines,require

ROOT=Path(__file__).resolve().parent/"data"


def calculate(folder=ROOT):
    with (folder/"deity.csv").open() as f:
        ledger={r["tag"]:r["lane"] for r in csv.DictReader(f)}

    def science(stem):
        games=list(lines(folder/(stem+".jsonl.gz")))
        require(len(games)==len(ledger)==200 and {g["tag"]:g["lane"] for g in games}==ledger,
                f"{stem} log set differs from ledger")
        return [g for g in games if g["lane"]=="science"]

    def theaters(games):
        # First observed production of a Theater in a city, regardless of
        # which policy produced it. The raw records cannot attribute causality.
        rows=[r for g in games for r in g["draws"]]
        subset=[r for r in rows if r["campus"] and r["trails"]]
        return dict(games=len(games),games_with_orders=sum(bool(g["draws"]) for g in games),
                    observed_cities=len(rows),campus_and_trailing=len(subset),
                    also_behind_two=sum(r["behind"]>=2 for r in subset))
    logged=science("theaters")
    first=theaters(logged)
    both=theaters([g for g in logged if {"culture-defense-theater","culture-defense-theater-2"}<=set(g["flags"])])

    # The first frame seen for a district is sometimes already paid. Count
    # each observed (game,city,type,number already built) once, including those.
    games=science("housing")
    rows=[(g,r) for g in games for r in g["panels"] if r["item"] in
          ("DISTRICT_NEIGHBORHOOD","DISTRICT_MBANZA")]
    ids={(g["tag"],r["cid"],r["item"],r["held"].count(r["item"])) for g,r in rows}
    require(len(ids)==len(rows),"duplicate Neighborhood observations")
    poor=[r for _,r in rows if r["surplus"]<=0]
    built=[r for _,r in rows if r["built"]]
    housing=dict(observations=len(rows),games=len({g["tag"] for g,r in rows}),
                 previous_research_lab=sum(r["prev"]=="BUILDING_RESEARCH_LAB" for _,r in rows),
                 no_observed_growth=sum(not r["grew"] for _,r in rows),nonpositive_surplus=len(poor),
                 nonpositive_without_growth=sum(not r["grew"] for r in poor),
                 observed_completions=len(built),completed_without_observed_growth=sum(not r["grew"] for r in built))

    expansion=[]
    games=science("expansion")
    for low,high in ((25,49),(50,79),(80,99)):
        rows=[(g,r) for g in games for r in g["xs"] if low<=r["t"]<=high and r["n"]<8]
        require(len(rows)==len({(g["tag"],r["t"]) for g,r in rows}),"repeated turn")
        idle=[(g,r) for g,r in rows if not (r["war"] or r["settlers"] or r["training"])
              and r["q"] and r["q"]<=7]
        expansion.append(dict(first_turn=low,last_turn=high,observations=len(rows),
            with_settler_or_training=sum(bool(r["settlers"] or r["training"]) for g,r in rows),
            at_war=sum(bool(r["war"]) for g,r in rows),
            peaceful_with_quick_option=len(idle),games=len({g["tag"] for g,r in idle}),
            no_builder=sum(r["building"]==0 for g,r in idle),
            previous_investment_over_quarter=sum(r["highest"]>0.25 for g,r in idle),
            fastest_queue=dict(Counter(r["instead"] or "idle" for g,r in idle).most_common())))
    return dict(theater=first,both_versions_listed=both,housing=housing,expansion=expansion)


if __name__=="__main__":
    result=calculate()
    (ROOT/"weaknesses.json").write_text(json.dumps(result,indent=2)+"\n")
    print(json.dumps({k:v for k,v in result.items() if k!="expansion"}))
