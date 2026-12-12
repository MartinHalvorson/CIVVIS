from pathlib import Path
import os
d=Path(os.environ['D'])
e=d/'evidence'
p=d/'package_study.py'
text=p.read_text()
old="   spec={k:v for k,v in armdata.items()if k!='arm'}\n"
new=old+"""   spec['inputs_sha256']={t:full(out/t)for t in spec['cmd'] if t.endswith('.txt')}
"""
assert text.count(old)==1
p.write_text(text.replace(old,new))
p=e/'audit.py'
text=p.read_text()
i=text.index('    for path in sorted((ROOT / "paired")')
j=text.index('            ref = "pre"',i)
new='''    import replay_games

    binaries=load(ROOT/"binaries.json")
    stages={"history":"history","equivalence":"release","pilot":"release","early":"early"}
    earlier=set()
    held=set()
    for path in sorted((ROOT / "paired").glob("*/index.json")):
        stage=path.parent.name
        index=load(path)
        prereg=path.parent/"protocol.json"
        if prereg.exists():
            record=load(prereg)
            spec=record["design"]
            assert stage==spec["stage"]
            assert set(index)=={l+"/"+name for l,x in spec["variants"].items()for name in ("base",x["name"])}
            for lane,arms in record["fields"].items():
                assert [x["label"]for x in arms]==["base",spec["variants"][lane]["name"]]
                assert not arms[0]["enabled"]and not arms[0]["disabled"]
                assert arms[1]["enabled"] or arms[1]["disabled"]
                for x in arms:
                    job=index[lane+"/"+x["label"]]
                    assert job["sha"]==record["sha256"]and job["commit"]==spec["source"]and job["arm_hash"]==x["hash"]
                    assert job["first"]==spec["first"]and job["games"]==spec["n"]
        else:
            assert stage in stages
        for arm,spec in sorted(index.items()):
            data=path.parent/(arm+".jsonl")
            lane,name=arm.split("/")
            folder,params,manifest,rows=replay_games.get(stage,lane,name)
            assert params==spec
            if not prereg.exists():
                assert spec["sha"]==binaries[stages[stage]]
            (held if stage=="confirm"else earlier).update(rows.keys())
            assert spec["stage"]==stage and spec["lane"]==lane and spec["arm_hash"]==manifest["hash"]
            assert not manifest["refused"]
            assert set(spec["inputs_sha256"])=={t for t in spec["cmd"]if t.endswith(".txt")}
            for t,h in spec["inputs_sha256"].items():
                assert hashlib.sha256((ROOT/t).read_bytes()).hexdigest()==h
                assert (ROOT/t).parent==folder
            assert len(rows)==spec["games"]
            assert sorted(rows)==list(range(spec["first"],spec["last"]+1))
            assert all(r["arm"]["hash"]==spec["arm_hash"] and r["arm"]["label"]==name and r["arm"]["victory"]==lane for r in rows.values())
            if "cpu_blocks" in spec:
                assert sorted(rows)==sorted(s for block in spec["cpu_blocks"]for s in block["seeds"])
                assert math.isclose(spec["cpu_seconds"],sum(block["seconds"]for block in spec["cpu_blocks"]))
            if stage!="early":
                study.check(rows)
            else:
                assert all(r["quick_stop"]==125 and r["turn_end"]<=125 and
                           (r["turn_end"]==125 or r["first_victory"]or r["eliminated"])for r in rows.values())
'''
text=text[:i]+new+text[j:]
text=text.replace('assert all(r["quick_stop"] == 125 for r in [*rows.values(), *control.values()])','assert all(r["civs"]==control[s]["civs"] and all(r[k]==control[s][k]for k in study.SETTINGS)for s,r in rows.items())')
text=text.replace('pace = report["metrics"][metric]','pace = report["metrics"].get(metric,{"n":0})')
text=text.replace('round(pace["delta"], 2), "n", pace["n"])','round(pace.get("delta",math.nan),2),"n",pace["n"])\n    assert not held & earlier')
text=text.replace('    report_bridge()','    if (ROOT/"followup").is_dir():\n        import followup\n        followup.report()\n    report_bridge()')
text+='''    if (ROOT/"replica/index.json").is_file():
        import replica
        replica.report()
    if (ROOT/"sequences").is_dir():
        import sequences
        sequences.report()
'''
p.write_text(text)
p=e/'tournament.py'
t=p.read_text()
t=t.replace('        increments = []\n','        increments = []\n        scored=set(sorted(games)[3:] if arm in ("priorBoth","priorLate") else games)\n')
t=t.replace('                increments.append(len(differences))','                if seed in scored:\n                    increments.append(len(differences))')
t=t.replace('print(arm, len(games), Counter(r["victory"] for r in games.values()),','print(arm, len(scored), Counter(games[s]["victory"]for s in scored),')
t=t.replace('"added per seat", round(statistics.fmean(increments), 2)','"added per seat", round(statistics.fmean(increments), 2)if increments else None')
p.write_text(t)
