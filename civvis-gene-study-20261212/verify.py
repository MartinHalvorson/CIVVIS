#!/usr/bin/env python3
"""Offline consistency checks for the paired archives, their assigned builds and summary tables."""
import argparse
import csv
import hashlib
import io
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from check_coverage import check as check_coverage, estimates as pilot
from cards import summary as cards_summary
from headers import tables as startup_tables
from seed_details import table as seed_table
from registry_update import outline, RELEASE
from brief import assemble
from confirmation import coverage
from compare import lines, paired, require
from compare_builders import check as check_builders
from diagnostics import builder_records, compare_builders, frame_summary
from removals import CONCERNS, contrast, summary_row
from repeat import paired_flags
from retest import ROOT, TRIALS, UNIT, program, original, HOUSING_UPDATE
from run_tool import crosscheck
from retest import SHARED_CONTROL
from leader_gap import check_source, summarize as gap_summary
from field import calculate as field_data, settings
from comparability import table as field_comparison, alternate
from precision import table as precision_table, partitions, seat_changes
from playback import rows as replay_rows
from growth_check import audit as later_growth
from food_check import FOLLOWUP, audit as housing_update, city_audit, regression
from pathways import tables as profiles
from secondary import evidence as additional_signals
from integration import check_main, snapshot
from spaceports import queue_data, stages
from review import verify as review_patches
from speed import quantify
from weaknesses import calculate as weaknesses

EXP = ROOT/"experiments"
ARMS = ("control","candidate")


def read(file):
    return json.loads(file.read_text())


def same(a,b,key=""):
    """Allow platform rounding in derived floating-point results only."""
    if isinstance(a,dict):
        require(isinstance(b,dict) and a.keys()==b.keys(),f"keys differ at {key}")
        for k in a:
            same(a[k],b[k],key+"."+str(k))
    elif isinstance(a,list):
        require(isinstance(b,list) and len(a)==len(b),f"array mismatch at {key}")
        for i,(x,y) in enumerate(zip(a,b)):
            same(x,y,key+"."+str(i))
    elif isinstance(a,float):
        require(isinstance(b,(int,float)) and math.isclose(a,b,rel_tol=1e-10,abs_tol=1e-10),
                f"numeric mismatch at {key}")
    else:
        require(a==b,f"value mismatch at {key}")


def check_csv(path,rows):
    stream=io.StringIO()
    writer=csv.DictWriter(stream,fieldnames=list(rows[0]))
    writer.writeheader()
    writer.writerows(rows)
    expected=list(csv.reader(io.StringIO(stream.getvalue())))
    with path.open(newline="") as f:
        actual=list(csv.reader(f))
    require(len(actual)==len(expected),f"incomplete table in {path}")
    for i,(a,b) in enumerate(zip(actual,expected)):
        require(len(a)==len(b),f"missing columns in {path} row {i}")
        for j,(x,y) in enumerate(zip(a,b)):
            if x!=y:
                try:
                    ok=math.isclose(float(x),float(y),rel_tol=1e-10,abs_tol=1e-10)
                except ValueError:
                    ok=False
                require(ok,f"{path.name} row {i} column {j} differs")


