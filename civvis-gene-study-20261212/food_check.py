"""Audit the outcome-selected housing replay separately from the original experiment."""
import csv
import gzip
import hashlib
from itertools import zip_longest
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from compare import compare_screen, read_screen, require
from compare_orders import read
from retest import HOUSING_UPDATE, ROOT, TRIALS, verify_replay

PILOT=ROOT/"experiments"/"housing"
FOLLOWUP=ROOT/"experiments"/"housing-followup"
SCREEN=TRIALS["housing"]
ARMS={"control":SCREEN.control,"pilot":SCREEN.candidate,"candidate":HOUSING_UPDATE.candidate}
START,N=HOUSING_UPDATE.screen
SELECTED=812145004


def journals():
    """Only the four topics captured by the original tournament executable are visible."""
    lines={}
    for arm in ARMS:
        with gzip.open(FOLLOWUP/f"journal-{arm}.txt.gz","rt",encoding="utf-8") as f:
            rows=f.read().splitlines()
        require(rows and all(re.match(r"^t[0-9]+ p[0-9]+ (Strategy|Diplomacy|Military|Research) ",x)
                             for x in rows),"unexpected journal format")
        lines[arm]=rows
    diffs={}
    for left,right in (("control","pilot"),("control","candidate"),("pilot","candidate")):
        different=next(((i,a,b) for i,(a,b) in enumerate(zip_longest(lines[left],lines[right]),1) if a!=b),None)
        diffs[f"{left}_vs_{right}"]=None if not different else {
            "line":different[0],left:different[1],right:different[2]}
    return dict(seed=SELECTED,lines={k:len(v) for k,v in lines.items()},first_difference=diffs)


def city_audit():
    """A private driver exposes Cities and Economy, skipping the first four games."""
    from city_trace import validate
    from compare import lines
    folder=FOLLOWUP/"cities"
    journals={}
    orders={}
    for arm,rev in ARMS.items():
        receipt=json.loads((folder/f"{arm}.json").read_text())
        path=folder/f"{arm}.partial.gz"
        raw=gzip.decompress((folder/f"{arm}.txt.gz").read_bytes())
        require(receipt["revision"]==rev and receipt["arm"]==arm and
                receipt["seed"]==SELECTED and receipt["game"]==4 and
                receipt["matching_seats"]==6 and hashlib.sha256(raw).hexdigest()==receipt["journal"],
                "wrong city diagnostic")
        h=next(lines(path))
        require(h["build"]["commit"]=="instrumented-"+rev and
                h["build"]["binary_sha256"]==receipt["diagnostic_program"],
                "wrong instrumented build")
        validate(path,FOLLOWUP/f"screen-{arm}.jsonl.gz")
        rows=raw.decode().splitlines()
        require(all(re.match(r"^t[0-9]+ p[0-9]+ (Strategy|Diplomacy|Military|Research|Cities|Economy) ",r)
                    for r in rows),"unexpected topic in the extended journal")
        original=gzip.decompress((FOLLOWUP/f"journal-{arm}.txt.gz").read_bytes()).decode().splitlines()
        filtered=[r for r in rows if r.split(maxsplit=3)[2] not in ("Cities","Economy")]
        require(filtered==original,"the original journal changed while recording more topics")
        journals[arm]=rows
        orders[arm]=[x for x in rows if re.match(r"^t77 p0 (Cities|Economy) Mbanza Soyo ",x)]
    differences={}
    for a,b in (("control","pilot"),("control","candidate"),("pilot","candidate")):
        differences[a+"_vs_"+b]=next(
            (i for i,(x,y) in enumerate(zip_longest(journals[a],journals[b]),1) if x!=y),None)
    require(differences["control_vs_pilot"]==5195 and
            journals["control"][5194].startswith("t77 p0 Cities Mbanza Soyo builds a Neighborhood") and
            any("starts the wonder oracle" in r for r in orders["pilot"]),"unexpected housing change")
    return dict(first_difference_line=differences,selected_city_orders=orders,
                entries={arm:len(rows) for arm,rows in journals.items()})


def screen(builds):
    seeds=range(START,START+N)
    paths={arm:FOLLOWUP/f"screen-{arm}.jsonl.gz" for arm in ARMS}
    return compare_maps(paths,seeds,builds,original_prefix=True)


def compare_maps(paths,seeds,builds,original_prefix):
    games={}
    for arm,revision in ARMS.items():
        g,h=read_screen(paths[arm],seeds)
        require(h["build"]["commit"]==revision and
                h["build"]["binary_sha256"]==builds[revision]["gene_screen"],"wrong housing build")
        if arm!="candidate" and original_prefix:
            earlier="control" if arm=="control" else "candidate"
            checked=verify_replay("screen",SELECTED,PILOT/f"screen-{earlier}.jsonl.gz",paths[arm])
            require(checked==6*N,"missing seats from the original prefix")
        games[arm]=g
    def compare(a,b):
        _,rows=compare_screen([paths[a],paths[b]],seeds,SCREEN.gene)
        return {r["seed"]:r["changed"] for r in rows}
    pilot=compare("control","pilot")
    later=compare("control","candidate")
    changed=compare("pilot","candidate")
    idx=h["genes"].index(SCREEN.gene)
    rows=[]
    for seed in seeds:
        row=dict(seed=seed,enabled=" ".join(r["civ"] for r in games["control"][seed] if r["genome"][idx]=="1"))
        for arm in ARMS:
            seats=games[arm][seed]
            winner=next((x for x in seats if x["win"]),None)
            row[arm+"_winner"]=winner["civ"] if winner else ""
            row[arm+"_enabled"]=winner["genome"][idx]=="1" if winner else None
            row[arm+"_victory"]=seats[0]["victory"]
            row[arm+"_turn"]=seats[0]["turn"]
        row.update(pilot_differs_from_control=pilot[seed],update_differs_from_control=later[seed],
                   update_differs_from_pilot=changed[seed])
        rows.append(row)
    return rows


