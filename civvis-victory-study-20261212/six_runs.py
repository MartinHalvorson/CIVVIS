"""Repeat the price of the same three rosters after pinning six commonly changed flags."""
from legacyrun import *
from legacy_evidence import flags
import hashlib
def make(name):
 ref=specs('modern',name)
 source=specs('old',name)
 a=set(flags('old',source)['on']);b=set(flags('modern',ref)['on'])
 assert a-b=={'first-granary-reserve-3','battle-planner-3'}
 assert b-a=={'opportunistic-war','solvency-first-trade-slot','strategic-wonders','first-granary-reserve'}
 s=ref.copy()
 s['cmd']=[str(root/'six')]+ref['cmd'][1:]
 s['sha']=digest(root/'six')
 manifest=json.loads(sp.check_output(s['cmd']+['--arm'],stderr=sp.PIPE))
 assert manifest==ref['arm'] and manifest['active']==source['arm']['active']
 probe=json.loads(sp.check_output([root/'six_flags']+s['cmd'][1:]+['--arm'],stderr=sp.PIPE))
 actual={t for t,x,y in probe['activation']if x}
 assert probe['reported']==manifest
 assert actual==a,(sorted(actual-a),sorted(a-actual))
 assert sorted(t for t,x,y in probe['activation']if x!=y)==flags('old',source)['base_mismatch']
 folder=root/'plans/pinned'/name
 folder.mkdir(exist_ok=True,parents=True)
 store(folder/'arm.json',s)
 print('same reported and actual fields as November',name,len(actual),flush=True)
def gameplay(r):
 return hashlib.sha256(json.dumps({k:v for k,v in r.items() if k not in ['arm','secs']},sort_keys=True,separators=(',',':')).encode()).hexdigest()
def control(name):
 s=specs('pinned',name)
 command=s['cmd'].copy()
 command[command.index('--label')+1]='untouched'
 seed=61129001
 expected=next(json.loads(t)for t in (root/'replication/modern'/(name+'.jsonl')).read_text().splitlines()if json.loads(t)['seed']==seed)
 dest=root/('restore-replay-'+name+'.jsonl')
 if not dest.exists():
  with (root/'recheck.log').open('ab') as f:sp.run(command+['--out',str(dest),'--seeds',str(seed),'--jobs','1'],env=dict(os.environ,CIVVIS_COMMIT=base_sha),stdout=f,stderr=f,check=True)
 got=read(dest)
 assert got['arm']['label']=='untouched' and got['arm']['hash']==expected['arm']['hash']
 assert gameplay(expected)==gameplay(got)
 print("untouched replay",name,seed,gameplay(got),flush=True)
def play():
 order=['before','after','add18']
 for name in order:make(name)
 for name in order[:2]:control(name)
 for sample,(first,n)in samples.items():
  size=12 if n==48 else 10
  for i in range(0,n,size):
   seq=order[:]
   if i:random.Random(first+i).shuffle(seq)
   for name in seq:run('pinned',name,sample,first+i,min(n-i,size),2)
if __name__=='__main__':play()
