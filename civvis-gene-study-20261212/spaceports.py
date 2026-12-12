#!/usr/bin/env python3
"""Where the Science seat stood at the first result, before any simulator continuation."""
import argparse
import collections
import json
from pathlib import Path
from statistics import median

from compare import lines,require
from ledger import ROOT
from port_frames import losses,matched,PORT
from retest import TRIALS
from study import write_csv

DATA=ROOT/"data"
EXP=ROOT/"experiments"
PROJECTS=("launch_earth_satellite","launch_moon_landing","launch_mars_colony","exoplanet_expedition")


def rolled(group,records):
    require(records and len({r["id"] for r in records})==len(records),"duplicate race")
    lost=[r for r in records if r["rival_science"]]
    result=[]
    for subset,rows in (("all",records),("rival_science",lost)):
        if not rows:
            continue
        result.append(dict(group=group,subset=subset,games=len(rows),
                           median_turn=median(r["turn"] for r in rows),
                           ports=sum(r["port"] for r in rows),
                           **{f"stage{i}":sum(r["projects"]>=i for r in rows) for i in range(1,5)},
                           wins=sum(r["won"] for r in rows)))
    return result


def live_rows():
    records=[]
    for r in matched():
        require(r["launches_completed"]!="","no launch telemetry")
        won=int(r["win"])
        records.append(dict(id=r["tag"],turn=int(r["turns"]),port=int(bool(r["spaceport_turn"])),
                            projects=int(r["launches_completed"]),won=won,
                            rival_science=int(not won and r["victory"]=="technology")))
    return records


def simulated_row(game):
    first=game["first_victory"] or {}
    end=first.get("turn") or game["turn_end"]
    projects=game["our_projects"]
    require(all(k in PROJECTS for k in projects),"unknown project")
    port=game["spaceport"].get("0")
    return dict(id=game["seed"],turn=end,port=int(bool(port and port<=end)),
                projects=sum(v<=end for v in projects.values()),won=int(game["won"]),
                rival_science=int(first.get("victory")=="science" and not game["won"]))


def stages(available=False):
    results=rolled("live",live_rows())
    for name,t in TRIALS.items():
        if not t.race or (available and not (EXP/name/"race.json").exists()):
            continue
        for arm in ("control","candidate"):
            path=EXP/name/f"race-{arm}.jsonl.gz"
            sample=[simulated_row(g) for g in lines(path)]
            require(len(sample)==t.race[1],"different field")
            results.extend(rolled(name+"-"+arm,sample))
    for name,path in [("calibrated",EXP/"theater"/"race-control.jsonl.gz"),
                      ("faithful",EXP/"field"/"faithful.jsonl.gz")]:
        if available and not path.exists():
            continue
        start=TRIALS["theater"].race[0]
        sample=[simulated_row(g) for g in lines(path) if start<=g["seed"]<start+12]
        require(len(sample)==12,"different opponent probe")
        results.extend(rolled(name+"-subset",sample))
    return results


def describe(game,frames):
    turns=sorted(b["turn"] for b in frames)
    require(turns==[f["turn"] for f in frames] and len(turns)==len(set(turns)),
            "board order or duplication")
    rocket=int(game["rocketry"]) if game["rocketry"] else None
    port=int(game["spaceport_turn"]) if game["spaceport_turn"] else None
    end=int(game["turns"])
    first_offer=quote=quote_city=start=first_active=first_finished=initial_item=None
    observed_offer=paused=zero=0
    serial=[]
    for board in frames:
        turn=board["turn"]
        require((rocket or 100)<=turn<=end,"wrong period")
        sites=board["cities"]
        require(len({c["id"] for c in sites})==len(sites),"duplicated city")
        if any(c["site"]=="complete" for c in sites):
            first_finished=turn
            break
        offers=[c for c in sites if c.get("plots",0)>0 and c.get("quote") and c["quote"]>0]
        if offers:
            observed_offer+=1
            if first_offer is None:
                first_offer=turn
                candidate=min(offers,key=lambda c:c["quote"])
                quote=candidate["quote"]
                quote_city=candidate["id"]
                initial_item=candidate["head"]
        ongoing=[c for c in sites if c["site"]=="placed" or c["head"]==PORT or (c.get("work") or 0)>0]
        if ongoing and start is None:
            start=turn
        if any(c["head"]==PORT for c in ongoing) and first_active is None:
            first_active=turn
        others=[c for c in ongoing if c["head"] and c["head"]!=PORT]
        if others and not any(c["head"]==PORT for c in ongoing):
            paused+=1
            serial.append((turn,others[0]["head"]))
        if ongoing and all(not c["head"] for c in ongoing):
            zero+=1
    return dict(tag=game["tag"],civilization=game["civilization"],end=end,rocketry=rocket,
                turns_after_rocketry=end-rocket if rocket is not None else None,port=port,
                rocket_to_port=port-rocket if port is not None and rocket is not None else None,
                launches=int(game["launches_completed"]),boards=len(turns),
                first_board=turns[0] if turns else None,last_board=turns[-1] if turns else None,
                first_quote_turn=first_offer,first_quote=quote,first_quote_city=quote_city,
                first_quote_item=initial_item,turns_offered=observed_offer,
                first_start=start,first_active=first_active,finished_in_sample=first_finished,
                paused_boards=paused,empty_boards=zero,first_pause=serial[0][0] if serial else None,
                first_alternative=serial[0][1] if serial else None,
                invasion=game["invasion"],cities_lost=game["cities_lost"])


def queue_data(path=DATA/"spaceport-frames.jsonl.gz"):
    archived=list(lines(path))
    group=losses()
    require(len(archived)==len(group) and [r["tag"] for r in archived]==[r["tag"] for r in group],
            "different game cohort")
    rows=[describe(g,r["boards"]) for g,r in zip(group,archived)]
    completed=[r for r in rows if r["port"] is not None and r["rocketry"] is not None]
    missed=[r for r in rows if r["port"] is None and r["rocketry"] is not None]
    def info(group):
        priority=collections.Counter(r["first_alternative"] for r in group if r["first_alternative"])
        return dict(games=len(group),median_rocketry=median(r["rocketry"] for r in group),
            median_remaining=median(r["turns_after_rocketry"] for r in group),
            started=sum(r["first_start"] is not None for r in group),
            active=sum(r["first_active"] is not None for r in group),
            recorded_pause=sum(r["paused_boards"]>0 for r in group),
            first_alternatives=dict(priority),remaining_20=sum(r["turns_after_rocketry"]>=20 for r in group))
    return rows,dict(rival_science=len(rows),no_recorded_rocket=sum(r["rocketry"] is None for r in rows),
                     completed=info(completed),missed=info(missed),
                     median_build_window=median(r["rocket_to_port"] for r in completed))


if __name__=="__main__":
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument("--available",action="store_true",help="only use completed pairs")
    args=a.parse_args()
    r=stages(args.available)
    write_csv(DATA/"race-progress.csv",r)
    rows,summary=queue_data()
    write_csv(DATA/"spaceport-choices.csv",rows)
    (DATA/"spaceport-choices.json").write_text(json.dumps(summary,indent=2)+"\n")
    print(summary)
    for v in r[:4]:
        print(v)
