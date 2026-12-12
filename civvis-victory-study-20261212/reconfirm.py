"""Read back real fields for the historical lists and current residual bundle."""
from freshprepare import *
import shutil

def resolution(lane,validate):
 arg='release' if validate else 'preview2'
 directory=c/'cli-tests'/arg
 root=directory/lane
 older=c/'cli-tests/preview2'/lane
 report=read(directory/(lane+'.json'))
 assert report==read(older.with_suffix('.json'))
 diagnostic={}
 for label in ('pre','middle','post','full'):
  z='resolved' if label=='full' else label
  args=['--victory',lane,'--label',z,'--strict-arm']
  if label=='full':
   store=c/'arms'/lane/z
   store.mkdir(exist_ok=True)
  for name in ('with','without'):
   path=root/label/(name+'.txt')
   if not path.exists():
    assert not (older/label/path.name).exists()
    continue
   assert (older/label/path.name).read_bytes()==path.read_bytes()
   if label=='full':
    chosen=store/path.name
    if chosen.exists():assert chosen.read_bytes()==path.read_bytes()
    else:shutil.copyfile(path,chosen)
    path=chosen
   args+=['--'+name,str(path)]
  raw=json.loads(subprocess.check_output([c/'flags',*args,'--arm'],stderr=subprocess.PIPE))
  active=sorted(t for t,y,b in raw['activation'] if y)
  probe=raw['reported']
  assert dict(probe,label=label)==read(root/label/'arm.json')
  assert not probe['refused']
  if validate:
   truth=json.loads(subprocess.check_output([c/'race',*args,'--arm'],stderr=subprocess.PIPE))
   assert truth==probe
  if label=='full':
   if (store/'arm.json').exists():assert read(store/'arm.json')==probe
   else:dump_json(store/'arm.json',probe)
  diagnostic[label]=dict(on=active,hash=probe['hash'],reported_only=sorted(set(probe['active'])-set(active)),extra=sorted(set(active)-set(probe['active'])))
  print(lane,label,'reported and on',len(probe['active']),len(active),'only',diagnostic[label]['reported_only'])
 cur=set(latest[lane]['base']['on'])
 x=diagnostic['full']
 plus=sorted(set(x['on'])-cur)
 minus=sorted(cur-set(x['on']))
 old=read(d/'flag-audit.json')[lane]
 before=set(old['pre']['on'])-set(old['post']['on'])
 replay=set(diagnostic['pre']['on'])-set(diagnostic['post']['on'])
 print('missing',len(plus),'cleared',minus,flush=True)
 assert plus==sorted(before-cur)==sorted(replay-cur)==report['missing']
 assert minus==report['displaced']
 dest=c/'arms'/lane/'resolution.json'
 if dest.exists():assert read(dest)==diagnostic
 else:dump_json(dest,diagnostic)
 return dict(label='resolved',hash=x['hash'],enabled=plus,disabled=minus,report_only=x['reported_only'],extra=x['extra'])

if __name__=='__main__':
 for lane in ('science','culture'):print(resolution(lane,False))
