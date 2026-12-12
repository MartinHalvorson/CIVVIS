from package_study import *
import shutil
def project():
 native=(d/'native.py').read_text()
 boards=(d/'boards.py').read_text()
 pack=(d/'boardpack.py').read_text()
 script='''"""Replay native orders offline from ledger blobs, one prefix per selected board."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import csv
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import random
import subprocess as sp
import tempfile
import time

d = Path(__file__).resolve().parent
arm_root = d / "arms"
comparison = None

'''
 script+=native[native.index('def digest'):native.index('def smoke')].replace("brain=Path(os.getenv('DECIDER',str(d/'decider')))\n",'')
 script+=boards[boards.index('groups='):boards.index('def prep')]
 script+=boards[boards.index('def fetch'):boards.index('def summary')].replace('TemporaryDirectory(dir=d)','TemporaryDirectory(dir=output)')
 script+=pack[pack.index('def board_row'):pack.index('def get_all')]
 script+="""
def signature(row):
 return row['game'],row['marker'],row['arm']

def verify(records):
 with (d/('confirm-boards.csv' if comparison else 'boards.csv')).open(newline='') as f:
  expected = {signature(r):r for r in csv.DictReader(f)}
 seen=set()
 for rec in records:
  src=output/(rec['tag']+'.json')
  for r in json.loads(src.read_bytes()):
   for arm in r['profile']:
    row = board_row(r,arm)
    key = signature(row)
    assert key not in seen
    seen.add(key)
    for k,v in row.items():
     assert str(v)==expected[key][k],(key,k,v,expected[key][k])
 assert seen=={k for k in expected if k[0] in {r['tag']for r in records}}
 print("Matched", len(seen), "decider observations")

if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument('--decider',type=Path,required=True)
 p.add_argument('--out',type=Path,required=True)
 p.add_argument('--jobs',type=int,default=2)
 p.add_argument('--confirm',action='store_true',help='Use the independent check build and policy inputs')
 p.add_argument('--sample',action='store_true',help='Just the first game of each lane')
 args=p.parse_args()
 brain=args.decider.resolve()
 output=args.out
 output.mkdir(exist_ok=True,parents=True)
 sha_cache=digest(brain.read_bytes())
 recs=json.loads((d/'board-selection.json').read_bytes())
 if args.confirm:
  comparison=json.loads((d/'paired/confirm/protocol.json').read_bytes())['design']
  env['CIVVIS_COMMIT']=comparison['source']
  arm_root=d/'arms'/comparison['source']
  recs=[r for r in recs if r['lane'] in comparison['variants']]
 if args.sample:recs=[r for r in recs if r['idx']==1]
 random.Random(121888).shuffle(recs)
 with ThreadPoolExecutor(max_workers=args.jobs) as pool:list(pool.map(run,recs))
 verify(recs)
"""
 script=script.replace("cities=len(x['cities']))","cities=len(x['cities']), government=x.get('government') or '',slots=x.get('policy_slots',-1),conservation=int('CIVIC_CONSERVATION' in civics),cold=int('CIVIC_COLD_WAR' in civics),humanism=int('CIVIC_HUMANISM' in civics),engineering=int('TECH_ENGINEERING' in techs))")
 assert 'slots=x.get(' in script
 script=script.replace("p=d/'arms'/lane/name","p=arm_root/lane/name")
 script=script.replace("return common+groups[lane]", "if comparison:return ['base',comparison['variants'][lane]['name']]\n return common+groups[lane]")
 (out/'replay_boards.py').write_text(script)
 for path in ['replay_boards.py','flaggen.py']:
  sp=[str(d/'formatters/bin/ruff'),'format','--no-cache',str(out/path)]
  subprocess.run(sp,check=True)
 shutil.copyfile(d/'board-selection.json',out/'board-selection.json')
if __name__=='__main__':
 project()