def check_readback_pairs(folder):
    """Check the effective replay, including the five rival chairs."""
    ref=read(folder/"cargo-orders.json")
    revision=next(r["revision"] for r in review_patches() if r["pr"]=="7083")
    def digest(x):
        return hashlib.sha256(json.dumps(x,sort_keys=True).encode()).hexdigest()
    require(ref["source"]==revision and ref["binary"]=="civvis_orders","unexpected startup build")
    require(set(ref["headers"])=={f"{stage}-{lane}.json" for stage in ("candidate","latest")
            for lane in ("unforced","civvis","science","domination","culture","religious")},
            "incomplete Cargo header check")
    for name,expected in ref["headers"].items():
        require(digest(read(folder/name))==expected,"different startup header")
    evidence=read(folder/"pair-results.json")
    for group in (("historical","archived-corrected","replay"),("default","default-current"),
                  ("proxy-old","proxy-corrected")):
        previous=None
        for key in group:
            file=folder/f"pairs-{key}.jsonl"
            if key=="replay":
                replay=read(file)
                require((replay["kind"],replay["seed"],replay["game"],replay["batch_games"])==
                        ("gene_screen_replay",36800004,0,1),"different replay")
                h,rows=replay["header"],replay["rows"]
            else:
                h,*rows=lines(file)
            expected=evidence[key]
            proxy=key.startswith("proxy-")
            seed=36810000 if proxy else 36800004
            priors=h["prior"]
            require(not h["screened"] and h["deployment_genome"] and h["target_mix"]=="culture"
                    and set(priors)=={0,1} and len(priors)==len(h["genes"]),"different readback field")
            require(h["build"]["commit"]==revision==expected["commit"] and not h["build"]["dirty"]
                    and h["build"]["binary_sha256"]==evidence["sha256"],"different readback program")
            genome="".join(str(int(p)) for p in priors)
            require(genome.count("1")==expected["on"]==(328 if key.startswith("default") else 832),
                    "different readback settings")
            require(len(rows)==6 and {r["seat"] for r in rows}==set(range(6)) and
                    all(r["seed"]==seed==expected["game"] and r["turn"]==expected["turn"] for r in rows),
                    "missing chair in a Culture replay")
            measured=[r for r in rows if r.get("genome")]
            require(len(measured)==expected["seats"]==(1 if proxy else 6)
                    and all(r["genome"]==genome and r["player_target"]=="culture" for r in measured),
                    "wrong Culture player")
            cleaned=[{k:v for k,v in row.items() if k not in {"secs","cpu_secs"}} for row in rows]
            require(expected["sha256"]==digest(cleaned) and (previous is None or cleaned==previous),
                    "readback changed the game")
            previous=cleaned


