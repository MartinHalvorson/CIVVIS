#!/usr/bin/env python3
"""Check the original signed list on the second later batch. No reselection or pooling."""
import argparse
import csv
import json
from pathlib import Path
import subprocess

from confirmation import calculate, coverage
from compare import require
from study import ROOT, write_csv, write_explorer

REV="087d9b2ec5fa2c909aa57612a9c1d6ace2269beb"
REPORT="docs/gene_screens/2026-12-12-standard-continuous-39450-total-seats-20261212T043548Z-0803.json"
GAMES=6575


def paired_flags(folder):
    def read(table):
        with (folder/table).open() as f:
            rows=list(csv.DictReader(f))
        return {g["gene"]:g for g in rows}
    first=read("confirmation.csv")
    second=read("repeat.csv")
    require({k for k,v in first.items() if v["flag"]}=={k for k,v in second.items() if v["flag"]},
            "different targets")
    results=[]
    for name,row in first.items():
        if not row["flag"]:
            continue
        follow=second[name]
        keys=("flag","original_pp","original_deployment","live")
        require(all(row[k]==follow[k] for k in keys),"direction or population changed")
        entry=dict(gene=name,direction=row["flag"],live=int(row["live"]),original_pp=float(row["original_pp"]))
        for key,r in [("first",row),("second",follow)]:
            require(r["same_sign"] in ("0","1"),"missing signed estimate")
            entry.update({key+"_pp":float(r["next_pp"]),key+"_se":float(r["next_se_pp"]),
                          key+"_adjusted_p":float(r["bonferroni_p"])})
        entry.update(matches_both=int(row["same_sign"]==follow["same_sign"]=="1"),
                     confirmed_both=int(max(entry["first_adjusted_p"],entry["second_adjusted_p"])<.05))
        results.append(entry)
    require(len(results)==53,"original list changed")
    return results


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,required=True)
    p.add_argument("--data",type=Path,default=ROOT/"data")
    args=p.parse_args()
    folder=args.data
    def read(path):
        return json.loads(subprocess.check_output(["git","-C",str(args.repo),"show",REV+":"+path]))
    deployment=set(read("docs/gene_ledger.json")["rules"]["deployment_genome"])
    summary,results=calculate(read(REPORT),deployment,folder,REV,REPORT,GAMES)
    prior=json.loads((folder/"confirmation.json").read_text())
    require(summary["seed_first"]>prior["seed_last"],"later reports overlap")
    write_csv(folder/"repeat.csv",results)
    write_csv(folder/"repeat-coverage.csv",coverage(folder,"repeat.csv"))
    flags=paired_flags(folder)
    write_csv(folder/"both-checks.csv",flags)
    summary.update(matching_both=sum(r["matches_both"] for r in flags),
                   passing_both=[r["gene"] for r in flags if r["confirmed_both"]])
    (folder/"repeat.json").write_text(json.dumps(summary,indent=2,allow_nan=False)+"\n")
    print(summary["counts"],summary["direct"],len(deployment),"selected")
    print(summary["matching_both"],"matching both,",summary["passing_both"],"passed twice")
    for r in summary["live_flags"]:
        print(r["gene"],round(r["next_pp"],3),round(r["next_se_pp"],3),round(r["bonferroni_p"],4))
    if (folder/"genes.html").exists():
        template=(ROOT/"explorer.html.in").read_text()
        marker='<script id="study-data" type="application/json">'
        data=json.loads((folder/"genes.html").read_text().split(marker,1)[1].split("</script>",1)[0])
        data["repeat"]={r["gene"]:[r[k] for k in
            ("next_pp","next_se_pp","next_cpu_pct","revised_deployment","bonferroni_p")] for r in results}
        data["extra"]=summary
        write_explorer(folder,template,data)


if __name__=="__main__":
    main()
