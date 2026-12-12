#!/usr/bin/env python3
"""Check review patch digests. With --repo, also apply each patch to its own original files."""
import argparse
import csv
import hashlib
from pathlib import Path
import re
import subprocess
import tempfile

HERE=Path(__file__).resolve().parent/"review"


def need(ok,error):
    if not ok:
        raise ValueError(error)


def object_at(proc,commit,path):
    proc.stdin.write(f"{commit}:{path}\n".encode())
    proc.stdin.flush()
    header=proc.stdout.readline().split()
    if header and header[-1]==b"missing":
        return None
    need(len(header)==3 and header[1]==b"blob","unexpected Git object")
    data=proc.stdout.read(int(header[2]))
    need(proc.stdout.read(1)==b"\n","truncated object")
    return data


def apply(proc,record,patch):
    with tempfile.TemporaryDirectory() as tmp:
        paths=record["paths"].split()
        for name in paths:
            file=Path(tmp)/name
            need(file.resolve().is_relative_to(Path(tmp).resolve()),"invalid review path")
            value=object_at(proc,record["base"],name)
            if value is not None:
                file.parent.mkdir(parents=True,exist_ok=True)
                file.write_bytes(value)
        subprocess.run(["git","apply","--whitespace=error","-"],cwd=tmp,input=patch,check=True)
        for name in paths:
            file=Path(tmp)/name
            data=file.read_bytes() if file.exists() else None
            need(data==object_at(proc,record["revision"],name),f"change differs in {name}")


def verify(repo=None):
    with (HERE/"sources.csv").open() as f:
        info=list(csv.DictReader(f))
    need(len({r["pr"] for r in info})==len(info)==13,"wrong patch count")
    proc=None
    if repo:
        proc=subprocess.Popen(["git","-C",str(repo),"cat-file","--batch"],stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE)
    try:
        for r in info:
            need(r["pr"].isdigit() and all(re.fullmatch("[a-f0-9]{40}",r[k]) for k in ("base","revision")),
                 "invalid source identity")
            patch=(HERE/(r["pr"]+".patch")).read_bytes()
            need(len(r["paths"].split())==int(r["files"]) and hashlib.sha256(patch).hexdigest()==r["sha256"],
                 "wrong patch digest or file count")
            if proc:
                for key in ("base","revision"):
                    need(object_at(proc,r[key],"Cargo.toml") is not None,f"missing commit {r[key]}")
                apply(proc,r,patch)
                if r["pr"]=="7085":
                    from retest import TRIALS, HOUSING_UPDATE, HOUSING_FINAL
                    def pinned(name):
                        sha=(HERE.parent/"reproduce"/f"housing-{name}-sha").read_text().strip()
                        need(re.fullmatch("[0-9a-f]{40}",sha),"invalid housing revision")
                        return sha
                    fixture="src/ai/advanced/neighborhood_houses_the_capped_city/tests.rs"
                    for before,after,tag in ((TRIALS["housing"].candidate,pinned("test"),"pilot"),
                                             (HOUSING_UPDATE.candidate,pinned("fixture"),"food")):
                        apply(proc,dict(r,revision=after),(HERE/f"7085-{tag}.patch").read_bytes())
                        changed=subprocess.check_output(
                            ["git","-C",str(repo),"diff","--name-only",before,after],text=True).splitlines()
                        need(changed==[fixture],"housing follow-up changed production code")
                    need(r["revision"]==HOUSING_FINAL.candidate==pinned("end"),"wrong final revision")
    finally:
        if proc:
            proc.stdin.close()
            proc.stdout.close()
            proc.wait()
    return info


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,help="local checkout with original PR commit objects")
    args=p.parse_args()
    info=verify(args.repo)
    print(len(info),"source patches applied and compared" if args.repo else "source patch digests checked")
