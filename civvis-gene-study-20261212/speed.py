#!/usr/bin/env python3
"""Measure interleaved treatment-preserving games, one CPU observation per seed."""
import argparse
import csv
import json
from pathlib import Path

import numpy as np

from compare import bootstrap, except_fields, read_screen, require


def quantify(folder, start=812160000, count=12):
    def find(label, seed):
        f=folder/f"unit-{label}-{seed}.jsonl"
        return f if f.exists() else f.with_suffix(".jsonl.gz")
    pairs=[]
    identities={}
    counters=[]
    for seed in range(start,start+count):
        games=[]
        headers=[]
        for label in ("control","candidate"):
            batches,h=read_screen(find(label,seed),range(seed,seed+1))
            game=batches[seed]
            idx=h["genes"].index("unit-preservation")
            require(h["screened"]==["unit-preservation"] and h["prior"][idx]==0.99,
                    f"incorrect treatment in {label} at {seed}")
            require(all(p in (0,1) for i,p in enumerate(h["prior"]) if i!=idx),
                    f"additional treatments at {seed}")
            identities.setdefault(label,h["build"])
            require(identities[label]==h["build"],f"build drift at {seed}")
            headers.append(h)
            games.append(game)
            path=folder/f"unit-{label}-{seed}.counters.json"
            if path.exists():
                sample=json.loads(path.read_text())
                require((sample["seed"],sample["arm"])==(seed,label),"counter identity mismatch")
                counters.append(sample)
        ctl,cand=games
        require(except_fields(headers[0],{"build"})==except_fields(headers[1],{"build"}),
                f"different field at {seed}")
        require(identities["control"]["genes_sha256"]==identities["candidate"]["genes_sha256"],
                "treatment registry drift")
        for a,b in zip(ctl,cand):
            x,y=[except_fields(r,{"secs","cpu_secs"}) for r in (a,b)]
            require(x==y, f"non-timing output changed at {seed}, seat {a['seat']}")
        row=dict(seed=seed,first="control" if (seed-start)%2==0 else "candidate",
                 mask="+".join(ctl[0].get("victories_off") or []) or "none",
                 enabled=sum(int(s["genome"][idx]) for s in ctl),turns=ctl[0]["turn"])
        require(row["enabled"]>0,"no exposure")
        for k,g in (("control",ctl),("candidate",cand)):
            row[k+"_cpu_s"]=g[0]["cpu_secs"]
            row[k+"_wall_s"]=g[0]["secs"]
            row[k+"_cpu_per_turn"]=g[0]["cpu_secs"]/row["turns"]
        row["delta_pct"]=100*(row["candidate_cpu_per_turn"]/row["control_cpu_per_turn"]-1)
        pairs.append(row)
    require(identities["control"]["binary_sha256"]!=identities["candidate"]["binary_sha256"],
            "this comparison needs distinct binaries")
    logs=np.log1p(np.array([r["delta_pct"] for r in pairs])/100)
    relative=bootstrap(np.zeros(len(logs)),logs,transform=lambda x:100*np.expm1(x))
    percents=[r["delta_pct"] for r in pairs]
    medians=np.median(np.random.default_rng(12122026).choice(
        percents,size=(10000,len(logs))),axis=1)
    outcomes=dict(builds=identities,pairs=len(pairs),matching_seats=6*len(pairs),
                  enabled_seats=sum(r["enabled"] for r in pairs),faster=int(sum(logs<0)),
                  cpu_turn_geometric_pct=relative,
                  median_pct=float(np.median(percents)),
                  median_95pct=list(map(float,np.percentile(medians,[2.5,97.5]))),
                  by_order_pct={k:float(100*np.expm1(np.mean(logs[i::2])))
                                for i,k in enumerate(("control_first","candidate_first")) if i<len(logs)})
    if len(counters)==2*len(pairs):
        for metric in ("instructions","cycles","peak_bytes"):
            if not all(c.get(metric,0)>0 for c in counters):
                continue
            old=np.array([c[metric] for c in counters[0::2]],float)
            new=np.array([c[metric] for c in counters[1::2]],float)
            for i,row in enumerate(pairs):
                row["control_"+metric]=int(old[i])
                row["candidate_"+metric]=int(new[i])
            ratios=np.log(new/old)
            outcomes[metric+"_geometric_pct"]=bootstrap(
                np.zeros(len(pairs)),ratios,transform=lambda x:100*np.expm1(x))
            outcomes[metric+"_decreased"]=int(sum(ratios<0))
    return pairs,outcomes


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder",type=Path)
    parser.add_argument("--out",type=Path,required=True)
    a=parser.parse_args()
    rows,out=quantify(a.folder)
    a.out.parent.mkdir(exist_ok=True,parents=True)
    a.out.with_suffix(".json").write_text(json.dumps(out,indent=2,allow_nan=False)+"\n")
    with a.out.with_suffix(".csv").open("w",newline="") as f:
        w=csv.DictWriter(f,fieldnames=rows[0].keys())
        w.writeheader()
        w.writerows(rows)
    print(json.dumps(out))
