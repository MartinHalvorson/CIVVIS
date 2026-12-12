#!/usr/bin/env python3
"""Split the observed Science gap using the same opponent for cities, population and Science."""
import argparse
import csv
import gzip
import io
import itertools
import json
import math
from pathlib import Path
import statistics
import subprocess

from ledger import ROOT, read_object
from field import variants, settings
from study import write_csv

MARKS=(50,75,100,150)
FACTORS=("cities","population_per_city","science_per_person")


def reading(x):
    return type(x) in (float,int) and math.isfinite(x) and x>=0


def marks(blob):
    found={}
    # Match the ladder's first public reading in the target turn or the
    # following two, preserving gaps instead of carrying an old value.
    with gzip.GzipFile(fileobj=io.BytesIO(blob)) as f:
        for line in f:
            if b'"state"' not in line or b'"public_stats"' not in line:
                continue
            e=json.loads(line)
            t=e.get("turn")
            if e.get("kind")!="state" or "public_stats" not in e or type(t)!=int:
                continue
            if t>MARKS[-1]+2:
                break
            for k in MARKS:
                if k<=t<=k+2 and k not in found:
                    found[k]=e
    return found


def one(game,k,e):
    rivals=[r for r in e.get("rivals") or [] if reading(r.get("science"))]
    if not rivals or not reading(e.get("science")):
        return
    # Pick the observed Science leader before requiring complete data.
    # A different rival can have the highest population or city count.
    top=max(rivals,key=lambda r:r["science"])
    own=e.get("public_stats") or {}
    other=top.get("public_stats") or {}
    vals=(len(e.get("cities") or []),own.get("population"),other.get("city_count"),other.get("population"))
    if not all(reading(v) and v>0 for v in vals):
        return
    return dict(tag=game["tag"],lane=game["lane"],diplo=int(game["diplo"]),mark=k,turn=e["turn"],
                rivals_read=len(rivals),tied_leaders=sum(r["science"]==top["science"] for r in rivals),
                cities=vals[0],population=vals[1],science=round(e["science"],1),
                leader_cities=vals[2],leader_population=vals[3],leader_science=round(top["science"],1))


def extract(repo,folder):
    with (folder/"deity.csv").open() as f:
        games=list(csv.DictReader(f))
    rows=[]
    with subprocess.Popen(["git","-C",str(repo),"cat-file","--batch"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as batch:
        for i,g in enumerate(games):
            readings=marks(read_object(batch,"runs/"+g["tag"]+"/events.jsonl.gz"))
            for k,e in readings.items():
                row=one(g,k,e)
                if row:
                    rows.append(row)
            if (i+1)%25==0:
                print(i+1,"records read,",len(rows),"observations",flush=True)
        batch.stdin.close()
    check_source(rows,games)
    return rows


def check_source(rows,games):
    by_tag={g["tag"]:g for g in games}
    if len(by_tag)!=200 or len({(r["tag"],r["mark"]) for r in rows})!=len(rows):
        raise ValueError("Wrong field or duplicate leader")
    for r in rows:
        g=by_tag[r["tag"]]
        k=int(r["mark"])
        if (r["lane"]!=g["lane"] or int(r["diplo"])!=int(g["diplo"]) or k not in MARKS
                or not k<=int(r["turn"])<=k+2 or int(r["tied_leaders"])<1):
            raise ValueError("Wrong assignment or checkpoint")
        for key,ref in [("science","science"),("cities","cities"),("population","population"),
                        ("leader_science","rival_science")]:
            source=g[ref+str(k)]
            if source and abs(float(r[key])-float(source))>1e-6:
                raise ValueError(f"Reading disagrees with the ledger at {r['tag']} {k} {key}")


def factors(cities,population,science):
    if not (cities>0 and population>0 and science>=0):
        raise ValueError("Cannot calculate rates with missing data")
    return cities,population/cities,science/population


def contributions(ours,leader):
    """Attribute a product difference by averaging over all six orders of substitution."""
    effects=[0.0]*3
    for order in itertools.permutations(range(3)):
        values=list(ours)
        for i in order:
            before=math.prod(values)
            values[i]=leader[i]
            effects[i]+=(math.prod(values)-before)/6
    gap=math.prod(leader)-math.prod(ours)
    if abs(sum(effects)-gap)>1e-7:
        raise ValueError("Components did not add up to the observed gap")
    return effects


def summarize(rows,religious=None):
    groups={}
    for r in rows:
        k=int(r["mark"])
        a,b=[factors(*(float(r[prefix+x]) for x in ("cities","population","science")))
             for prefix in ("","leader_")]
        effects=contributions(a,b)
        for lane in ("all",r["lane"]):
            for diplo in variants(r,religious):
                groups.setdefault((lane,diplo,k),[]).append((a,b,effects,r))
    table=[]
    for (lane,diplo,mark),group in sorted(groups.items()):
        row=dict(lane=lane,diplomatic=diplo,mark=mark,games=len(group),
                 tied_leaders=sum(int(x[3]["tied_leaders"])>1 for x in group),
                 mean_gap=statistics.fmean(float(r["leader_science"])-float(r["science"]) for *_,r in group))
        for i,key in enumerate(FACTORS):
            row["our_"+key]=statistics.median(a[i] for a,b,e,r in group)
            row["leader_"+key]=statistics.median(b[i] for a,b,e,r in group)
            row["effect_"+key]=statistics.fmean(e[i] for a,b,e,r in group)
        table.append(row)
    return table


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,help="extract a fresh leader table from the pinned ledger")
    p.add_argument("--data",type=Path,default=ROOT/"data")
    args=p.parse_args()
    path=args.data/"leaders.csv"
    if args.repo:
        rows=extract(args.repo,args.data)
        write_csv(path,rows)
    else:
        with path.open() as f:
            rows=list(csv.DictReader(f))
        with (args.data/"deity.csv").open() as f:
            check_source(rows,list(csv.DictReader(f)))
    table=summarize(rows,settings(args.data))
    write_csv(args.data/"gap.csv",table)
    for g in table:
        if g["lane"]=="science" and g["diplomatic"]=="off":
            print(g)


if __name__=="__main__":
    main()
