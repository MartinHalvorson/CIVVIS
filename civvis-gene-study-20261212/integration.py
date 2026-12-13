#!/usr/bin/env python3
"""Join pull request status, verified source patches and local checks at report time."""
import argparse
import csv
import json
from pathlib import Path
import re
import subprocess

from compare import require
from study import write_csv

ROOT=Path(__file__).resolve().parent
DATA=ROOT/"data"
CHANGES={
    7071:("Performance","Shared city rosters"),
    7073:("Expansion","Chopping for Settlers"),
    7074:("Culture","Finish paid Amphitheaters"),
    7075:("Production","Defensive Theater priority"),
    7077:("Execution","Ordinary orders after a volley"),
    7079:("Performance","Neutral healing locations"),
    7083:("Measurement","Actual live settings and replay"),
    7085:("Production","Housing before the growth deadline"),
    7090:("Performance","Unit preservation"),
    7099:("Execution","Complete the last Builder job"),
    7108:("Performance","Battle solver"),
    7117:("Culture","Writer and Artist wildcards"),
    7121:("Measurement","Compare gene revisions"),
}


def csv_records(file):
    with file.open(newline="") as f:
        return {int(r["pr"]):r for r in csv.DictReader(f)}


def check_jobs(rows,checks,landing):
    """Keep draft run evidence separate from the final push to a pull request."""
    required=set(checks)
    if landing:
        required={n for n,head in checks.items() if head["status"] in ("closed","merged")
                  or any(w["name"]=="cargo-test" and w["conclusion"]=="success"
                         for w in head["workflows"])}
    require(len(rows)==len(required) and {r["pr"] for r in rows}==required,
            "incomplete or unexpected job details")
    for r in rows:
        require(all(re.fullmatch("[0-9a-f]{40}",r[k]) for k in ("checkout","source")),
                "missing CI checkout")
        require(r["log"]==f'https://civvis.ai/github/actions/runs/{r["workflow"]}/job/{r["job"]}',
                "workflow and command provenance differ")
        tests=r["tests"]
        if tests.get("rust_gate") is False:
            commands=tests["passed_commands"]
            require(landing and r["pr"]==7121 and len(set(commands))==7 and
                    "python3 tools/genes.py check" in commands and
                    all(c.startswith("python3 tools/") for c in commands),
                    "unexpected workflow scope")
        else:
            require(tests["nextest"]["passed"]>10000 and tests["tools"]["passed"]>=160,
                    "incomplete test receipt")
        if landing:
            head=checks[r["pr"]]
            require(r["source"]==head["head_sha"] and any(w["id"]==r["workflow"] and
                    w["name"]=="cargo-test" and w["conclusion"]=="success" for w in head["workflows"]),
                    f'wrong job recorded for #{r["pr"]}')


def check_main(rows,info):
    """Verify each post-merge run against its exact squash commit."""
    merged={r["pr"]:r["merge"] for r in info if r["status"]=="merged"}
    check_jobs(rows,merged,False)
    for row in rows:
        require(row["source"]==row["checkout"]==merged[row["pr"]],
                f'wrong main checkout for #{row["pr"]}')
    for field in ("workflow","job"):
        require(len({r[field] for r in rows})==len(rows),"repeated main job or workflow")


def snapshot():
    sources=csv_records(ROOT/"review"/"sources.csv")
    local=csv_records(DATA/"validation.csv")
    archive=json.loads((DATA/"hosted.json").read_text())
    records={r["pr"]:r for r in archive}
    for group in ("draft","final"):
        jobs=DATA/(group+"-checks.json")
        if jobs.exists():
            check_jobs(json.loads(jobs.read_text()),records,group=="final")
    require(len(archive)==13 and records.keys()==sources.keys()==local.keys()==CHANGES.keys(),
            "expected the same thirteen revisions")
    info=[]
    for n in sorted(records):
        check,source,tests=records[n],sources[n],local[n]
        sha=check["merge_sha"] or ""
        status=check["status"]
        require(status in ("ready","draft","closed","merged"),"unknown integration state")
        require(check["review_sha"]==source["revision"] and
                re.fullmatch("[a-f0-9]{40}",check["head_sha"]),"different proposed revision")
        require((status=="merged")==bool(re.fullmatch("[a-f0-9]{40}",sha)) and
                (status=="merged")==bool(check["merged_at"]),"invalid landing record")
        # A ready-for-review event can supersede the policy check started by a push.
        # Count the newest run for each workflow. Keep canceled runs in hosted.json.
        results={w["name"]:w["conclusion"] for w in sorted(check["workflows"],key=lambda w:w["id"])}
        good={name for name,value in results.items() if value=="success"}
        if status=="merged":
            require({"collaboration-policy","cargo-test"}<=good,"missing hosted merge gates")
        topic,title=CHANGES[n]
        info.append(dict(pr=n,area=topic,change=title,status=status,source=check["review_sha"],
                         reviewed_head=check["head_sha"],merge=sha,merged_at=check["merged_at"],
                         successful_workflows=len(good),workflows=len(results),
                         checked_at=check.get("checked_at",""),cargo_test=results.get("cargo-test","pending"),
                         local_suite=tests["local_suite"],focused=tests["focused"],
                         disposition=tests["disposition"]))
    return info


def edit(repo,base,head):
    """Compare the file and signed changed lines after upstream line shifts."""
    data=subprocess.check_output(["git","-C",str(repo),"diff","--no-ext-diff","--no-textconv",
                                  "--no-renames","--unified=0",base,head])
    return [line for line in data.splitlines() if line.startswith((b"diff --git ",b"+",b"-"))]


def verify_landing(repo,info):
    sources=csv_records(ROOT/"review"/"sources.csv")
    landed=0
    for row in info:
        if row["status"]!="merged":
            continue
        n=row["pr"]
        source=sources[n]
        sha=row["merge"]
        rc=subprocess.run(["git","-C",str(repo),"merge-base","--is-ancestor",sha,"origin/main"])
        require(rc.returncode==0,f"#{n} missing from local origin/main, fetch first")
        before=edit(repo,source["base"],source["revision"])
        after=edit(repo,sha+"^",sha)
        require(before and before==after,f"inspect changed integration lines in #{n}")
        landed+=1
    return landed


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,help="check merged commits against origin/main and proposed edits")
    p.add_argument("--write",action="store_true",help="regenerate integration.csv")
    args=p.parse_args()
    rows=snapshot()
    if args.repo:
        print(verify_landing(args.repo,rows),"landed edits verified")
    if args.write:
        write_csv(DATA/"integration.csv",rows)
    for row in rows:
        print(row["pr"],row["status"],row["merge"][:10] or "—",row["change"])
