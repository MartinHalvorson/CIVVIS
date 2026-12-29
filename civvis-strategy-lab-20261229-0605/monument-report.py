"""One-rule removal, paired estimates against live Science. Never condition the win estimate on reaching a milestone."""
from pairs import LAB,digest,summary
from pathlib import Path
from collections import Counter
from statistics import mean
import json,sys
def read(p):return json.loads(p.read_text())
def namekey(t,m):return m+'_'+str(t)
tag='science-seat-monuments'
def collect(n):
 m=read(LAB/n/'manifest.json'); d=read(LAB/(n+'.paired.json'));x=d['by_tag'][tag]
 assert not x['added'] and x['removed']==[tag] and d['seat_bonus']==2
 def games(f):
  assert digest(f)==d['hashes'][Path(f).name]
  return {g['seed']:g for g in map(json.loads,open(f))if g['kind']=='game'}
 def stats(g):
  assert g['player_target'].lower()=='science'
  a={t['turn']:t for t in g['trace']};row={'win':100*g['win'],'scienceWin':100*(g['win'] and g['victory'].lower()=='science')}
  for p in ['launch_earth_satellite','exoplanet_expedition']:
   row[p]=100*(p in g.get('project_turns',{}))
  for t in (40,60,80,100):
   row[namekey(t,'observed')]=int(t in a)
   for field in ['culture','civics','science','techs','cities','military','production','population','districts','walled','domestic']:
    row[namekey(t,field)]=a.get(t,{}).get(field)
  return row
 def group(ll):
  table={}
  for k in ll[0][0]:
   r=[(a[k],b[k])for a,b in ll if a[k] is not None and b[k] is not None]
   v=summary([b-a for a,b in r]);v.update(a=mean(a for a,b in r),b=mean(b for a,b in r));table[k]=v
  return table
 ll=[];blocks=[];loss=[Counter(),Counter()]
 for block in m.get('confirm_runs',[m]):
  a=games(block['baseline_jsonl']);b=games(next(i for i in block['arms']if i['tag']==tag)['jsonl'])
  assert a.keys()==b.keys()
  for i,arm in enumerate([a,b]):
   loss[i].update(g['victory']for g in arm.values()if not g['win'])
  both=[(stats(a[s]),stats(b[s])) for s in a]
  blocks.append(group(both));ll+=both
 res=group(ll)
 assert abs(res['win']['mean']-x['win_pp']['mean'])<1.e-7
 print(n,'losses',*map(dict,loss))
 for key in ['culture_60','civics_60','walled_60','science_60','culture_100','science_100','techs_100','production_100','domestic_100','launch_earth_satellite','exoplanet_expedition','scienceWin','win']:
  r=res[key];print(key,r['n'],'%.2f -> %.2f (%+.2f +/- %.2f)'%(r['a'],r['b'],r['mean'],r['se']),(' blocks '+', '.join('%+.2f'%b[key]['mean']for b in blocks) if len(blocks)>1 else ''))
 (LAB/(n+'.monuments.json')).write_text(json.dumps(dict(tag=tag,hash=digest(LAB/(n+'.paired.json')),blocks=blocks,summary=res,loss=loss),indent=1)+'\n')
for n in sys.argv[1:]:collect(n)
