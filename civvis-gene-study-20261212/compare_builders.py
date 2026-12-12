#!/usr/bin/env python3
"""Check identical prefixes and count immediate Builder jobs, separately from movement."""
import argparse
import collections
import csv
import json
from pathlib import Path
from compare_orders import read
from compare import require


def check(folder):
    trials={arm:read(folder/f"charge-{arm}-orders.jsonl") for arm in
            ("control","candidate","control-off","candidate-off")}
    selection=json.loads((folder/"charge-replay.json").read_text())
    keys={(tag,int(t),0) for tag,turns in selection.items() for t in turns}
    for arm,values in trials.items():
        require(values.keys()==keys,f"missing replay frames in {arm}")
        require(all(v["off"]==arm.endswith("-off") for v in values.values()), f"mislabeled arm {arm}")
        require(len({v["binary"] for v in values.values()})==1,f"mixed builds in {arm}")
    records=[]
    rows=[]
    for key in sorted(keys):
        old,new,lo,ro=[v[key] for v in trials.values()]
        ids=selection[key[0]][str(key[1])]
        require(len({v["sha256"] for v in (old,new,lo,ro)})==1,"different event prefixes")
        require(lo["binary"]==old["binary"] and ro["binary"]==new["binary"] and
                lo["binary"]!=ro["binary"], "invalid replay binary pairing")
        require(lo["orders"]==ro["orders"],f"negative control changed at {key}")
        before,after=[{b["id"]:b for b in v["builders"]} for v in (old,new)]
        require(sorted(before)==sorted(after)==sorted(ids), "Builder identity changed")
        new_log=sum("with its last charge" in s for s in new["actual"])
        old_retreat=any("Barbarian capture reach" in s for s in old["actual"])
        recorded=0
        for uid in ids:
            a,b=before[uid],after[uid]
            require(a["moves"]>0 and a["charges"]==1 and all(a[k]==b[k] for k in ("x","y","moves","charges")),
                    "wrong selection or mismatched unit state")
            prior,current=[tuple((o["verb"] or "unspecified") for o in v["orders"]) for v in (a,b)]
            spend=(len(current)==1 and current[0].startswith("IMPROVE:") and
                   all(not o.startswith("IMPROVE:") for o in prior))
            recorded+=spend
            rows.append(dict(tag=key[0],turn=key[1],frame=key[2],unit=uid,x=a["x"],y=a["y"],
                             charges=a["charges"],control_verbs=" ".join(prior),candidate_verbs=" ".join(current),
                             order_changed=a["orders"]!=b["orders"],new_immediate_improvement=spend,
                             control_retreat_logged_in_frame=old_retreat,finishes_logged_in_frame=new_log,
                             prefix_sha256=old["sha256"]))
        records.append(dict(tag=key[0],turn=key[1],prior_retreat=old_retreat,recorded=recorded,
                            new_log=new_log,changed=old["orders"]!=new["orders"]))
    total=lambda k:sum(x[k] for x in records)
    out=dict(games=len(selection),frames=len(keys),identical_off=len(keys),
             control_retreat_frames=total("prior_retreat"),builder_opportunities=len(rows),
             changed_order_frames=total("changed"),last_charge_log_entries=total("new_log"),
             new_immediate_improvements=total("recorded"),
             improvements=dict(collections.Counter(x["candidate_verbs"] for x in rows
                                                    if x["new_immediate_improvement"])))
    return out,rows


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder",type=Path)
    a=p.parse_args()
    report,rows=check(a.folder)
    (a.folder/"native.json").write_text(json.dumps(report,indent=2)+"\n")
    with (a.folder/"native.csv").open("w",newline="") as f:
        w=csv.DictWriter(f,fieldnames=rows[0].keys())
        w.writeheader()
        w.writerows(rows)
    print(json.dumps(report))