def check_supplements(ready):
    def run(folder,cmd,*args):
        return subprocess.check_output([sys.executable,"-I","-B",cmd,*args],cwd=folder,text=True)

    source={int(r["pr"]):r["revision"] for r in review_patches()}
    from replay_turn import cases
    for trial,total in (("theater",20),("housing",54),("charge",47)):
        for off in (False,True):
            _,indexed=cases(trial,off)
            require(len(indexed["control"])==total,"incomplete order records")
            if off:
                require(all(len({arm[k]["orders"] for arm in indexed.values()})==1
                            for k in indexed["control"]),"disabled orders diverged")
    fixture=EXP/"test-isolation"
    local=read(fixture/"unmodified.json")
    require({(v["threads"],v["sequence"]) for v in local}==
            {(n,i) for n in (1,8) for i in range(1,13)} and len(local)==24 and
            all(v["passed"]+len(v["failed"])==4 for v in local) and
            [v["threads"] for v in local if v["failed"]]==[8],"inconsistent unmodified trial")
    for option,collisions,failures in (("original",15,3),("isolated",0,0)):
        values=read(fixture/(option+".json"))
        require([v["sequence"] for v in values]==list(range(1,81)) and
                sum(v["duplicates"]>0 for v in values)==collisions and
                sum(not v["passed"] for v in values)==failures and
                all(v["passed"] or v["duplicates"]>0 for v in values),"different fixture result")
    native=EXP/"native-suite"
    if ready(native/"frames"/"receipt.json"):
        for receipt in sorted(native.glob("*/receipt.json")):
            case=receipt.parent.name
            s=read(receipt)
            trial=UNIT if case=="unit" else TRIALS[case]
            require(s["seed"]==812210000 and s["pr"]==trial.pr and s["revision"]==source[trial.pr]
                    and len(s["exe"])==64 and len(s["runs"])==2,"incorrect native soak")
            for name,record in zip(("sequential","simultaneous"),s["runs"]):
                raw=(receipt.parent/(name+".log")).read_bytes()
                require(record["structure"]==name and record["command"].endswith(
                        " soak --start-seed 812210000 --games 1 --turns 120 --players 6 --city-states 9 "
                        "--speed online --map continents --native-competitions --turn-structure "+name+" --jobs 1")
                        and hashlib.sha256(raw).hexdigest()==record["sha256"]
                        and raw.rstrip().endswith(b"1/1 games completed")
                        and (b"SIMUL " in raw)==(name=="simultaneous"),"incorrect soak record")
    speed=EXP/"performance"
    for n in ("7071","7079","7108"):
        summary=speed/n/"summary.txt"
        if ready(summary):
            require(run(speed,"verify.py",n).strip()==summary.read_text().strip(),
                    f"performance output changed in {n}")
    case=speed/"7108"/"fixture"
    if ready(case/"summary.txt"):
        require(run(case,"analyze.py").strip()==(case/"summary.txt").read_text().strip(),
                "solver workload changed")
    expansion=EXP/"expansion"
    if ready(expansion/"summary.json"):
        same(json.loads(run(expansion,"summarize.py")),read(expansion/"summary.json"),"expansion")
    if ready(expansion/"narrow.json"):
        same(json.loads(run(expansion,"narrow.py")),read(expansion/"narrow.json"),"quoted time savings")
    capture=EXP/"culture"
    if ready(capture/"readback"/"pair-results.json"):
        check_readback_pairs(capture/"readback")
    if ready(capture/"readback"/"science.json"):
        evidence=read(capture/"readback"/"science.json")
        require(evidence["source"]==TRIALS["theater"].control and
                (capture/"science-live.txt").read_text().splitlines()==
                (ROOT/"reproduce"/"science-live.txt").read_text().splitlines(),
                "different Science treatment list")
        for prefix,flag in [("control","legacy_header"),("test","corrected_header")]:
            setup=read(capture/"readback"/(prefix+"-science.json"))
            for tag in ("culture-defense-theater",TRIALS["theater"].gene,TRIALS["housing"].gene,
                        TRIALS["charge-risk"].gene):
                require(tag in setup["forced"] and tag in setup["treatments"] and
                        evidence["tags"][tag][flag],"unconfirmed switch "+tag)
        directory=capture/"readback"
        counts={r["arm"]:r for r in read(directory/"arm-counts.json")["data"]}
        official=read(directory/"official.json")["arms"]
        with (ROOT/"data"/"registry-update.csv").open() as source:
            registry={r["gene"]:bool(int(r["screenable"])) for r in csv.DictReader(source)}
        fixed={k for k in registry if not registry[k]}
        require(len(fixed)==35 and len(counts)==6,"changed live adapter coverage")
        for lane in ("science","culture","civvis","domination","religious","unforced"):
            old,new=[read(capture/"readback"/(k+"-"+lane+".json")) for k in ("control","test")]
            require(all(old[k]==new[k] for k in ("forced","ledger_withheld")),"different live settings")
            before,after=[set(x["treatments"]) for x in (old,new)]
            require(after<=before and len(before-after)==(0 if lane=="unforced" else 10),
                    "unexpected change to legacy header")
            if lane=="science":
                require(before-after==set(evidence["other_shadowed_versions"]),"different hidden versions")
            for file,key,label in [
                ("control","old","old_interpreted"),("test","archived_corrected","corrected_historical"),
                ("candidate","newer_ledger_same_arguments","later_defaults_same_args"),
                ("latest","newer_deploy","later_defaults_and_args")]:
                header=read(directory/(file+"-"+lane+".json"))
                names=set(header["treatments"])
                production=set(header.get("production_on",[]))
                require(len(names)==len(header["treatments"]) and fixed<=names and
                        names.isdisjoint(production) and len(production)==(0 if file=="control" else 5),
                        "inconsistent live name set for "+lane)
                enabled=(names-fixed)|production
                digest=hashlib.sha256("".join(g+"\n" for g in sorted(enabled)).encode()).hexdigest()
                require(enabled<=registry.keys() and counts[lane][label]==len(enabled) and
                        official[lane][key]==dict(on=len(enabled),sha256=digest),
                        "simulated settings differ from the live input in "+lane+" "+file)
        formal=read(capture/"readback"/"families.json")
        pairs=read(capture/"readback"/"switch-cases.json")
        names={t for tests in pairs for group in tests for t in group}
        require(len(formal)==119 and len(pairs)==1460 and len(names)==266 and
                names-{t for family in formal for t in family}=={"siege-is-progress-2","siege-is-progress-3"},
                "switch coverage changed")
    culture=capture/"culture"
    if ready(culture/"revised-summary.json"):
        with tempfile.TemporaryDirectory() as tmp:
            copy=Path(tmp)/"culture"
            shutil.copytree(culture,copy)
            for arm in ("candidate","revised"):
                (copy/(arm+"-summary.json")).unlink()
            run(copy,"analyze.py")
            for arm in ("candidate","revised"):
                file=arm+"-summary.json"
                same(read(copy/file),read(culture/file),file)


