#!/usr/bin/env python3
"""Validate the targeted same-view diagnostics. No result here is a win estimate."""
import argparse
import collections
import csv
import json
from pathlib import Path


def frame_summary(folder):
    out={}
    def parse(path):
        games={}
        turns={}
        for l in path.read_text().splitlines():
            p=l.split()
            if p[0]=="turn":
                key=tuple(map(int,p[1:4]))
                if key in turns:
                    raise ValueError(f"duplicate diagnostic key {key}")
                turns[key]=dict(t.split("=") for t in p[4:])
            elif p[0]=="result":
                seed=int(p[1])
                if seed in games:
                    raise ValueError(f"duplicate game {seed}")
                games[seed]={k:int(v) for k,v in (t.split("=") for t in p[2:])}
            else:
                raise ValueError("unrecognized diagnostic line")
        if set(games)!=set(range(7361000,7361004)):
            raise ValueError("incomplete diagnostic")
        if any(len([t for t in turns if t[0]==s])!=r["volleys"] or
               len([t for t in turns if t[0]==s and turns[t]["only"]=="true"])!=r["only"]
               for s,r in games.items()):
            raise ValueError("per-turn and total counts disagree")
        return {k:sum(g[k] for g in games.values()) for k in games[7361000]}

    if (folder/"audit-control-off.txt").read_bytes()!=(folder/"audit-candidate-off.txt").read_bytes():
        raise ValueError("off-arm observations changed")
    for name in ("control","candidate","control-off","candidate-off"):
        out[name]=parse(folder/f"audit-{name}.txt")
    return out


def builder_records(path):
    data=collections.defaultdict(dict)
    with path.open() as f:
        for row in csv.DictReader(f):
            key=tuple(int(row[k]) for k in ("seed","turn","seat","unit","standing","charges"))
            state=row["civilian"]+row["work"]
            if state in data[key]:
                raise ValueError(f"duplicate observation {key}")
            data[key][state]=tuple(int(row[k]) for k in ("steps","jobs","terminal"))
    if {k[0] for k in data}!=set(range(7361100,7361104)):
        raise ValueError("wrong Builder seeds")
    for key,item in data.items():
        if set(item)!={"00","01","10","11"}:
            raise ValueError(f"missing Builder arm at {key}")
    return data


def builder_summary(rows):
    summary={}
    for key in ("00","01","10","11"):
        steps,jobs,terminal=zip(*(r[key] for r in rows.values()))
        summary[key]=dict(observations=len(rows),moves_issued=sum(steps),work_orders=sum(jobs),
                          no_move_or_work=sum(not (s or j) for s,j in zip(steps,jobs)),
                          gone_after_plan=sum(terminal),
                          different_from_deployed=sum(a["01"]!=a[key] for a in rows.values()),
                          lost_immediate_last_work=sum(k[-1]==1 and r["01"][0]==0 and r["01"][1]>0
                              and r["01"][2]==1 and r[key][1]==0 for k,r in rows.items()))
    return summary


def compare_builders(old,new):
    if old.keys()!=new.keys():
        raise ValueError("underlying deployed game observations changed")
    if any(r["01"]!=new[k]["01"] for k,r in old.items()):
        raise ValueError("deployed Builder decisions changed")
    changes={}
    for arm in ("00","01","10","11"):
        diff=[k for k,r in old.items() if r[arm]!=new[k][arm]]
        spend={k for k in diff if k[-1]==1 and not old[k][arm][1] and new[k][arm]==(0,1,1)}
        absent={k for k,r in old.items() if k[-1]==1 and r["01"]==(0,1,1) and not r[arm][1]}
        last_frames={k[:3] for k in diff if k[-1]==1 and new[k][arm][-1]}
        changes[arm]=dict(changed=len(diff),changed_frames=len({k[:3] for k in diff}),
            new_immediate_spend=len(spend),recovered=len(absent & spend),
            maps_recovered=len({k[0] for k in spend & absent}),
            map_seats_recovered=len({(k[0],k[2]) for k in spend & absent}),
            different_last_charge=sum(k[-1]==1 for k in diff),
            other_builders_without_terminal_change=sum(
                k[-1]!=1 and k[:3] not in last_frames for k in diff))
    return dict(control=builder_summary(old),candidate=builder_summary(new),changes=changes)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind",choices=["frames","builders"])
    parser.add_argument("folder",type=Path)
    args=parser.parse_args()
    if args.kind=="frames":
        result=frame_summary(args.folder)
    else:
        orig=builder_records(args.folder/"builder-orders.csv")
        after=args.folder/"builder-candidate.csv"
        result=(compare_builders(orig,builder_records(after)) if after.exists() else builder_summary(orig))
    (args.folder/"diagnostic.json").write_text(json.dumps(result,indent=2)+"\n")
    print(json.dumps(result))
