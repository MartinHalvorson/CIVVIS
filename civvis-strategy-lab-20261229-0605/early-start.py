from pairs import LAB,summary,digest
from pathlib import Path
import json,math,sys,collections as C
def read(p):return json.loads(p.read_text())
def comparegroups(rows):
 def summ(r):
  x=summary([100*(z['test']-z['base'])for z in r]);x.update(nbase=sum(x['base']for x in r),ntest=sum(x['test']for x in r))
  return x
 hi=summ([z for z in rows if z['quick']]);lo=summ([z for z in rows if not z['quick']]);diff=hi['mean']-lo['mean'];se=math.hypot(hi['se'],lo['se'])
 print('  fast',hi['n'],hi['nbase'],'to',hi['ntest'],'%+.1f ±%.1f'%(hi['mean'],hi['se']),'other',lo['n'],lo['nbase'],'to',lo['ntest'],'%+.1f ±%.1f'%(lo['mean'],lo['se']),'difference %+.1f ±%.1f'%(diff,se))
 return dict(fast=hi,other=lo,diff=diff,se=se)
results={}
for tag in (sys.argv[1:] or ['feud-science','iz-science']):
 print(tag);pairs={};root=LAB/tag;m=read(root/'manifest.json');p=read(LAB/(tag+'.paired.json'));all_rows=[];blocks=[]
 def readgames(f):
  assert digest(f)==p['hashes'][Path(f).name]
  return {g['seed']:g for g in map(json.loads,open(f)) if g['kind']=='game'}
 for block in m['confirm_runs']:
  a=readgames(block['baseline_jsonl']);b=readgames(block['arms'][0]['jsonl']);rows=[]
  assert a.keys()==b.keys() and len(a)==block['games']
  for k,x in a.items():
   y=b[k];early=lambda g:{z['turn']:z for z in g['trace'] if z['turn']<=20}
   assert early(x)==early(y) and 20 in early(x),(tag,k)
   pairs[k]=(x,y);s=early(x)[20]
   rows.append(dict(seed=k,quick=s['cities']>=3 and s['production']>=35,base=x['win'],test=y['win']))
  blocks.append(comparegroups(rows));all_rows.extend(rows)
 z=next(iter(p['by_tag'].values()))
 assert sum(x['base']for x in all_rows)==z['base_wins'] and sum(x['test']for x in all_rows)==z['arm_wins']
 results[tag]=dict(blocks=blocks,pooled=comparegroups(all_rows),mechanisms={})
 if tag.startswith('iz-'):
  def awarded(g,project,t):return int(g.get('project_turns',{}).get(project,999)<=t)*100
  def metric(pr,op):
   x=[(op(a),op(b))for a,b in pr];d=[b-a for a,b in x if a!=None and b!=None]
   return summary(d)
  for quick in (True,False):
   group=[pairs[u['seed']] for u in all_rows if u['quick']==quick]
   m={k:metric(group,lambda q:next((v.get(k) for v in q['trace'] if v['turn']==100),None))for k in ('production','science','population','districts','cities','culture','amenity_balance','techs')}
   m.update({k+'_'+str(t):metric(group,lambda q:awarded(q,k,t)) for k,t in [('launch_earth_satellite',130),('exoplanet_expedition',150),('exoplanet_expedition',250)]})
   print(' ',quick,*['%s %+.1f ±%.1f'%(k[:5],m[k]['mean'],m[k]['se'])for k in ['production','science','districts','launch_earth_satellite_130','exoplanet_expedition_150','exoplanet_expedition_250']])
   results[tag]['mechanisms'][str(quick)]=m
(LAB/('early-start-'+sys.argv[1]+'.json' if sys.argv[1:]else 'early-start.json')).write_text(json.dumps(results,indent=1)+'\n')
