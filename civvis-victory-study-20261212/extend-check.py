from pathlib import Path
import os
e=Path(os.environ['D'])/'evidence'
f=e/'resolution.py'
a='\n\ndef check(revision):'
s=f.read_text()
assert s.count(a)==1
f.write_text(s.replace(a,'''
    if (HERE/"readback.json").is_file():
        readback()


def readback():
    info=load(HERE/"readback.json")
    rev=info["source"]
    assert load(HERE/"builds.json")["readback"]["source"]==rev
    print("Checking switch availability at integration",rev)
    check(rev)
    plan=load(HERE/"paired/confirm/protocol.json")["design"]
    assert info["primary"]==plan["source"]
    folder=HERE/"arms"/rev
    change=load(folder/"change.json")
    assert change["probe"]==info["probe"]
    assert info["versions"].keys()==plan["variants"].keys()
    for lane,v in plan["variants"].items():
        current=folder/lane
        actual=load(current/"resolution.json")["plan"]
        control=set(load(current/"base/arm.json")["active"])|set(change[lane]["extra"])
        assert not change[lane]["reported_only"]
        assert [r["label"]for r in info["versions"][lane]]==["base",v["name"],"resolved"]
        for r in info["versions"][lane]:
            name=r["label"]
            arm=load(current/name/"arm.json")
            assert r["hash"]==arm["hash"] and not arm["refused"]
            active=(set(arm["active"])-set(r["report_only"]))|set(r["extra"])
            assert sorted(active-control)==r["enabled"]
            assert sorted(control-active)==r["disabled"]
            if name=="resolved":
                assert r["enabled"]==actual["missing"] and r["disabled"]==actual["displaced"]
            elif name==v["name"]:
                assert r["enabled"]==v["add"] and r["disabled"]==v["drop"]
                print(lane,"one-field readback",r["enabled"],r["disabled"])
            else:
                assert control==active
'''+a))
f=e/'README.md';s=f.read_text();a='The early diagnostic ends at t125.'
assert s.count(a)==1
s=s.replace(a,'''The early diagnostic ends at t125.''')
a='## Rules removed from the source'
assert s.count(a)==1
f.write_text(s.replace(a,'''### What still changes on the integrated checkout?

`readback.json` describes a switch check on the base used at integration.
For this one check apply `integrated-probe.diff` to that base and build
`science_race` with the CI profile. Use the inputs in
`arms/<revision>/<lane>/<label>/`. Inspect the reported treatments with
`--arm` and compare the separate field readback as in `resolution.py`.
The executable and diagnostic field reader are recorded separately.
This check uses the same two individual changes and an updated resolved
list. It adds no games to the study.

'''+a))
