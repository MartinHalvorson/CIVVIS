from six_runs import *

def make_saved(label):
 ref=specs('pinned',label)
 s=dict(ref,cmd=[str(root/'cross')]+ref['cmd'][1:],sha=digest(root/'cross'))
 assert json.loads(sp.check_output(s['cmd']+['--arm'],stderr=sp.PIPE))==ref['arm']
 where=root/'plans/saved'/label
 where.mkdir(exist_ok=True,parents=True)
 store(where/'arm.json',s)

def test(label):
 ref=specs('saved',label)
 cmd=ref['cmd'].copy()
 cmd[cmd.index('--label')+1]='untouched'
 dest=root/('load-replay-'+label+'.jsonl')
 env=dict(os.environ,TRIAL_READ_START=str(root/'boards-modern'),CIVVIS_COMMIT=base_sha)
 if not dest.exists():
  with (root/'load-replay.log').open('ab')as out:
   sp.run(cmd+['--out',str(dest),'--seeds','61129001','--jobs','1'],stdout=out,stderr=out,check=True,env=env)
 x=read(dest)
 expected=read(root/('restore-replay-'+label+'.jsonl'))
 assert x['arm']==expected['arm'] and x['arm']['label']=='untouched'
 assert gameplay(x)==gameplay(expected),(label,[(k,str(x[k])[:30],str(v)[:30]) for k,v in expected.items() if x[k]!=v])
 print('identical after save and load',label,gameplay(x),flush=True)

if __name__=='__main__':
 assert (root/'old-cast.jsonl').read_bytes()==(root/'oldbynew.jsonl').read_bytes()
 assert (root/'old-cast.jsonl').read_bytes()==(root/'old-start.jsonl').read_bytes()
 files=sorted((root/'boards-old').glob('*.json'))
 assert len(files)==68 and all(f.read_bytes()==(root/'boards-oldbynew'/f.name).read_bytes()for f in files)
 print('All 68 opening states serialize identically in both engines',flush=True)
 order=['before','after','add18']
 for label in order: make_saved(label)
 for label in order[:2]:test(label)
 os.environ['TRIAL_READ_START']=str(root/'boards-old')
 for sample,(first,n)in samples.items():
  size=12 if n==48 else 10
  for i in range(0,n,size):
   seq=order[:]
   random.Random(first+i+5).shuffle(seq)
   for name in seq:run('saved',name,sample,first+i,min(n-i,size),2)
