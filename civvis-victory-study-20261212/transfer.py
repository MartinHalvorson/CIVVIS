"""Check direct restorations on the newer source and their own unused maps."""
from fresh_run import make,read,write,simulate,sha
from freshprepare import prepare,c,d
from datetime import datetime,timezone
from package_study import full
import random,sys,json
from reconfirm import resolution
policies={'science':['full','resolved'],'culture':['full','resolved','culture-deck-seats-the-great-person-cards']}
p=c/'transfer'/'protocol.json'
def configure(dry):
 tests=read(d/'flag-audit.json')
 fields={}
 changes={}
 for lane,names in policies.items():
  fields[lane]=[prepare(lane,dict(name='base'),not dry)]
  changes[lane]=[]
  for key in names:
   if key=='resolved':
    got=resolution(lane,not dry)
    rule=dict(name=key,add=got['enabled'],drop=got['disabled'])
   else:
    x=tests[lane][key]
    rule=dict(name=key,add=sorted(x['plus']),drop=sorted(x['minus']))
    got=prepare(lane,rule,not dry)
    if key=='full':
     rule.update(requested_add=rule['add'],requested_drop=rule['drop'])
     rule['add']=sorted(set(rule['add'])-{'settler-brake-counts-the-wanderer'})
     rule['drop']=sorted(rule['drop']+['industry-before-the-army-3'])
    assert got['enabled']==rule['add'] and got['disabled']==rule['drop'],(got,rule)
   fields[lane].append(got)
   changes[lane].append(rule)
 if dry:return
 p.parent.mkdir(exist_ok=True)
 spec=dict(source=c.name,first=121290000,n=128,block=16,stage='transfer',variants=changes,
  reason='Check the two full returns, the resolved field sets and the revised Culture card policy on separate maps. Excluded from primary candidate selection.',
  at=read(p)['design']['at'] if p.exists() else datetime.now(timezone.utc).isoformat(timespec='seconds'))
 write(p,json.dumps(dict(design=spec,fields=fields,sha256=sha(),probe_sha256=full(c/'flags')),indent=1)+'\n')
def run(lane,jobs):
 x=read(p)
 spec=x['design']
 assert spec['source']==c.name and x['sha256']==sha() and spec['stage']=='transfer'
 names=['base']+policies[lane]
 for tag,f in zip(names,x['fields'][lane],strict=True):
  assert make(lane,tag).hash==f['hash']
 for i in range(0,spec['n'],spec['block']):
  seq=names.copy()
  random.Random(spec['first']+i).shuffle(seq)
  for name in seq:
   adjust=c/('transfer-'+lane+'.jobs')
   if adjust.exists():jobs=int(adjust.read_text().strip())
   simulate(lane,name,'transfer',spec['first']+i,spec['block'],jobs)
if sys.argv[1] in ('dry','register'):configure(sys.argv[1]=='dry')
else:run(sys.argv[1],int(sys.argv[2]))
