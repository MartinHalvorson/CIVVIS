from pathlib import Path
import os
d=Path(os.environ['D'])
e=d/'evidence'
def edit(p,x,y,times=1):
 s=p.read_text()
 assert s.count(x)==times,(p,x,s.count(x))
 p.write_text(s.replace(x,y))
a=e/'audit.py'
edit(a,'    held = set()','    held = set()\n    bridge = set()')
edit(a,'            assert stage == spec["stage"]','            recorded_stage = "confirm" if stage == "bridge" else stage\n            assert recorded_stage == spec["stage"]')
s=a.read_text()
i=s.index('                assert stage == "confirm"')
j=s.index('            assert set(index) == {',i)
s=s[:i]+'''                assert stage in ("bridge", "confirm")
                assert set(spec["secondary"]) == set(spec["variants"])
                choices = {}
                for lane, v in spec["variants"].items():
                    secondary = spec["secondary"][lane]
                    assert secondary["name"] == "resolved"
                    choices[lane] = [v, secondary]
                if stage == "bridge":
                    assert spec["role"]=="bridge" and spec["n"]==288
                    direct = load(ROOT / "paired/transfer/protocol.json")
                    assert direct["sha256"]==record["sha256"]
                    for lane in choices:
                        assert spec["secondary"][lane] in direct["design"]["variants"][lane]
                        assert direct["fields"][lane][0] == record["fields"][lane][0]
                        assert record["fields"][lane][2] in direct["fields"][lane]
                else:
                    earlier_design=load(ROOT / "paired/bridge/protocol.json")["design"]
                    assert spec["role"]=="primary" and spec["n"]==2560
                    assert spec["source"]==earlier_design["primary_source"]
                    assert spec["earlier_source"]==earlier_design["source"]
                    assert spec["choice_at"] == earlier_design["at"] <= spec["at"]
                    assert spec["n"]==earlier_design["primary_n"]
                    assert spec["test"]==earlier_design["primary_test"]
                    for key in ("variants","first","reason","block"):
                        assert spec[key]==earlier_design[key]
''' +s[j:]
a.write_text(s)
edit(a,'            if stage == "confirm":\n                import datetime','            if stage == "bridge":\n                import datetime')
edit(a,'                else transfer\n                if stage == "transfer"','                else bridge\n                if stage == "bridge"\n                else transfer\n                if stage == "transfer"')
edit(a,'                spec["stage"] == stage','                spec["stage"] == ("confirm" if stage == "bridge" else stage)')
edit(a,'    assert not held & earlier and not transfer & (earlier | held)','''    assert not (held|bridge) & earlier and not transfer & (earlier | held | bridge)
    if bridge:
        assert bridge == set(range(121300000,121300288))
    if held:
        assert held == set(range(121300000,121302560))
        assert bridge < held''')
edit(a,'def report_boards(confirmation=False):','def report_boards(confirmation=None):')
edit(a,'spec = load(ROOT / "paired/confirm/protocol.json")["design"]','spec = load(ROOT / "paired" / confirmation / "protocol.json")["design"]')
edit(a,'        print("Independent confirmation policies on the same historical decisions")','        print(confirmation, "policies on the same historical decisions")')
edit(a,'table("confirm-boards.csv" if confirmation else "boards.csv")','table(confirmation+"-boards.csv" if confirmation else "boards.csv")')
edit(a,'        direct = load(ROOT / "paired/transfer/protocol.json")\n        assert direct','        stage = "transfer" if confirmation=="bridge" else "confirm"\n        direct = load(ROOT / "paired"/stage/"protocol.json")\n        assert direct')
edit(a,'    if (ROOT / "confirm-boards.csv").exists():\n        report_boards(True)','    for variant in ("bridge","confirm"):\n        if (ROOT / (variant+"-boards.csv")).exists():\n            report_boards(variant)')
r=e/'replay_boards.py'
edit(r,'        direct = ["full", "resolved"]','        if comparison["role"] == "primary":\n            return ["base",comparison["variants"][lane]["name"],"resolved"]\n        direct = ["full", "resolved"]')
edit(r,'    with (d / ("confirm-boards.csv" if comparison else "boards.csv")).open(','''    table = "boards.csv"
    if comparison:
        table = "bridge-boards.csv" if comparison["role"]=="bridge" else "confirm-boards.csv"
    with (d / table).open(''')
edit(r,'    args = p.parse_args()','    p.add_argument("--bridge", action="store_true",help="Use the earlier build on the overlapping maps")\n    args = p.parse_args()')
edit(r,'    if args.confirm:\n        comparison = json.loads((d / "paired/confirm/protocol.json").read_bytes())','    if args.confirm or args.bridge:\n        assert not (args.confirm and args.bridge)\n        stage="bridge" if args.bridge else "confirm"\n        comparison = json.loads((d / "paired"/stage/"protocol.json").read_bytes())')
edit(d/'fresh_boards.py',"dump_csv(out/'confirm-boards.csv',rows)","prefix='bridge' if n.comparison['role']=='bridge' else 'confirm'\ndump_csv(out/(prefix+'-boards.csv'),rows)")
edit(d/'fresh_boards.py',"out/'confirm-decider.json'","out/(prefix+'-decider.json')")
edit(e/'outcomes.py','"confirm": 4','"bridge":4, "confirm": 4')
edit(e/'outcomes.py','"transfer", "confirm"','"transfer", "bridge", "confirm"',2)
edit(e/'reach.py','"transfer", "confirm"','"transfer", "bridge", "confirm"')
edit(e/'calibration.py','"pilot", "confirm"','"pilot", "bridge", "confirm"')
edit(e/'cost.py','("transfer", "confirm")','("transfer", "bridge", "confirm")')
edit(e/'cost.py','if stage == "confirm":','if stage == "bridge":')
edit(e/'resolution.py','def report():\n    latest = HERE / "arms" / REV','''def report():
    for rev in (REV,"6de84ad3c19c9d54e5391015c9a1bc8051b586f0"):
        if (HERE / "arms"/rev/"science/resolution.json").exists():
            print("Resolving the November lists with",rev)
            check(rev)


def check(revision):
    latest = HERE / "arms" / revision''')
edit(e/'resolution.py','assert data["commit"] == REV','assert data["commit"] == revision')
