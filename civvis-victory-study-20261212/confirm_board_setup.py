import os
from pathlib import Path
d=Path(os.environ['D'])
p=d/'board_extend.py'
x=p.read_text()
x=x.replace("science='every-pad-holds","science='boost-unlock-research one-capped-city-calls-engineering plus_boost-unlock-research+one-capped-city-calls-engineering spaceport-surplus-veto every-pad-holds")
p.write_text(x)
p=d/'board_export.py'
x=p.read_text()
x=x.replace('d = Path(__file__).resolve().parent\n','''d = Path(__file__).resolve().parent
arm_root = d / "arms"
comparison = None
''')
x=x.replace("with (d/'boards.csv').open", "with (d/('confirm-boards.csv' if comparison else 'boards.csv')).open")
x=x.replace(" p.add_argument('--sample'",''' p.add_argument('--confirm',action='store_true',help='Use the independent check build and policy inputs')
 p.add_argument('--sample\''''.replace("'--sample\\'","'--sample'"))
x=x.replace(' if args.sample:recs=', ''' if args.confirm:
  comparison=json.loads((d/'paired/confirm/protocol.json').read_bytes())['design']
  env['CIVVIS_COMMIT']=comparison['source']
  arm_root=d/'arms'/comparison['source']
  recs=[r for r in recs if r['lane'] in comparison['variants']]
 if args.sample:recs=''')
x=x.replace(" (out/'replay_boards.py').write_text(script)",''' script=script.replace("p=d/'arms'/lane/name","p=arm_root/lane/name")
 script=script.replace("return common+groups[lane]", "if comparison:return ['base',comparison['variants'][lane]['name']]\\n return common+groups[lane]")
 (out/'replay_boards.py').write_text(script)''')
p.write_text(x)
p=d/'evidence/audit.py'
s=p.read_text().replace('def report_boards():','def report_boards(confirmation=False):').replace('    groups = defaultdict(list)\n    source = set()','''    if confirmation:
        spec=load(ROOT / "paired/confirm/protocol.json")["design"]
        selected={tag:r for tag,r in selected.items() if r["lane"] in spec["variants"]}
        print("Independent confirmation policies on the same historical decisions")
    groups = defaultdict(list)
    source = set()''').replace('for row in table("boards.csv"):','for row in table("confirm-boards.csv" if confirmation else "boards.csv"):')
s=s.replace('        report_boards()','''        report_boards()
    if (ROOT/"confirm-boards.csv").exists():
        report_boards(True)''')
p.write_text(s)
