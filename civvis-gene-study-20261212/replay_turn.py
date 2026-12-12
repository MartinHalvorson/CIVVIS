#!/usr/bin/env python3
"""Verify an archived decision from a private game prefix in a temporary mirror."""
import argparse
import hashlib
import json
import re
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace

from compare import require
from reproduce import replay
from retest import LOCAL_BUILDS, ROOT, TRIALS, HOUSING_UPDATE

EXPERIMENTS=ROOT/"experiments"


def binary(revision):
    target=LOCAL_BUILDS/revision/"civvis_orders"
    require(target.is_file() and not target.is_symlink() and
            target.resolve().is_relative_to(LOCAL_BUILDS.resolve()),"missing local decision program")
    recorded=json.loads((ROOT/"data"/"builds.json").read_text())[revision]["civvis_orders"]
    require(hashlib.sha256(target.read_bytes()).hexdigest()==recorded,"different decision program")
    return target


def check_events(designated,arms):
    """Each comparison, including disabled controls, must start from the same events."""
    require(bool(designated) and len(arms)>=2 and all(a.keys()==designated.keys() for a in arms),
            "different game or turn")
    for tag,turn in designated:
        require(re.fullmatch(r"civvis-t\d+-\d+T\d+Z",tag),"invalid game identifier")
        rows=[a[tag,turn] for a in arms]
        require(all(re.fullmatch("[0-9a-f]{64}",row[field]) for row in rows
                    for field in ("sha256","orders")),"invalid event or order digest")
        require(len({row["sha256"] for row in rows})==1,"different game events")


def cases(trial,off=False):
    """Pair by game, turn, event digest and decision target. The updated housing build is separate."""
    folder=EXPERIMENTS/trial
    selection=json.loads((folder/(trial+"-replay.json")).read_text())
    designated={(tag,int(turn)):target for tag,turns in selection.items() for turn,target in turns.items()}
    builds=json.loads((ROOT/"data"/"builds.json").read_text())
    revisions={"control":TRIALS[trial].control,"candidate":TRIALS[trial].candidate}
    if trial=="housing":
        revisions["update"]=HOUSING_UPDATE.candidate
    indexed={}
    for arm,revision in revisions.items():
        suffix="-off" if off else ""
        path=(EXPERIMENTS/"housing-followup" if arm=="update" else folder)
        name="candidate" if arm=="update" else arm
        rows=(path/f"{trial}-{name}{suffix}-orders.jsonl").read_text().splitlines()
        index={(row["tag"],row["turn"]):row for row in map(json.loads,rows)}
        require(len(index)==len(rows) and index.keys()==designated.keys(),"missing or repeated decision")
        for key,row in index.items():
            require(row["off"]==off and row["frame"]==0 and row["expected"]==designated[key] and
                    row["binary"]==builds[revision]["civvis_orders"],"decision metadata changed")
        indexed[arm]=index
    compare=list(indexed.values())
    if off:
        compare.append(cases(trial)[1]["control"])
    check_events(designated,compare)
    return revisions,indexed


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("trial",choices=sorted(replay.rules))
    p.add_argument("--corpus",type=Path,default=Path.home()/"civvis-civ6-runs"/"control")
    p.add_argument("--off",action="store_true",help="verify the disabled decision for the same turn")
    p.add_argument("--game",help="recorded game identifier, paired with --turn")
    p.add_argument("--turn",type=int)
    p.add_argument("--list",action="store_true",help="list turns where the proposed orders differ")
    p.add_argument("--run",action="store_true",help="read the local event history and verify every recorded arm")
    args=p.parse_args()
    if (args.game is None)!=(args.turn is None):p.error("supply both --game and --turn")
    revisions,on=cases(args.trial)
    changed=sorted(k for k in on["control"] if len({rows[k]["orders"] for rows in on.values()})>1)
    if args.list:
        for tag,turn in changed:print("--game",tag,"--turn",turn)
        return
    if not args.game and not changed:p.error("select a recorded game and turn")
    key=(args.game,args.turn) if args.game else changed[0]
    if key not in on["control"]:p.error("turn is outside this archive")
    rows=cases(args.trial,True)[1] if args.off else on
    tag,turn=key
    print(args.trial,tag,turn,"disabled" if args.off else "enabled")
    for arm,rev in revisions.items():
        print(arm,rev[:10],rows[arm][key]["orders"])
    if not args.run:return
    # No control directory, live process or deployed files are written.
    with TemporaryDirectory() as work:
        scratch=Path(work)
        selection=scratch/"selection.json"
        selection.write_text(json.dumps({tag:{str(turn):rows["control"][key]["expected"]}}))
        for arm,rev in revisions.items():
            replay.run(SimpleNamespace(trial=args.trial,label=arm,binary=binary(rev),corpus=args.corpus.resolve(),
                                       selection=selection,off=args.off,scratch=scratch))
            result=json.loads((scratch/f"{args.trial}-{arm}-orders.jsonl").read_text())
            require(result==rows[arm][key],f"{arm} event prefix or decision differs")
            print(arm,"verified")


if __name__=="__main__":
    main()
