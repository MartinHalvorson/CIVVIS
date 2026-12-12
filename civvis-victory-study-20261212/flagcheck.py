from native import *
def probe(lane,name):
 p=d/'arms'/lane/name
 mk=json.loads((p/'arm.json').read_bytes())
 cmd=[str(d/'flags'),'--victory',lane,'--strict-arm','--label',name,'--arm']
 for flag in ['with','without']:
  if (p/(flag+'.txt')).exists():cmd+=['--'+flag,str(p/(flag+'.txt'))]
 res=sp.check_output(cmd,stderr=sp.PIPE)
 t=json.loads(res)
 assert t['reported']==mk,(lane,name)
 real=set(g for g,v,w in t['activation'] if v)
 report=set(mk['active'])
 mismatch=[g for g,v,w in t['activation'] if v!=w]
 return dict(on=sorted(real),report_only=sorted(report-real),extra=sorted(real-report),base_mismatch=sorted(mismatch))
def summarize(names):
 data={}
 for lane in ['science','culture']:
  root=d/'arms'/lane
  arms=names or ['base']+sorted([p.parent.name for p in root.glob('*/arm.json')if p.parent.name!='base'])
  base=probe(lane,'base')
  on=set(base['on'])
  print(lane,'base',len(on),len(base['extra']),len(base['report_only']),base['report_only'][:30],base['extra'][:30],'base fields mismatch',base['base_mismatch'][:15])
  sub={}
  for name in arms:
   if not (root/name/'arm.json').exists(): continue
   t=base if name=='base' else probe(lane,name)
   t.update(plus=sorted(set(t['on'])-on),minus=sorted(on-set(t['on'])))
   sub[name]=t
   if name in ('base','full','defaults','firstReview','earlyArts','cutCore','science-victory-drive','withdraw','pre','post','middle','support','risk')or names:
    print(lane,name,'field off',','.join(t['report_only'])[:135],'+',len(t['plus']),'-',len(t['minus']),','.join(t['minus'])[:115],flush=True)
  data[lane]=sub
 if not names:
  path=d/'flag-audit.json'
  path.with_suffix('.tmp').write_text(json.dumps(data,sort_keys=True,indent=1)+'\n')
  path.with_suffix('.tmp').replace(path)
if __name__=='__main__':summarize(sys.argv[1:])