def deployment(h, trial):
    if trial.culture_only:
        baseline=set((ROOT/"reproduce"/"cards-deployed.txt").read_text().splitlines())
        require(len(baseline)==328,"unexpected Culture deployment")
    else:
        with (ROOT/"data"/"registry.csv").open() as f:
            baseline={r["gene"] for r in csv.DictReader(f) if r["deployment_list"]=="1"}
    require(trial.gene not in baseline,"off control would still enable the treatment")
    toggled=set(h["screened"])
    require(baseline<=set(h["genes"]),"deployment missing a default-on gene")
    for name,p in zip(h["genes"],h["prior"]):
        if name not in toggled:
            require(p==int(name in baseline),f"wrong background for {name}")


def check_pair(name,mode,paths,hashes):
    t=TRIALS[name]
    start,n=t.batch(mode)
    digests=[]
    for arm,file in zip(ARMS,paths):
        expected=getattr(t,arm)
        record=hashes[expected]
        header=next(lines(file))
        sha=record[program(mode)]
        require(len(sha)==64,"missing binary hash")
        digests.append(sha)
        if mode.startswith("race"):
            require(header["commit"]==expected,"wrong Science build")
            # These rehearsals are anchored to one historical list. The hash describes
            # the recorded treatments and may include stale version labels.
            a=header["arm"]
            absent=int(mode=="race-off")
            require((a["forced"],a["already_deployed"],a["refused"])==(540-absent,191,[]),
                    "unexpected Science settings")
            require((a["hash"]=="4edd6a554ce843e6")==bool(not absent),"unexpected Science readback")
        else:
            require(header["build"]["commit"]==expected and header["build"]["binary_sha256"]==sha,
                    "unexpected screen binary")
            deployment(header,t)
    require(digests[0]!=digests[1],"control and candidate share a binary")
    return paired(mode,paths,range(start,start+n),t.gene if mode=="screen" else None,t.culture_only)


