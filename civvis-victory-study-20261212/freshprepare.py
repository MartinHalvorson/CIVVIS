"""Prepare a paired comparison on a specific recent main. No writes to the checkout."""
from package_study import *
import argparse
import lane_force as lf
from victory_gene_recovery import replacements

c=Path(os.environ['C'])
assert c.name==read_id if (read_id:=(c/'ready').read_text().strip()) else False
assert lf.LANE_FORCE_DIR.resolve().is_relative_to((c/'source').resolve())
latest=read(c/'flag-audit.json')
common=lf.parse((c/'source/deploy/live-force-on.txt').read_text())
def policy(lane,spec):
 current=common+lf.additions(lf.read(lane),common)[0]
 defaults=set(read(c/'arms'/lane/'deployment/arm.json')['active'])
 denied=set(spec.get('drop',[]))
 force=set(spec.get('add',[]))
 replace=set(spec.get('replace',[]))
 assert not denied & (force|replace)
 raw=[t for t in current if t not in denied]
 raw+=sorted(force-set(raw))
 add,minus=replacements(raw,defaults,replace)
 if denied:minus=sorted(set(minus)|(defaults&denied))
 assert len(add)==len(set(add)) and not set(add)&set(minus)
 return add,minus
def prepare(lane,spec,validate=True):
 label=spec['name']
 assert re.fullmatch('[A-Za-z0-9_+-]+',label)
 p=c/'arms'/lane/label
 p.mkdir(exist_ok=True,parents=True)
 args=['--strict-arm','--victory',lane,'--label',label]
 for flag,tags in zip(('with','without'),policy(lane,spec)):
  path=p/(flag+'.txt')
  if tags:
   text='\n'.join(tags)+'\n'
   if path.exists():assert path.read_text()==text
   else:path.write_text(text)
   args+=['--'+flag,str(path)]
  else:assert not path.exists()
 ref=latest[lane]['base']
 raw=json.loads(subprocess.check_output([c/'flags',*args,'--arm'],stderr=subprocess.PIPE))
 man=raw['reported'];assert not man['refused']
 if validate:
  actual=json.loads(subprocess.check_output([c/'race',*args,'--arm'],stderr=subprocess.PIPE))
  assert actual==man,(label,lane)
 if (p/'arm.json').exists():assert read(p/'arm.json')==man
 else:dump_json(p/'arm.json',man)
 fields={t for t,y,z in raw['activation']if y}
 want=set(spec.get('add',[]))|set(spec.get('replace',[]))
 absent=set(spec.get('drop',[]))
 assert want<=fields,(lane,label,'not activated',sorted(want-fields))
 assert not absent&fields,(lane,label,'failure withholding',sorted(absent&fields))
 switched={lf.family(t) for t in spec.get('replace',[])}
 assert {t for t in fields if lf.family(t) in switched}==set(spec.get('replace',[]))
 add=sorted(fields-set(ref['on']));drop=sorted(set(ref['on'])-fields)
 assert (not add and not drop)==(label=='base'),(lane,label,add,drop)
 if label=='base':assert man['hash']==ref['hash']
 info=dict(label=label,hash=man['hash'],enabled=add,disabled=drop,
           report_only=sorted(set(man['active'])-fields),extra=sorted(fields-set(man['active'])))
 print(lane,label,'+',len(add),'-',len(drop),man['hash'],flush=True)
 return info

def confirm(registered,validate):
 text=read(Path(registered))
 assert text['source']==c.name
 assert text['stage'] in ['confirm','validate','replica','all','immortal','dry']
 assert validate==(text['stage']!='dry')
 assert text['n']>0 and text['block']>0 and text['first']>=121300000
 info={}
 for lane,spec in text['variants'].items():
  assert lane in ('science','culture')
  info[lane]=[prepare(lane,a,validate)for a in [dict(name='base'),spec]]
 if validate:
  if text.get('secondary'):
   assert set(text['secondary'])==set(info) and text['stage']=='confirm'
   prior=read(c/'transfer/protocol.json')
   assert prior['sha256']==full(c/'race') and prior['probe_sha256']==full(c/'flags')
   for lane,pol in text['secondary'].items():
    assert pol in prior['design']['variants'][lane] and pol['name']=='resolved'
    assert prior['fields'][lane][0]==info[lane][0]
    [field]=[f for f in prior['fields'][lane] if f['label']=='resolved']
    assert field['hash']==read(c/'arms'/lane/'resolved'/'arm.json')['hash']
    info[lane].append(field)
  dest=c/text['stage']
  dest.mkdir(exist_ok=True)
  manifest=dict(design=text,fields=info,sha256=full(c/'race'),probe_sha256=full(c/'flags'))
  if (dest/'protocol.json').exists():assert read(dest/'protocol.json')==manifest
  else:dump_json(dest/'protocol.json',manifest)
 return info
if __name__=='__main__':
 confirm(sys.argv[1],'dry'not in sys.argv[2:])
