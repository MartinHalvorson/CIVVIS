#!/usr/bin/env python3
"""Recover visible Spaceport opportunities from the original Deity Science losses."""
import argparse
import csv
import gzip
import io
import json
from pathlib import Path
import subprocess

from compare import require
from ledger import ROOT,read_object

PORT="DISTRICT_SPACEPORT"


def matched():
    folder=ROOT/"data"
    with (folder/"settings.csv").open() as f:
        masks={r["tag"]:r for r in csv.DictReader(f)}
    with (folder/"deity.csv").open() as f:
        games=[r for r in csv.DictReader(f) if r["lane"]=="science" and r["diplo"]=="0"
               and masks[r["tag"]]["religious"]=="0"]
    require(len(games)==51 and sum(int(g["win"]) for g in games)==1,"different live field")
    return games


def losses():
    return [g for g in matched() if g["victory"]=="technology" and g["win"]=="0"]


def city(c):
    price=next((i for i in c.get("buildable") or [] if i.get("t")==PORT),None)
    districts=[d for d in c.get("districts") or [] if d.get("type")==PORT]
    status=("complete" if any(d.get("complete") for d in districts) else
            "placed" if districts else "none")
    out=dict(id=c["id"],site=status,head=c.get("producing"),production=c.get("production"),
             turns=c.get("production_turns"),menu=c.get("buildable") is not None)
    if price:
        out.update(quote=price.get("p"),cost=price.get("c"),work=price.get("pr"),
                   plots=len(price.get("s") or []))
    if c.get("producing")==PORT:
        out.update(own_cost=c.get("production_cost"),own_work=c.get("production_progress"))
    return out


def observed(game,raw):
    seen=set()
    boards=[]
    rocket=int(game["rocketry"]) if game["rocketry"] else None
    with gzip.GzipFile(fileobj=io.BytesIO(raw)) as lines:
        for line in lines:
            if b'"state"' not in line or b'"cities"' not in line:
                continue
            e=json.loads(line)
            turn=e.get("turn")
            if e.get("kind")!="state" or type(turn)!=int or turn in seen or not e.get("cities"):
                continue
            if turn<(rocket or 100) or turn>int(game["turns"]):
                continue
            seen.add(turn)
            cities=[city(c) for c in e["cities"]]
            boards.append(dict(turn=turn,cities=cities))
            if any(c["site"]=="complete" for c in cities):
                break
    return dict(tag=game["tag"],boards=boards)


def run(repo,out):
    group=losses()
    require(len(group)==42,"unexpected cohort")
    with subprocess.Popen(["git","-C",str(repo),"cat-file","--batch"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as batch, gzip.open(out,"xt") as f:
        for g in group:
            raw=read_object(batch,"runs/"+g["tag"]+"/events.jsonl.gz")
            frames=observed(g,raw)
            print(json.dumps(frames,separators=(",",":")),file=f)
            print(g["tag"],len(frames["boards"]),flush=True)
        batch.stdin.close()
        require(batch.wait()==0,"ledger lookup failed")


if __name__=="__main__":
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument("--repo",type=Path,required=True)
    args.add_argument("--out",type=Path,default=ROOT/"data"/"spaceport-frames.jsonl.gz")
    cli=args.parse_args()
    run(cli.repo,cli.out)
