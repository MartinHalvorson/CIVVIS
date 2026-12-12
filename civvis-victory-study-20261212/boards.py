"""Probe a prefix of a recorded native decision log. Never send orders."""
from native import *
import random, csv, argparse
from concurrent.futures import ThreadPoolExecutor
groups={'science':'science-victory-drive trimEcon clock space swap_settler-brake-counts-the-wanderer'.split(),
        'culture':'culture-deck-seats-the-great-person-cards cutCore earlyArts culture-cold-war-window culture-seat-monuments-2'.split()}
common=('base full defaults firstReview risk support withdraw '
        'swap_never-an-empty-queue-3 swap_naval-recon wonder-adjacent-sites-2 '
        'swap_research-building-catchup swap_pingala-follows-research-2 '
        'early-cities-keep-their-distance industry-before-the-army-2 '
        'laneFields positiveFields quietFields seat_policy-deck-hysteresis '
        'seat_builder-before-the-army-2').split()
groups['culture'].extend(['seat_culture-seat-theater-first-2','seat_culture-seat-monuments-2'])
groups['science'].extend(['seat_science-victory-drive','no_chemistry-before-the-rocket','no_rocketry-before-the-landing'])
groups['culture'].extend(['culture-denial-heist','band-plays-the-stage-at-hand'])
groups['science'].extend('ranked noRanked rotation no_campus-claims-the-free-slot-2 swap_campus-claims-the-free-slot no_deterrence-trusts-a-friend no_engineering-for-capped-fresh-water plus_boost-unlock-research+one-capped-city-calls-engineering+first-launch-keeps-research boost-unlock-research one-capped-city-calls-engineering plus_boost-unlock-research+one-capped-city-calls-engineering spaceport-surplus-veto every-pad-holds-its-queue city-target-meets-the-map chase-every-boost science-multiplier-payoff no_campus-before-the-army-2+campus-claims-the-free-slot-2'.split())
groups['culture'].extend('ranked noRanked rotation no_campus-claims-the-free-slot-2 swap_campus-claims-the-free-slot no_deterrence-trusts-a-friend swap_parity-upgrades-before-it-buys-3 legacyArts culturePair lane-culture-spending'.split())
sha_cache=None
def get_profiles(lane):
 return common+groups[lane]
def prep():
 m=json.loads((d/'marks.json').read_bytes())
 mp=json.loads((d/'event_paths.json').read_bytes())
 recs=[]
 for lane in groups:
  rows=sorted([r for r in m if r['lane']==lane and r['cohort']=='T11 restored' and r['mask']=='--' and len(r['seg'])==1],key=lambda r:r['seg'][0])
  for i,r in enumerate(rows,1):
   seg=r['seg'][0]; p='runs/'+seg+'/events.jsonl.gz'
   _,blob=mp[p]
   recs.append(dict(tag=seg,lane=lane,idx=i,blob=blob))
 text=canon(recs)+'\n'
 path=d/'board-selection.json'
 if path.exists():assert path.read_text()==text
 else:path.write_text(text)
def fetch(rec):
 data=sp.check_output(['git','cat-file','blob',rec['blob']],env=dict(env,GIT_NO_LAZY_FETCH='1'))
 return gzip.GzipFile(fileobj=io.BytesIO(data))
def profile(out):
 return out['orders'],out.get('decision',{}).get('native_actions',[])
def compare(before,after):
 def diff(a,b):
  diff=dict(eq=a==b,ordered_hash=digest(canon(b).encode())[:16],total=len(b))
  if a!=b:
   ca=Counter(map(canon,a));cb=Counter(map(canon,b))
   diff['minus']=list(map(json.loads,(ca-cb).elements()))
   diff['plus']=list(map(json.loads,(cb-ca).elements()))
  diff['changed']=bool(diff.get('minus') or diff.get('plus'))
  return diff
 return dict(zip(('orders','actions'),(diff(a,b) for a,b in zip(before,after))))
def run(rec):
 tag=rec['tag'];lane=rec['lane'];idx=rec['idx']
 path=output/(tag+'.json')
 names=get_profiles(lane)
 records=json.loads(path.read_bytes()) if path.exists() else []
 assert all(q['build']==sha_cache for q in records)
 if records and records[-1].get('done') and all(set(names)<=set(r['profile']) for r in records):
  return
 with tempfile.TemporaryDirectory(dir=d)as tmp:
  f=Path(tmp)/'events.jsonl'
  with fetch(rec) as inp,f.open('wb')as out:
   def dump():
    for l in inp:out.write(l);yield l
   for pos,marker in enumerate(snapshots(dump(),lane)):
    out.flush()
    start=time.monotonic()
    if pos<len(records):
     result=records[pos]; assert result['marker']==marker
     if set(names)<=set(result['profile']):continue
    else:
     result=dict(source=rec,marker=marker,build=sha_cache,profile={})
     records.append(result)
    data=result['profile']
    base=profile(orders(f.parent,marker['turn'],lane,'base'))
    if 'base'in data:assert data['base']==compare(base,base)
    data['base']=compare(base,base)
    if idx%4==1:
     rep=profile(orders(f.parent,marker['turn'],lane,'base'))
     data['repeat']=compare(base,rep)
    for arm in names[1:]:
     if arm in data:continue
     q=profile(orders(f.parent,marker['turn'],lane,arm))
     data[arm]=compare(base,q)
    path.with_suffix('.tmp').write_text(canon(records)+'\n')
    path.with_suffix('.tmp').replace(path)
    print(time.strftime('%H:%M:%S',time.gmtime()),lane,idx,marker['name'],marker['turn'],round(time.monotonic()-start,1),','.join(k for k,v in data.items() if v['orders']['changed']),flush=True)
  if records:
   records[-1]['done']=True
   path.write_text(canon(records)+'\n')
def summary():
 for lane in groups:
  rows=[r for p in sorted(output.glob('*.json')) for r in json.loads(p.read_bytes()) if r['source']['lane']==lane]
  print(lane,len({r['source']['tag'] for r in rows}),len(rows),Counter(r['marker']['name']for r in rows))
  for name in get_profiles(lane)+['repeat']:
   rr=[q for q in rows if name in q['profile']]
   oo=[q for q in rr if q['profile'][name]['orders']['changed']]
   kinds=Counter(a['kind']for q in oo for a in q['profile'][name]['orders']['plus'])
   print(name,len(rr),len(oo),sum(not r['profile'][name]['orders']['eq']for r in rr),sum(r['profile'][name]['actions']['changed'] for r in rr),len(set(r['source']['tag']for r in oo)),dict(kinds.most_common(4)),flush=True)
if __name__=='__main__':
 p=argparse.ArgumentParser()
 p.add_argument('mode',choices=['prep','run','smoke','summary'])
 p.add_argument('--jobs',type=int,default=2)
 p.add_argument('--dir',default='boards')
 args=p.parse_args()
 output=d/args.dir
 output.mkdir(exist_ok=True)
 if args.mode=='prep':
  prep();sys.exit()
 if args.mode=='summary':
  summary();sys.exit()
 sha_cache=digest(brain.read_bytes())
 recs=json.loads((d/'board-selection.json').read_bytes())
 if args.mode=='smoke':recs=[r for r in recs if r['idx']==1]
 random.Random(121888).shuffle(recs)
 with ThreadPoolExecutor(max_workers=args.jobs) as pool:list(pool.map(run,recs))
 summary()
