import json,gzip,collections
from pathlib import Path
def closes(tag):
 for l in gzip.open(tag+'.gz'):
  if b'"kind": "deal_closed"' in l:
   a=json.loads(l)
   if a.get('direction')=='sell' and (a.get('sent')or a.get('finished')):yield a
for g in ['dev','check']:
 path=Path(g+'-candidate.json')
 if not path.is_file():continue
 d=json.load(open(path))
 by=collections.defaultdict(list);seen=[]
 for x in d['changes']:
  if x['drop']:by[x['tag']].append(x)
 print(g,len(d['changes']),len(by))
 print('kinds',collections.Counter((x['frame']==0,tuple(r['kind'] for r in x['drop']))for x in d['changes']))
 for tag,changes in by.items():
  closed=list(closes(tag))
  for x in changes:
   for o in x['drop']:
    for a in closed:
     if x['turn']==a['turn']and a.get('gave','').split('=')[0]==o['verb'].split(';')[0].split('=')[0]:
      seen.append(dict(tag=tag,idx=x['idx'],t=x['turn'],verb=o['verb'],gave=a.get('gave'),worth=a['worth'],sent=a.get('sent')))
 print('matches',len(seen),sum(x['worth'] for x in seen),seen[:2])
 Path('sales-'+g+'.json').write_text(json.dumps(seen,indent=2))
