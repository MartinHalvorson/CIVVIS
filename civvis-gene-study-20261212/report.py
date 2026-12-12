#!/usr/bin/env python3
"""Build the two offline report views from local evidence. No server or CDN required."""
import argparse
import csv
import json
from pathlib import Path
from retest import ROOT, TRIALS, SHARED_CONTROL
from removals import CONCERNS

TITLES = {
    "frames": "Finish the turn after an opening volley",
    "theater": "Release defensive Theaters when rivals set the target",
    "theater-holdout": "Defensive Theaters on a fresh set of 96 maps",
    "housing": "Neighborhood timing, first version",
    "charge": "Finish the last job under strict civilian safety",
    "charge-risk": "Finish the last job under Barbarian safety",
    "cards": "Lend a wildcard while a creator waits for slots",
    "charge-holdout": "Strict civilian safety on 24 fresh maps",
}


def get(path):
    return json.loads(path.read_text())


def build(preview):
    data=ROOT/"data"
    trials=[]
    for name,title in TITLES.items():
        spec=TRIALS[name]
        folder=ROOT/"experiments"/name
        trial=dict(key=name,title=title,gene=spec.gene,pr=spec.pr)
        for m in ["screen","off","race","race-off"]:
            if spec.batch(m) and (name not in SHARED_CONTROL or m!="off"):
                file=folder/(m+".json")
                if preview and not file.exists():
                    continue
                result=get(file)
                trial[m]=result
        trials.append(trial)
    with (data/"genes.csv").open() as f:
        discovery={g["gene"]:g for g in csv.DictReader(f)}
    check=get(data/"confirmation.json")
    repeat=get(data/"repeat.json")
    later={g["gene"]:g for g in repeat["live_flags"]}
    third={g["gene"]:g for g in get(data/"third.json")["live_flags"]}
    for k in check["live_flags"]:
        before=discovery[k["gene"]]
        k.update(se=float(before["win_pp_se"]),lo=float(before["leave_one_out_low"]),
                 hi=float(before["leave_one_out_high"]),second=later[k["gene"]]["next_pp"],
                 second_se=later[k["gene"]]["next_se_pp"],
                 third=third[k["gene"]]["next_pp"],third_se=third[k["gene"]]["next_se_pp"])
    additions={}
    if (data/"seat-changes.csv").exists() or not preview:
        with (data/"seat-changes.csv").open() as f:
            additions["seat_changes"]={r["trial"]+"-"+r["state"]:r for r in csv.DictReader(f)}
    if (data/"splits.csv").exists() or not preview:
        with (data/"splits.csv").open() as f:
            additions["splits"]=list(csv.DictReader(f))
    if (data/"precision.csv").exists() or not preview:
        with (data/"precision.csv").open() as f:
            keep=("games","changed_contrast","leave_one_out_min","leave_one_out_max","half_width_96",
                  "half_width_384","half_width_1536","gained_wins","lost_wins","sign_p",
                  "before_low95","before_high95","after_low95","after_high95")
            additions["precision"]={r["trial"]+"-"+r["mode"]:{k:float(r[k]) if r[k] else None for k in keep}
                                    for r in csv.DictReader(f)}
    if (data/"seeds.csv").exists() or not preview:
        with (data/"seeds.csv").open() as f:
            additions["seeds"]=list(csv.DictReader(f))
    if (data/"startup.csv").exists() or not preview:
        with (data/"startup.csv").open() as f:
            additions["startup"]=[dict(gene=row["gene"],live=int(discovery[row["gene"]]["listed_live"]),
                                         **{name:int(row[name+"_treatments"]) for name in ("all","science","matched","culture")})
                                  for row in csv.DictReader(f)
                                  if discovery.get(row["gene"],{}).get("screen_flag")=="negative"
                                  and int(row["all_treatments"])]
    if (data/"integration.csv").exists() or not preview:
        with (data/"integration.csv").open() as f:
            additions["integration"]=list(csv.DictReader(f))
    if (data/"gap.csv").exists() or not preview:
        with (data/"gap.csv").open() as f:
            additions["gap"]=[{k:(v if k in ("lane","diplomatic") else float(v))
                               for k,v in r.items()} for r in csv.DictReader(f)]
    comparison=[]
    for file in [data/"field-check.csv",ROOT/"experiments"/"field"/"settings.csv"]:
        if file.exists() or not preview:
            with file.open() as f:
                comparison.extend({k:(v if k=="field" else float(v)) for k,v in r.items()}
                                  for r in csv.DictReader(f))
    additions["fields"]=comparison
    for k in ("standard","trajectories","secondary","race-progress"):
        file=data/(k+".csv")
        if file.exists() or not preview:
            with file.open() as f:
                additions[k]=[{name:(value if name in ("trial","gene","metric","arm","win_flag","group","subset")
                                     else float(value) if value else None)
                               for name,value in row.items()} for row in csv.DictReader(f)]
    removals=ROOT/"experiments"/"removals"
    if (removals/"summary.csv").exists() or not preview:
        additions["removals"]={k:get(removals/(k+".json")) for k in CONCERNS}
    for key,path in [("timing","experiments/unit/speed.json"),("team","data/team.json"),
                     ("queue","data/spaceport-choices.json"),
                     ("food","experiments/housing-followup/summary.json"),
                     ("regression","experiments/housing-followup/regression.json"),
                     ("cards","experiments/cards/diagnostic.json"),
                     ("builders","experiments/charge/diagnostic.json"),
                     ("theater","experiments/theater/native.json"),("housing","experiments/housing/native.json"),
                     ("charge","experiments/charge/native.json"),("frames","experiments/frames/diagnostic.json")]:
        file=ROOT/path
        if file.exists() or not preview:
            additions[key]=get(file)
    embedded=dict(field=get(data/"field.json"),summary=get(data/"summary.json"),
                  trials=trials,confirmation=check,additions=additions,preview=preview)
    template=(ROOT/"report.html.in").read_text()
    contents=json.dumps(embedded,separators=(",",":"),allow_nan=False).replace("<",r"\u003c")
    script=(ROOT/"report.js").read_text()
    (ROOT/"index.html").write_text(template.replace("/*LOGIC*/",script).replace("/*DATA*/",contents))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--preview",action="store_true",help="allow missing trial results during collection")
    build(p.parse_args().preview)
