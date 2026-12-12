#!/usr/bin/env python3
"""Log city decisions for the selected housing game with an instrumented tournament driver.

Run this only against the ci/deps directory for the stated clean revision built
with developer-tools. The modified executable is a diagnostic. Its incomplete
five-game batch must never be sent to the ledger or analyzed as a tournament.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

from compare import require, except_fields, lines
from food_check import ARMS, START, N, SELECTED, SCREEN, FOLLOWUP, PILOT
from retest import command


def instrument(source):
    edits=[
        ("Topic::Strategy | Topic::Military | Topic::Diplomacy | Topic::Research",
         "Topic::Strategy | Topic::Military | Topic::Diplomacy | Topic::Research | Topic::Cities | Topic::Economy"),
        ("let seed = start_seed + game as u64;\n            let genomes:",
         "if game != 4 { return Vec::new() }\n            let seed = start_seed + game as u64;\n            let genomes:"),
        ("let rows: Vec<Row> = played.into_iter().flatten().collect();",
         "if quiet { assert_eq!(played.iter().map(Vec::len).sum::<usize>(), 6); return }\n    let rows: Vec<Row> = played.into_iter().flatten().collect();")]
    for old,new in edits:
        require(source.count(old)==1,"driver source changed")
        source=source.replace(old,new)
    return source


def validate(path,expected):
    def seats(file):
        rows=[r for r in lines(file) if r.get("kind")=="game" and r["seed"]==SELECTED]
        require(len(rows)==6 and {r["seat"] for r in rows}==set(range(6)),"missing chair")
        return {r["seat"]:except_fields(r,{"secs","cpu_secs"}) for r in rows}
    require(sum(1 for _ in lines(path))==7,"the instrumented driver must play exactly one game")
    require(seats(path)==seats(expected),"city log does not reproduce the original game")


def sha(path):
    with path.open("rb") as f:
        digest=hashlib.sha256()
        while chunk:=f.read(1024**2):
            digest.update(chunk)
        return digest.hexdigest()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("arm",choices=ARMS)
    p.add_argument("--repo",type=Path,required=True)
    p.add_argument("--deps",type=Path,required=True,help="that revision's isolated ci/deps")
    p.add_argument("--lib",help="exact civvis rlib filename if multiple exist")
    p.add_argument("--out",type=Path,required=True,help="new directory for temporary files")
    a=p.parse_args()
    rev=ARMS[a.arm]
    repo=a.repo.resolve()
    deps=a.deps.resolve()
    out=a.out.resolve()
    out.mkdir(parents=True,exist_ok=False)
    def read(name):
        return subprocess.check_output(["git","-C",str(repo),"show",f"{rev}:src/bin/{name}"])
    for f in ("edge_ledger","rival_war_pace","unit_ledger"):
        name=f"gene_screen/{f}.rs"
        dst=out/name
        dst.parent.mkdir(exist_ok=True)
        dst.write_bytes(read(name))
    original=read("gene_screen.rs")
    driver=out/"gene_screen.rs"
    driver.write_text(instrument(original.decode()))
    exe=out/"city_decisions"
    libraries={}
    flags=["rustc","--edition=2021","--crate-name=city_decisions",str(driver),
           "--cfg",'feature="developer-tools"',"-C","opt-level=0","-C","debug-assertions=yes",
           "-L","dependency="+str(deps),"-o",str(exe)]
    for name in ("civvis","serde","serde_json","memchr","mimalloc","libm"):
        files=[f for f in deps.glob(f"lib{name}-*.rlib")
               if not a.lib or name!="civvis" or f.name==a.lib]
        require(len(files)==1,"identify one exact library for "+name)
        libraries[name]=sha(files[0])
        flags+=["--extern",name+"="+str(files[0])]
    subprocess.run(flags,cwd=out,env={**os.environ,"CARGO_MANIFEST_DIR":str(repo)},check=True)
    partial=out/"diagnostic.partial"
    args=command(SCREEN,"screen",START,N,1,exe,partial)+["--journal",str(SELECTED),"--quiet"]
    with (out/"run.log").open("w") as f:
        subprocess.run(args,env={**os.environ,"CIVVIS_COMMIT":"instrumented-"+rev},cwd=out,
                       check=True,stdout=f,stderr=subprocess.STDOUT)
    earlier="candidate" if a.arm=="pilot" else a.arm
    recorded=(FOLLOWUP if a.arm=="candidate" else PILOT)/f"screen-{earlier}.jsonl.gz"
    validate(partial,recorded)
    journal=out/(partial.name+f".journal.{SELECTED}.txt")
    shutil.copyfile(journal,out/"cities.txt")
    receipt=dict(arm=a.arm,revision=rev,seed=SELECTED,game=4,matching_seats=6,
                 original_driver=hashlib.sha256(original).hexdigest(),modified_driver=sha(driver),
                 diagnostic_program=sha(exe),journal=sha(journal),libraries=libraries)
    (out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print(a.arm,"matched all six recorded seats")


if __name__=="__main__":
    main()