def check_study():
    with (ROOT/"data"/"genes.csv").open() as f:
        rows=list(csv.DictReader(f))
    with (ROOT/"data"/"registry.csv").open() as f:
        registry=list(csv.DictReader(f))
    with (ROOT/"data"/"confirmation.csv").open() as f:
        next_batch=list(csv.DictReader(f))
    with (ROOT/"data"/"deity.csv").open() as f:
        played=list(csv.DictReader(f))
    counts=read(ROOT/"data"/"summary.json")
    require(len({r["gene"] for r in rows})==len(rows)==counts["genes"]==1194,"discovery coverage mismatch")
    require(sum(r["screenable"]=="1" for r in registry)==1213 and len(registry)==1248,"registry mismatch")
    require(sum(r["screen_flag"]=="negative" for r in rows)==20 and
            sum(r["screen_flag"]=="positive" for r in rows)==33,"screen flags mismatch")
    require(len(played)==len({g["tag"] for g in played})==200 and
            sum(int(g["win"]) for g in played)==33,"ledger outcome mismatch")
    signals=[r for r in next_batch if r["flag"]]
    covered=coverage(ROOT/"data")
    check_csv(ROOT/"data"/"coverage.csv",covered)
    for sign,n,enabled in [("positive",28,True),("negative",18,False)]:
        families=[r for r in covered if r["flag"]==sign]
        require(len(families)==n and all(bool(r[k])==enabled for r in families
                for k in ("original_default","revised_default")),"default family coverage changed")
    require(len(signals)==53 and sum(int(r["same_sign"]) for r in signals)==51 and
            sum(float(r["bonferroni_p"])<0.05 for r in signals)==15,"confirmation mismatch")
    second=read(ROOT/"data"/"repeat.json")
    both=paired_flags(ROOT/"data")
    check_csv(ROOT/"data"/"both-checks.csv",both)
    require(second["games"]==6575 and second["seats"]==39450 and
            sum(r["matches_both"] for r in both)==second["matching_both"]==49 and
            [r["gene"] for r in both if r["confirmed_both"]]==second["passing_both"]
            and len(second["passing_both"])==10,"second confirmation mismatch")
    final=coverage(ROOT/"data","repeat.csv")
    check_csv(ROOT/"data"/"repeat-coverage.csv",final)
    require(len(final)==46 and all(bool(r["revised_default"])==(r["flag"]=="positive")
            for r in final),"unexpected coverage in second confirmation")
    with (ROOT/"data"/"batches.csv").open() as f:
        batches=list(csv.DictReader(f))
    require(len(batches)==20 and sum(int(b["games"]) for b in batches)==64381,"batch mismatch")
    ranges=sorted((int(b["seed_first"]),int(b["seed_last"])) for b in batches+
                  [read(ROOT/"data"/"confirmation.json"),second])
    require(all(r[1]<s[0] for r,s in zip(ranges,ranges[1:])),"overlapping historical reports")


