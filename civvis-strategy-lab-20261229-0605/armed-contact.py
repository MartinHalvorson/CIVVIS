"""Condition on an observed first-contact time, not a subsequent war or defeat."""
import json,runpy,sys,os,math,collections as C
from pairs import LAB,summary
names=sys.argv[1:];sys.argv=sys.argv[:1]
engine=runpy.run_path(str(LAB/'armed-audit.py'))
def meet(r):return sorted((q['rival'],q['turn']) for q in r.get('rival_contacts',[])if q['turn']<20)
def group(rows):
 n=len(rows);z=dict(n=n,wins=[sum(a['win']for a,b,h in rows),sum(b['win']for a,b,h in rows)],gains=sum(b['win']and not a['win']for a,b,h in rows),losses=sum(a['win']and not b['win']for a,b,h in rows))
 z['pp']=summary([100*(b['win']-a['win']) for a,b,h in rows])
 for t in (60,80,100):
  pairs=[(a['trace'][t],b['trace'][t])for a,b,h in rows if t in a['trace']and t in b['trace']]
  def held(u):return int(bool(u['alive']and u['cities']))
  z[f'held{t}']=summary([100*(held(y)-held(x))for x,y in pairs])
  for f in ['cities','military','production','science','techs','civics']:z[f'{f}{t}']=summary([y[f]-x[f]for x,y in pairs])
 return z
def describe(a):
 z=a['pp'];return f"{a['wins'][0]}→{a['wins'][1]}/{a['n']} {z['mean']:+.2f}±{z['se']:.2f} held60 {a['held60']['mean']:+.2f}"
for name in names:
 rows=list(engine['gen'](name));m=[a['seed']for a,b,h in rows if meet(a)!=meet(b) or a['trace'][10]!=b['trace'][10]]
 if m:print(name,'mismatch',len(m),m[:3]);continue
 out={'by_block':{},'source':name}
 for block in ['all']+sorted({h for a,b,h in rows}):
  q=[r for r in rows if block=='all'or r[2]==block]
  x=group([r for r in q if not meet(r[0])]);y=group([r for r in q if meet(r[0])])
  d=x['pp']['mean']-y['pp']['mean'];se=math.hypot(x['pp']['se'],y['pp']['se'])
  out['by_block'][block]=dict(no=x,yes=y,gap=d,se=se)
  print(name,block,describe(x),'met',describe(y),'gap',f'{d:+.2f}±{se:.2f}')
 (LAB/(name+'.contact.json')).write_text(json.dumps(out,indent=1)+'\n')
