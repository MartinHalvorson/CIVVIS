#!/usr/bin/env python3
"""Check the distributed gene_revision.py against independent map-level calculations."""
import argparse
import csv
from hashlib import sha256
import json
import math
from pathlib import Path
import shlex
import subprocess
import sys

from compare import require
from retest import ROOT, TRIALS, UNIT, SHARED_CONTROL

SOURCE="dcdcbf10b764902f1c63efba8d065d97847ea521"
TOOLS=ROOT/"reproduce"/"revision"
DIGESTS={
    "gene_revision.py":"c9d67c2bfe433f62602c198d64b2dbfcdebca27af857b7ccf390fb47216eb857",
    "gene_report_targets.py":"3eb53912c442f8cb4b399ed486a370bfe9a2caa20a1a49ba1c22b010f47bfd79",
}


def call(files,*args):
    argv=[str((TOOLS/"gene_revision.py").relative_to(ROOT))]
    argv+=[str(path.relative_to(ROOT)) for path in files]+list(args)+["--json"]
    response=json.loads(subprocess.check_output([sys.executable,"-B",*argv],cwd=ROOT))
    return dict(command=shlex.join(["python3",*argv]),result=response)


def match(report,result,rows,metric=None):
    r=report["result"]
    for k in ("gene","games","changed","builds","first_seed","last_seed"):
        require(r[k]==result[k],f"revision CLI disagrees on {k}")
    mixed=[t for t in rows if float(t["weight"])>0]
    require(sum(int(t["enabled"])==0 for t in rows)==r["all_off"],"all-off count mismatch")
    require(sum(int(t["enabled"])==6 for t in rows)==r["all_on"],"all-on count mismatch")
    if not metric:
        require(r["contrast"] is None and r["changed"]==0,"failed negative control")
        return
    key,scale=("win",100) if metric=="win_pp" else (metric,1)
    a,b=[prefix+"_"+key+"_contrast" for prefix in ("control","candidate")]
    measured=[t for t in mixed if t[a] and t[b]]
    v=result["metrics"][metric]
    n=len(measured)
    require(n==r["informative"]==v["informative"] and len(mixed)-n==r["missing_checkpoint"],
            "missing checkpoint handling differs")
    for label,k in [("before","control"),("after","candidate"),("change","delta")]:
        require(math.isclose(r["contrast"][label],v[k],abs_tol=1e-9,rel_tol=1e-10),
                f"revision CLI disagrees on {metric} {label}")
    w=[float(t["weight"]) for t in measured]
    differences=[scale*(float(t[b])-float(t[a])) for t in measured]
    s=sum((d-g*v["delta"])**2 for g,d in zip(w,differences))
    if n>1:
        require(math.isclose(r["contrast"]["paired_se"],math.sqrt(s*n/(n-1))/sum(w),
                             abs_tol=1e-9,rel_tol=1e-10),"paired uncertainty differs")
    else:
        require(r["contrast"]["paired_se"] is None,"turning one map into replicates")


def crosscheck(available=False):
    for name,digest in DIGESTS.items():
        require(sha256((TOOLS/name).read_bytes()).hexdigest()==digest,"tool revision changed")
    runs=[]
    for name,spec in TRIALS.items():
        if not spec.screen:
            continue
        folder=ROOT/"experiments"/name
        for mode in (["screen"] if name in SHARED_CONTROL else ["screen","off"]):
            ref=folder/(mode+".json")
            if available and not ref.exists():
                continue
            files=[folder/f"{mode}-{arm}.jsonl.gz" for arm in ("control","candidate")]
            result=json.loads(ref.read_text())
            with ref.with_suffix(".csv").open(newline="") as f:
                rows=list(csv.DictReader(f))
            cases=[("win_pp",[]),("science100",["--metric","science","--at-turn","100"])]
            if mode=="off":
                cases=[(None,["--expect-identical"])]
            for metric,args in cases:
                report=call(files,*args)
                match(report,result,rows,metric)
                runs.append(report)
    folder=ROOT/"experiments"/"unit"
    if not available or (folder/"speed.json").exists():
        start,count=UNIT.screen
        for seed in range(start,start+count):
            files=[folder/f"unit-{arm}-{seed}.jsonl.gz" for arm in ("control","candidate")]
            report=call(files,"--expect-identical")
            r=report["result"]
            require(r["games"]==1 and r["first_seed"]==seed and r["gene"]==UNIT.gene
                    and r["changed"]==0,"failed timing control")
            runs.append(report)
    require(available or len(runs)==31,"incomplete CLI verification")
    return dict(revision=SOURCE,sha256=DIGESTS,runs=runs)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--available",action="store_true",help="test only finished experiments")
    args=parser.parse_args()
    data=crosscheck(args.available)
    if not args.available:
        (ROOT/"data"/"tool-checks.json").write_text(json.dumps(data,indent=2,allow_nan=False)+"\n")
    print(len(data["runs"]),"CLI results cross-checked")