def verify_originals():
    """Check the optional local binary cache without running its programs."""
    programs={(getattr(t,arm),program(m)) for t in [*TRIALS.values(),UNIT,HOUSING_UPDATE]
              for arm in ARMS for m in ("race","screen") if t.batch(m)}
    require(len(programs)==17,"the measured binary set changed")
    for rev,name in sorted(programs):
        _,digest=original(rev,name)
        print(rev[:10],name,digest[:12])
    print("17 measured programs matched the local cache")
    from replay_turn import binary
    orders={rev for rev,entries in read(ROOT/"data"/"builds.json").items() if "civvis_orders" in entries}
    require(len(orders)==7,"missing order programs")
    for rev in sorted(orders):
        binary(rev)
    print("7 saved-turn programs matched the local cache")


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--available",action="store_true",help="check completed groups only during collection")
    p.add_argument("--check-cache",action="store_true",help="only check hashes of the optional local cache")
    a=p.parse_args()
    if a.check_cache:
        verify_originals()
        return
    def ready(file):
        if file.exists():
            return True
        require(a.available,"missing evidence file "+str(file))
        print("Pending",file.relative_to(ROOT))
        return False
    check_study()
    if ready(ROOT/"data"/"report-sources.csv") and not a.available:
        from reports import check_tables
        check_tables(check_csv,same)
    if ready(ROOT/"data"/"third.json"):
        from latest import assess
        update,values=assess()
        same(update,read(ROOT/"data"/"third.json"),"third report")
        check_csv(ROOT/"data"/"third.csv",values)
        latest_families=coverage(ROOT/"data","third.csv")
        check_csv(ROOT/"data"/"third-coverage.csv",latest_families)
        require(len(latest_families)==46 and all(bool(r["revised_default"])==(r["flag"]=="positive")
                for r in latest_families),"unexpected family coverage for #7152")
        print("Checked the third follow-up and",update["games_total"],"games in all 23 reports")
    if ready(ROOT/"data"/"registry-update.csv"):
        with (ROOT/"data"/"registry-update.csv").open(newline="") as f:
            latest=list(csv.DictReader(f))
        summary=outline(latest)
        record=read(ROOT/"data"/"registry-update.json")
        same(summary,{k:record[k] for k in summary})
        require(record["revision"]==RELEASE and record["publication_unchanged"] and not record["deleted"],
                "different publication")
        require(record["entries"]==1252 and record["continuous"]==1212 and record["deployed"]==334 and
                record["original_gaps"]==["reserve-garrisons-the-short-cities"],"different registry coverage")
        require(sorted(r["gene"] for r in record["probes"])==record["added"] and
                all(r["dirty"] and r["games"]==6 and r["on"]+r["off"]==36 for r in record["probes"]),
                "different short probe")
    if ready(ROOT/"data"/"startup.jsonl.gz"):
        states,groups=startup_tables()
        check_csv(ROOT/"data"/"startup.csv",states)
        same(groups,read(ROOT/"data"/"startup.json"))
        require(all(g[k]==g["games"] for g in groups.values() for k in ("forced","treatments","ledger_withheld")),
                "missing startup lists")
    if ready(ROOT/"data"/"spaceport-frames.jsonl.gz"):
        cities,choices=queue_data()
        check_csv(ROOT/"data"/"spaceport-choices.csv",cities)
        same(choices,read(ROOT/"data"/"spaceport-choices.json"))
        check_csv(ROOT/"data"/"race-progress.csv",stages(a.available))
    if ready(ROOT/"data"/"integration.csv"):
        for run in ("draft","final"):
            ready(ROOT/"data"/(run+"-checks.json"))
        integration=snapshot()
        check_csv(ROOT/"data"/"integration.csv",integration)
        if ready(ROOT/"data"/"main-checks.json"):
            check_main(read(ROOT/"data"/"main-checks.json"),integration)
            print("Checked main jobs on",sum(r["status"]=="merged" for r in integration),"squash commits")
    if ready(ROOT/"data"/"secondary.csv"):
        checks,summary=additional_signals(ROOT/"data")
        check_csv(ROOT/"data"/"secondary.csv",checks)
        same(summary,read(ROOT/"data"/"secondary.json"))
    review_patches()
    check_supplements(ready)
    same(weaknesses(),read(ROOT/"data"/"weaknesses.json"))
    if ready(EXP/"housing"/"later-growth.json"):
        choices,outcomes=later_growth()
        check_csv(EXP/"housing"/"later-growth.csv",choices)
        same(outcomes,read(EXP/"housing"/"later-growth.json"))
    if ready(FOLLOWUP/"summary.json"):
        revised_housing,maps,orders=housing_update()
        same(revised_housing,read(FOLLOWUP/"summary.json"))
        check_csv(FOLLOWUP/"maps.csv",maps)
        check_csv(FOLLOWUP/"orders.csv",orders)
    if ready(FOLLOWUP/"cities"/"summary.json"):
        same(city_audit(),read(FOLLOWUP/"cities"/"summary.json"))
    if ready(FOLLOWUP/"regression.json"):
        revised,rows=regression()
        same(revised,read(FOLLOWUP/"regression.json"))
        check_csv(FOLLOWUP/"regression.csv",rows)
    field,marks,design=field_data(ROOT/"data")
    same(field,read(ROOT/"data"/"field.json"))
    check_csv(ROOT/"data"/"milestones.csv",marks)
    check_csv(ROOT/"data"/"sample_sizes.csv",design)
    if ready(ROOT/"data"/"gap.csv"):
        with (ROOT/"data"/"leaders.csv").open() as f:
            rivals=list(csv.DictReader(f))
        with (ROOT/"data"/"deity.csv").open() as f:
            check_source(rivals,list(csv.DictReader(f)))
        check_csv(ROOT/"data"/"gap.csv",gap_summary(rivals,settings(ROOT/"data")))
        if ready(ROOT/"data"/"field-check.csv"):
            check_csv(ROOT/"data"/"field-check.csv",
                      field_comparison(ROOT/"data",EXP/"theater"/"race-control.jsonl.gz"))
        if ready(EXP/"field"/"faithful.jsonl.gz"):
            settings_rows,endings=alternate(EXP/"theater"/"race-control.jsonl.gz",EXP/"field"/"faithful.jsonl.gz")
            check_csv(EXP/"field"/"settings.csv",settings_rows)
            check_csv(EXP/"field"/"first-results.csv",endings)
    builds=read(ROOT/"data"/"builds.json")
    if ready(ROOT/"data"/"replays.csv"):
        check_csv(ROOT/"data"/"replays.csv",list(replay_rows()))
    checked=0
    for name,t in TRIALS.items():
        folder=EXP/name
        for mode in ("screen","off","race","race-off"):
            if not t.batch(mode) or (mode=="off" and name in SHARED_CONTROL):
                continue
            if not ready(folder/(mode+".json")):
                continue
            paths=[folder/f"{mode}-{arm}.jsonl.gz" for arm in ARMS]
            result,rows=check_pair(name,mode,paths,builds)
            same(result,read(folder/(mode+".json")),f"{name}.{mode}")
            check_csv(folder/(mode+".csv"),rows)
            print(name,mode,result["games"],"validated pairs")
            checked+=result["games"]
        if name in ("theater","housing","charge") and ready(folder/"native.json"):
            for arm in ARMS:
                data=lines(folder/f"{name}-{arm}-orders.jsonl")
                require({r["binary"] for r in data}=={builds[getattr(t,arm)]["civvis_orders"]},
                        "replay build mismatch")
            if name=="charge":
                summary,rows=check_builders(folder)
                same(summary,read(folder/"native.json"))
                check_csv(folder/"native.csv",rows)
            else:
                with tempfile.TemporaryDirectory() as tmp:
                    path=Path(tmp)/"result"
                    subprocess.run([sys.executable,str(ROOT/"compare_orders.py"),str(folder),name,
                                    "--out",str(path)],stdout=subprocess.DEVNULL,check=True)
                    same(read(path.with_suffix(".json")),read(folder/"native.json"))
                    require(path.with_suffix(".csv").read_text()==(folder/"native.csv").read_text(),
                            "replay CSV mismatch")
        if name=="frames":
            same(frame_summary(folder),read(folder/"diagnostic.json"))
        if name=="cards" and ready(folder/"diagnostic.json"):
            same(cards_summary(folder),read(folder/"diagnostic.json"))
        if name=="charge" and ready(folder/"diagnostic.json"):
            old=builder_records(folder/"builder-orders.csv")
            new=builder_records(folder/"builder-candidate.csv")
            same(compare_builders(old,new),read(folder/"diagnostic.json"))
    if ready(EXP/"unit"/"speed.json"):
        rows,result=quantify(EXP/"unit")
        for arm in ARMS:
            build=result["builds"][arm]
            require(build["commit"]==getattr(UNIT,arm) and build["binary_sha256"]==
                    builds[getattr(UNIT,arm)]["gene_screen"],"wrong preservation build")
        same(result,read(EXP/"unit"/"speed.json"))
        check_csv(EXP/"unit"/"speed.csv",rows)
        checked+=len(rows)
    if ready(EXP/"uncovered"/"exposure.csv"):
        rows=check_coverage(EXP/"uncovered"/"screen.jsonl.gz",ROOT/"data"/"registry.csv")
        check_csv(EXP/"uncovered"/"exposure.csv",rows)
        if ready(EXP/"uncovered"/"estimates.csv"):
            check_csv(EXP/"uncovered"/"estimates.csv",pilot(EXP/"uncovered",ROOT/"data"/"registry.csv",builds))
    release_file=EXP/"publication"/"estimates.csv"
    if ready(release_file):
        published=ROOT/"data"/"registry-update.csv"
        clean=pilot(release_file.parent,published,builds,True)
        check_csv(release_file,clean)
        if ready(EXP/"uncovered"/"estimates.csv"):
            with published.open() as f:
                present={r["gene"] for r in csv.DictReader(f) if r["screenable"]=="1"}
            with (EXP/"uncovered"/"estimates.csv").open() as f:
                initial=list(csv.DictReader(f))
            names={r["gene"] for r in initial+clean}
            for file in ("genes.csv","confirmation.csv","repeat.csv"):
                with (ROOT/"data"/file).open() as f:
                    names.update(r["gene"] for r in csv.DictReader(f) if r.get("next_pp",1))
            require(len(names)==1217 and names==present,"incomplete publication coverage")
            print("Checked",len(names),"variable entries at #7112")
            if (ROOT/"data"/"third.json").is_file():
                all_names=names|{p["gene"] for p in update["small_probes"]}
                with (ROOT/"data"/"registry-7152.csv").open() as f:
                    registry={r["gene"]:r for r in csv.DictReader(f) if int(r["screenable"])}
                gaps=set(update["no_standard_estimate"])
                force={g for g,row in registry.items() if int(row["now_forced"])}
                require(len(all_names)==update["variable"] and all_names==registry.keys() and
                        len(gaps)==5 and len(gaps&force)==3 and
                        gaps&force==gaps&{r["gene"] for r in clean} and gaps-force==set(update["added"]),
                        "latest registry has unchecked entries")
                print("Checked",len(all_names),"variable entries at #7152,",len(gaps),"with small samples only")
    cli=ROOT/"data"/"tool-checks.json"
    if ready(ROOT/"data"/"precision.csv"):
        check_csv(ROOT/"data"/"precision.csv",precision_table(EXP,a.available))
    if ready(ROOT/"data"/"splits.csv"):
        check_csv(ROOT/"data"/"splits.csv",partitions(EXP,a.available))
    if ready(ROOT/"data"/"seat-changes.csv"):
        check_csv(ROOT/"data"/"seat-changes.csv",seat_changes(EXP,a.available))
    if ready(ROOT/"data"/"seeds.csv"):
        check_csv(ROOT/"data"/"seeds.csv",seed_table(a.available))
    if ready(ROOT/"data"/"standard.csv") and ready(ROOT/"data"/"trajectories.csv"):
        stock,curves=profiles(a.available)
        check_csv(ROOT/"data"/"standard.csv",stock)
        check_csv(ROOT/"data"/"trajectories.csv",curves)
    if ready(cli):
        checks=crosscheck(a.available)
        same(checks,read(cli),"revision tool")
        print("Replayed",len(checks["runs"]),"independent CLI checks")
    folder=EXP/"removals"
    if ready(folder/"summary.csv") and ready(folder/"housing.jsonl.gz"):
        summary=[]
        for key in CONCERNS:
            result,rows=contrast(EXP/"theater"/"race-control.jsonl.gz",folder/(key+".jsonl.gz"),key)
            same(result,read(folder/(key+".json")),key)
            check_csv(folder/(key+".csv"),rows)
            summary.append(summary_row(result,key))
        check_csv(folder/"summary.csv",summary)
        print("Checked",len(summary),"removals on shared controls")
    if not a.available:
        require((ROOT/"FINDINGS.md").read_text()==assemble(),"out of date results brief")
    if (ROOT/"SHA256SUMS").exists():
        for line in (ROOT/"SHA256SUMS").read_text().splitlines():
            digest,rel=line.split("  ",1)
            path=(ROOT/rel).resolve()
            require(path.is_relative_to(ROOT) and hashlib.sha256(path.read_bytes()).hexdigest()==digest,
                    "file digest mismatch in "+rel)
    print("Historical and available trial checks passed." if a.available else "All checks passed.",
          checked,"map pairs across the main comparisons and controls.")


if __name__=="__main__":
    main()
