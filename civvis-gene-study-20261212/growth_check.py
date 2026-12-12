"""Look for useful houses the timing rule could pass up in archived Science cities."""
import csv
import gzip
import json
from pathlib import Path

from compare import require
from study import write_csv

ROOT=Path(__file__).resolve().parent
DEST=ROOT/"experiments"/"housing"


def sequence(finish,grew,end):
    # The saved record stops at the first observed population increase. It
    # cannot tell us about a second or third increase in that same district.
    if not finish:
        return "no observed completion"
    if not grew:
        return "no observed increase"
    if grew<=finish:
        return "first increase by completion"
    if grew>=end:
        return "increase at game end"
    return "increase after completion"


def joined(games,choices):
    """Use an exact next-turn match. Avoid matching later starts for the same city."""
    panels={}
    for g in games:
        if g["lane"]!="science":
            continue
        for row in g["panels"]:
            if row["item"] not in ("DISTRICT_MBANZA","DISTRICT_NEIGHBORHOOD"):
                continue
            key=(g["tag"],row["cid"],row["t"]-1)
            require(key not in panels,"ambiguous start")
            panels[key]=row,g["turns"]
    seen=set()
    rows=[]
    for r in choices:
        if r["control_reproduced"]!="True":
            continue
        key=(r["tag"],int(r["city_id"]),int(r["turn"]))
        require(key not in seen,"duplicate decision")
        seen.add(key)
        require(r["candidate_claim"] in ("True","False"),"missing treatment")
        row,end=panels.get(key,({},None))
        require(not row or row["name"]==r["city"],"city name changed")
        t=row.get("t")
        built=row.get("built")
        grew=row.get("grew")
        require(all(not value or value>t for value in (built,grew)),"pre-existing district event")
        rows.append(dict(game=key[0],city_id=key[1],city=r["city"],decision_turn=key[2],
                         reservation="kept" if r["candidate_claim"]=="True" else "released",
                         alternative_order=r["candidate_order"],food_surplus=r["food_surplus"],
                         next_turn_seen=int(bool(row)),first_observed=t,built=built,grew=grew,
                         end=end,outcome=sequence(built,grew,end) if row else "unmatched",
                         turns_to_increase=grew-key[2] if grew else None))
    return rows


def audit():
    with gzip.open(ROOT/"data"/"housing.jsonl.gz","rt") as records,(DEST/"native.csv").open() as table:
        rows=joined(map(json.loads,records),csv.DictReader(table))
    outputs={}
    for claim in ("kept","released"):
        group=[r for r in rows if r["reservation"]==claim]
        matched=[r for r in group if r["next_turn_seen"]]
        after=[r for r in matched if r["outcome"]=="increase after completion"]
        outputs[claim]=dict(original=len(group),matched=len(matched),
             cities=len({(r["game"],r["city_id"]) for r in matched}),
             games=len({r["game"] for r in matched}),
             no_completion=sum(not r["built"] for r in matched),
             completed=sum(bool(r["built"]) for r in matched),
             no_increase=sum(not r["grew"] for r in matched),
             before_or_at=sum(r["outcome"]=="first increase by completion" for r in matched),
             after=len(after),within_20=sum(r["turns_to_increase"]<=20 for r in after))
    return rows,outputs


if __name__=="__main__":
    rows,out=audit()
    write_csv(DEST/"later-growth.csv",rows)
    (DEST/"later-growth.json").write_text(json.dumps(out,indent=2)+"\n")
    print(out)