def summarize_maps(rows):
    """Counts over one partition of reused seeds. Never pool with the pilot."""
    def tally(before,after):
        def crossed(r,left,right):
            return r[before+"_enabled"] is left and r[after+"_enabled"] is right
        label="update" if after=="candidate" else after
        return dict(changed=sum(r[f"{label}_differs_from_{before}"] for r in rows),
                    winners_changed=sum(r[before+"_winner"]!=r[after+"_winner"] for r in rows),
                    transfers_on=sum(crossed(r,False,True) for r in rows),
                    transfers_off=sum(crossed(r,True,False) for r in rows))
    return dict(games=len(rows),control_to_pilot=tally("control","pilot"),
                control_to_update=tally("control","candidate"),pilot_to_update=tally("pilot","candidate"))


def regression():
    """Check the revised rule on the original maps, against both frozen arms."""
    amount=SCREEN.screen[1]
    paths={"control":PILOT/"screen-control.jsonl.gz","pilot":PILOT/"screen-candidate.jsonl.gz",
           "candidate":FOLLOWUP/"regression.jsonl.gz"}
    builds=json.loads((ROOT/"data"/"builds.json").read_text())
    rows=compare_maps(paths,range(START,START+amount),builds,original_prefix=False)
    for arm in ARMS:
        count=verify_replay("screen",SELECTED,paths[arm],FOLLOWUP/f"screen-{arm}.jsonl.gz")
        require(count==N*6,"inconsistent replay length")
    require(rows[:N]==screen(builds),"five-map comparison changed")
    summary=dict(design="reused maps, outcome-selected revision",revisions=ARMS,
                 overlap_seats_per_build=count,first=summarize_maps(rows[:N]),
                 rest=summarize_maps(rows[N:]),all=summarize_maps(rows))
    return summary,rows


def audit():
    builds=json.loads((ROOT/"data"/"builds.json").read_text())
    require((ROOT/"reproduce"/"housing-food-sha").read_text().strip()==HOUSING_UPDATE.candidate,
            "different housing revision")
    results=screen(builds)
    journal=journals()
    with tempfile.TemporaryDirectory() as tmp:
        folder=Path(tmp)
        shutil.copyfile(PILOT/"housing-replay.json",folder/"housing-replay.json")
        delta={}
        for ending in ("","-off"):
            f="housing-candidate"+ending+"-orders.jsonl"
            a,b=read(PILOT/f),read(FOLLOWUP/f)
            require(a.keys()==b.keys() and len(a)==54,"unexpected housing frames")
            for frames,arm in ((a,"pilot"),(b,"candidate")):
                require({v["binary"] for v in frames.values()}=={builds[ARMS[arm]]["civvis_orders"]},
                        "different replay program")
            delta[ending or "on"]=sum(v["orders"]!=b[k]["orders"] for k,v in a.items())
            shutil.copyfile(FOLLOWUP/f,folder/f)
            f="housing-control"+ending+"-orders.jsonl"
            shutil.copyfile(PILOT/f,folder/f)
        require(delta["-off"]==0,"disabled follow-up changed decisions")
        subprocess.run([sys.executable,str(ROOT/"compare_orders.py"),str(folder),"housing",
                        "--out",str(folder/"native")],check=True,stdout=subprocess.DEVNULL)
        native=json.loads((folder/"native.json").read_text())
        with (folder/"native.csv").open(newline="") as f:
            choices=list(csv.DictReader(f))
    summary=dict(design="selected after observing the pilot",revisions=ARMS,
                 confirmed_seats_per_original_build=6*N,journal=journal,compared_with_control=native,
                 orders_changed_since_pilot=delta["on"],selected_map=results[-1])
    return summary,results,choices


if __name__=="__main__":
    from study import write_csv
    summary,maps,choices=audit()
    write_csv(FOLLOWUP/"maps.csv",maps)
    write_csv(FOLLOWUP/"orders.csv",choices)
    (FOLLOWUP/"summary.json").write_text(json.dumps(summary,indent=2,ensure_ascii=False)+"\n")
    print(json.dumps(summary["selected_map"]))
    print("Additional saved frames changed",summary["orders_changed_since_pilot"])
    if (FOLLOWUP/"regression.jsonl.gz").exists():
        stats,all_maps=regression()
        write_csv(FOLLOWUP/"regression.csv",all_maps)
        (FOLLOWUP/"regression.json").write_text(json.dumps(stats,indent=2)+"\n")
        print("Remaining maps",stats["rest"])
