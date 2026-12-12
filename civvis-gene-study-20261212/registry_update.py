#!/usr/bin/env python3
"""Check coverage at a later main revision without mixing different self-play fields."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import subprocess
import sys

from compare import require
from repeat import REV, REPORT
from study import BASE, ROOT, descriptions, write_csv

DATA=ROOT/"data"
RELEASE="46c920a8c954daa9b2a6a6548bce4f0c357c2b01"
THIRD_REV="f334e620431a045765c86dd64b5b98658ce1e21d"
THIRD_REPORT="docs/gene_screens/2026-12-12-standard-continuous-52974-total-seats-20261212T084550Z-05f5.json"


def by_name(file):
    with (DATA/file).open() as f:
        return {r["gene"]:r for r in csv.DictReader(f)}


def quick_report(text,tag):
    """Keep a short switch check outside the continuous tournaments."""
    d=json.loads(text)
    profile=d["profile"]
    require(d["genes"] and profile["screened"]==[tag] and
            [g["tag"] for g in d["genes"]]==[tag],"wrong individual report")
    g=d["genes"][0]
    rivals=profile.get("rival_chairs",0)
    measured=profile["players"]-rivals
    require(0<=rivals<profile["players"] and profile.get("all_seats") and
            g["n_on"]+g["n_off"]==d["seats"] and d["games"]*measured==d["seats"],
            "invalid seat counts")
    return dict(gene=tag,games=d["games"],on=g["n_on"],off=g["n_off"],
                seed_first=d["batch"]["seed_window"][0],seed_last=d["batch"]["seed_window"][1],
                dirty=int(profile["build"]["dirty"]),source=profile["build"]["commit"],
                sha256=hashlib.sha256(text.encode()).hexdigest(),
                **(dict(rival_chairs=rivals,measured_per_map=measured,field=profile["rivals"])
                   if rivals else {}))


def snapshot(repo,rev):
    sys.path.insert(0,str(repo.resolve()/"tools"))
    from genes import genes_from_text
    def git(*args):
        return subprocess.check_output(["git","-C",str(repo),*args]).decode()
    revision=git("rev-parse","--verify",rev+"^{commit}").strip()
    read=lambda p:git("show",revision+":"+p)
    # A newer revision can contain #7152. Test the recorded file too,
    # so a newer main uses the whole 23-report window.
    third=bool(git("ls-tree","--name-only",revision,"--",THIRD_REPORT).strip())
    reference,report=(THIRD_REV,THIRD_REPORT) if third else (REV,REPORT)
    same=git("rev-parse",revision+":"+report)==git("rev-parse",reference+":"+report)
    require(same,"published report changed")
    latest={r["tag"] for r in json.loads(read(report))["genes"] if r.get("adjusted_pp") is not None} if third else set()
    text=read("src/ai/advanced/genes.rs")
    registry=genes_from_text(text)
    info=descriptions(read,registry)
    deployed=set(json.loads(read("docs/gene_ledger.json"))["rules"]["deployment_genome"])
    forced=set(read("deploy/live-force-on.txt").strip().split(","))
    original=by_name("registry.csv")
    measured=by_name("genes.csv")
    one,two=by_name("confirmation.csv"),by_name("repeat.csv")
    names={r.tag for r in registry}
    require(len(names)==len(registry) and deployed<=names and forced<=names,
            "unrecognized defaults or forced names")
    added=sorted(names-original.keys())
    probes=[]
    files=set(git("ls-tree","--name-only",revision,"docs/gene_screens/fires/").splitlines())
    for tag in added:
        path=f"docs/gene_screens/fires/{tag}.json"
        if path in files:
            probes.append(quick_report(read(path),tag))
    rows=[]
    for g in registry:
        name=g.tag
        old=original.get(name,{})
        was=old.get("deployment_list")
        before=old.get("live_force_list")
        release=two.get(name,{}).get("revised_deployment")
        if revision==RELEASE and release is not None:
            require(int(release)==int(name in deployed),"different publication selection")
        rows.append(dict(gene=name,field=g.field,screenable=int(g.screenable),new=int(name in added),
                         original_deployment=was,first_deployment=one.get(name,{}).get("revised_deployment"),
                         second_deployment=release,now_deployed=int(name in deployed),
                         original_force=before,now_forced=int(name in forced),
                         reports=int(old.get("reports",0)),first_measured=int(bool(one.get(name,{}).get("next_pp"))),
                         second_measured=int(bool(two.get(name,{}).get("next_pp"))),
                         flag=measured.get(name,{}).get("screen_flag",""),description=info[name],
                         **(dict(third_measured=int(name in latest)) if third else {})))
    metadata=outline(rows)
    metadata.update(original=BASE,revision=revision,deleted=sorted(original.keys()-names),
                    publication_report=report,publication_unchanged=same,probes=probes)
    return rows,metadata


def outline(rows):
    current={r["gene"] for r in rows if int(r["now_deployed"])}
    force={r["gene"] for r in rows if int(r["now_forced"])}
    before={r["gene"] for r in rows if int(r["original_deployment"] or 0)}
    original_force={r["gene"] for r in rows if int(r["original_force"] or 0)}
    active={r["gene"] for r in rows if int(r["screenable"])}
    new={r["gene"] for r in rows if int(r["new"])}
    seen={r["gene"] for r in rows if any(int(r.get(k,0)) for k in ("reports","first_measured","second_measured","third_measured"))}
    require(len({r["gene"] for r in rows})==len(rows) and seen<=active,"inconsistent registry")
    return dict(entries=len(rows),screenable=len(active),fixed=len(rows)-len(active),added=sorted(new),
                continuous=len(seen),original_gaps=sorted(active-seen-new),
                deployed=len(current),force_count=len(force),
                deployed_added=sorted(current-before),deployed_removed=sorted(before-current),
                force_added=sorted(force-original_force),force_removed=sorted(original_force-force))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,required=True)
    p.add_argument("--revision",default=RELEASE)
    args=p.parse_args()
    rows,meta=snapshot(args.repo,args.revision)
    write_csv(DATA/"registry-update.csv",rows)
    (DATA/"registry-update.json").write_text(json.dumps(meta,indent=2)+"\n")
    print(meta["revision"][:10],meta["entries"],meta["screenable"],meta["deployed"],meta["force_count"])
    print("Original genes missing from the checked reports",meta["original_gaps"])
    print("New entries",meta["added"])
