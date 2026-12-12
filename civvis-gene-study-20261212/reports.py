#!/usr/bin/env python3
"""Rebuild the historical gene results from 22 published tournament reports."""
import argparse
import csv
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess

import confirmation
import repeat
from compare import require
from review import object_at
from study import BASE, ROOT, pool_reports, write_csv

DATA=ROOT/"data"
SOURCES=ROOT/"reports"
INDEX=DATA/"report-sources.csv"


def records(path):
    with path.open(newline="") as stream:
        return list(csv.DictReader(stream))


def sources():
    """Link the two later comparisons independently, even when pulled from a draft head."""
    initial=records(DATA/"batches.csv")
    require(len(initial)==20,"different discovery set")
    files=[("discovery",BASE,r["file"]) for r in initial]
    files.extend([("confirmation",confirmation.REV,confirmation.REPORT),
                  ("repeat",repeat.REV,repeat.REPORT)])
    require(len({f for _,_,f in files})==22,"duplicate tournament report")
    for i,(group,rev,name) in enumerate(files,1):
        require(re.fullmatch(r"docs/gene_screens/2026-12-\d\d-standard-continuous-[\w.-]+\.json",name),
                "unexpected tournament path")
        yield group,rev,name,SOURCES/f"{i:02d}.json.gz"


def info(group,revision,name,path,raw):
    report=json.loads(raw)
    build=report["profile"]["build"]
    require(build["dirty"] is False and report["seats"]==6*report["games"],"unclean or incomplete inputs")
    return dict(phase=group,local=str(path.relative_to(ROOT)),revision=revision,file=name,
                raw_bytes=len(raw),raw_sha256=hashlib.sha256(raw).hexdigest(),
                build=build["commit"],binary_sha256=build["binary_sha256"],
                games=report["games"],seats=report["seats"])


def check_git(repo,capture=False):
    process=subprocess.Popen(["git","-C",str(repo),"cat-file","--batch"],stdin=subprocess.PIPE,
                             stdout=subprocess.PIPE)
    entries=[]
    try:
        for phase,revision,name,path in sources():
            raw=object_at(process,revision,name)
            require(raw,"missing original "+name)
            entries.append(info(phase,revision,name,path,raw))
            if capture and not path.exists():
                require(not re.search(br"/(?:Users|private/tmp|home|var/folders)/|\S+@\S+\.\w+",raw),
                        "unexpected personal path in "+name)
                path.parent.mkdir(exist_ok=True)
                with path.open("xb") as f:
                    f.write(gzip.compress(raw,compresslevel=4,mtime=0))
            require(gzip.decompress(path.read_bytes())==raw,"source mismatch in "+name)
            print(path.name,entries[-1]["games"],"games matched",flush=True)
    finally:
        process.stdin.close()
        process.stdout.close()
        process.wait()
    require(process.returncode==0,"Git object read failed")
    if capture and not INDEX.exists():
        write_csv(INDEX,entries)


def check_tables(csv_check,same):
    """Walk the full download once. The original gene metadata come from the saved registry."""
    paths={name:(group,rev,path) for group,rev,name,path in sources()}
    consumed=[]
    def read(name):
        phase,revision,path=paths[name]
        raw=gzip.decompress(path.read_bytes())
        consumed.append(info(phase,revision,name,path,raw))
        return raw
    pinned={r["gene"]:r for r in records(DATA/"registry.csv")}
    deployed={tag for tag,r in pinned.items() if r["deployment_list"]=="1"}
    forced={tag for tag,r in pinned.items() if r["live_force_list"]=="1"}
    files=[Path(name).name for name,v in paths.items() if v[0]=="discovery"]
    batches,genes,versions,splits,history,cutoff=pool_reports(files,read,deployed,forced)
    for g in genes:
        for k in ("description","field"):
            g[k]=pinned[g["gene"]][k]
    require(all(len(history.get(k,[]))==int(v["reports"]) for k,v in pinned.items()),
            "registry occurrence count disagrees with inputs")
    csv_check(DATA/"batches.csv",batches)
    csv_check(DATA/"genes.csv",genes)
    csv_check(DATA/"versions.csv",versions)
    csv_check(DATA/"victories.csv",splits)
    same(cutoff,json.loads((DATA/"summary.json").read_text())["bonferroni_z"])
    published=records(DATA/"registry-update.csv")
    for label,module,column,expected in (("confirmation",confirmation,"first_deployment",8769),
                                         ("repeat",repeat,"second_deployment",6575)):
        ledger={r["gene"] for r in published if r[column]=="1"}
        summary,rows=confirmation.calculate(json.loads(read(module.REPORT)),ledger,DATA,
                                            module.REV,module.REPORT,expected)
        csv_check(DATA/(label+".csv"),rows)
        if label=="repeat":
            flags=repeat.paired_flags(DATA)
            summary.update(matching_both=sum(r["matches_both"] for r in flags),
                           passing_both=[r["gene"] for r in flags if r["confirmed_both"]])
        same(summary,json.loads((DATA/(label+".json")).read_text()),label)
    csv_check(INDEX,consumed)
    games=sum(r["games"] for r in consumed)
    require(len(consumed)==22 and games==79725,"unexpected number of games")
    print(f"Recomputed {len(genes):,} initial estimates, {len(versions)} family contrasts and "
          f"both later checks from {len(consumed)} reports covering {games:,} games.")


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,help="also compare every input byte against its Git source")
    p.add_argument("--capture",action="store_true",help="copy missing original reports and write their index")
    a=p.parse_args()
    if a.capture and not a.repo:
        p.error("--capture needs --repo")
    if a.repo:
        check_git(a.repo,a.capture)
    from verify import check_csv,same
    check_tables(check_csv,same)
