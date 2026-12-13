from pathlib import Path
import os
d=Path(os.environ['D'])/'evidence'
rev=(d.parent/'stock-id').read_text().strip()
def edit(name,before,after,n=1):
 f=d/(name+'.py');a=f.read_text(); assert a.count(before)==n,(name,before,a.count(before));f.write_text(a.replace(before,after))
edit('audit','    bridge = set()','    bridge = set()\n    stock = set()')
edit('audit','("bridge", "confirm")','("bridge", "confirm", "stock")',2)
edit('audit','''                    assert spec["role"] == "primary" and spec["n"] == 2560
                    assert spec["source"] == earlier_design["primary_source"]
                    assert spec["earlier_source"] == earlier_design["source"]
                    assert spec["choice_at"] == earlier_design["at"] <= spec["at"]
                    assert spec["n"] == earlier_design["primary_n"]
                    assert spec["test"] == earlier_design["primary_test"]''','''                    assert spec["choice_at"] == earlier_design["at"] <= spec["at"]
                    if stage == "stock":
                        assert spec["role"] == "stock" and spec["n"] == earlier_design["n"]
                        assert spec["source"] == "'''+rev+'''"
                        assert spec["choice_at"] <= spec["planned_at"] <= spec["at"]
                        for key in ("primary_source", "primary_n"):
                            assert spec[key] == earlier_design[key]
                    else:
                        assert spec["role"] == "primary" and spec["n"] == 2560
                        assert spec["source"] == earlier_design["primary_source"]
                        assert spec["earlier_source"] == earlier_design["source"]
                        assert spec["n"] == earlier_design["primary_n"]
                        assert spec["test"] == earlier_design["primary_test"]''')
edit('audit','                else transfer\n                if stage == "transfer"','                else stock\n                if stage == "stock"\n                else transfer\n                if stage == "transfer"')
edit('audit','    if held:\n        assert held ==','    if stock:\n        assert stock == bridge\n    if held:\n        assert held ==')
edit('audit','stage = "transfer" if confirmation == "bridge" else "confirm"','stage = "transfer" if confirmation == "bridge" else confirmation')
edit('resolution','on both dates','across revisions')
edit('resolution','6de84ad3c19c9d54e5391015c9a1bc8051b586f0")','6de84ad3c19c9d54e5391015c9a1bc8051b586f0", "'+rev+'")')
edit('outcomes','"bridge": 4,','"stock": 4, "bridge": 4,')
for file,count in [('outcomes',2),('reach',1),('cost',1),('calibration',1)]:
 edit(file,'"bridge", "confirm"','"bridge", "confirm", "stock"',count)
edit('replay_boards','if comparison["role"] == "primary":','if comparison["role"] in ("primary","stock"):')
edit('replay_boards','''        table = (
            "bridge-boards.csv"
            if comparison["role"] == "bridge"
            else "confirm-boards.csv"
        )''','''        stage = "confirm" if comparison["role"] == "primary" else comparison["role"]
        table = stage+"-boards.csv"''')
edit('replay_boards','    args = p.parse_args()','''    p.add_argument("--stock",action="store_true",help="Use the deployment with the Monopolies fix")
    args = p.parse_args()''')
edit('replay_boards','''    if args.confirm or args.bridge:
        assert not (args.confirm and args.bridge)
        stage = "bridge" if args.bridge else "confirm"''','''    chosen=[s for s in ("bridge","confirm","stock") if getattr(args,s)]
    if chosen:
        [stage] = chosen''')
edit('bridge','across the two later builds','across the later builds')
edit('bridge','''    earlier, newer = [''','''    for first, second in (("bridge", "confirm"), ("confirm", "stock")):
        if (ROOT / second / "index.json").is_file():
            compare(first, second)


def compare(first, second):
    print("Same maps on", first, "and", second)
    earlier, newer = [''')
edit('bridge','for stage in ("bridge", "confirm")','for stage in (first, second)',2)
edit('bridge','''    assert earlier["variants"] == newer["variants"] and earlier["n"] == 288
    seeds = range(earlier["first"], earlier["first"] + earlier["n"])''','''    assert earlier["variants"] == newer["variants"]
    assert earlier["first"] == newer["first"] and {earlier["n"],newer["n"]} == {288,2560}
    seeds = range(earlier["first"], earlier["first"] + 288)''')
edit('bridge','''            assert left == right and set(a) == set(seeds) and set(a) < set(b)''','''            assert left == right and set(a) & set(b) == set(seeds)''')
edit('bridge','"same seeds, earlier then primary, assigned wins"','"same seeds, assigned wins in time order"')
