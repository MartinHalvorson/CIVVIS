from pathlib import Path
import json,os,collections,statistics
from statistics import median
lab=Path(os.environ['LAB'])
cohort=json.loads((lab/'cohort.json').read_text())
def read(path):
 return {int(k):v[0] for k,v in json.loads(path.read_text()).items()}
def scan(d):
 row=d['game']['row'];path=lab/'turns'/(row['tag']+'.json')
 if not path.exists():return
 a=read(path)
 def first(f):return next((t for t,b in a.items() if f(b)),None)
 def civic(c):return first(lambda b:c in b['civics'])
 def tech(c):return first(lambda b:c in b['techs'])
 def building(c):return first(lambda b:any(c in city['buildings'] for city in b['cities']))
 def district(c):return first(lambda b:any(c in city['districts'] for city in b['cities']))
 feudal=civic('feudalism');offered=first(lambda b:'feudalism' in b['can'])
 p=first(lambda b:b['pantheon'] not in [None,'','-1','NONE']);public=civic('civil_engineering')
 flags=dict(game=row['tag'],lane=row['target'],civ=row['civ'][13:],win=row['outcome']=='win',reach=max(a),political=civic('political_philosophy'),defensive=civic('defensive_tactics'),rec=civic('recorded_history'),divine=civic('divine_right'),mon=civic('exploration'),feudal=feudal,offered=offered,delay=feudal-offered if feudal and offered else None,serf=first(lambda b:'serfdom' in b['policies']),public=public,libs=building('library'),univ=building('university'),camp=district('campus'),comm=district('commercial_hub'),market=building('market'),currency=tech('currency'),appr=tech('apprenticeship'),edu=tech('education'),ind=tech('industrialization'),pantheon=p)
 gp=[b for b in a.values() if p and b['turn']>p and 'god_king' in b['policies']]
 flags['postgod']=len(gp)
 flags['postblocked']=sum('urban_planning' not in b['policies'] and 'urban_planning' in b['available_policies'] for b in gp)
 flags['postslots']=sum(bool(set(b['available_policies']).difference(b['policies']) & {'colonization','ilkum','urban_planning','natural_philosophy','caravansaries','serfdom','land_surveyors'}) for b in gp)
 bs=[]; seen=set()
 for t,b in a.items():
  for i,ch,x,y in b['builders']:
   if i in seen:continue
   seen.add(i)
   if ch is None or ch<3:continue
   prev=a.get(t-1,{})
   c=next((c for c in prev.get('cities',[]) if c['x']==x and c['y']==y),None)
   status=('before' if not offered or t<=offered else 'waiting' if not feudal or t<=feudal else 'after' if not public or t<=public else 'late')
   bs.append((t,ch,status,c and c.get('producing')=='UNIT_BUILDER',bool(set(prev.get('policies',[])) & {'serfdom','public_works'})))
 flags['bs']=bs
 flags['missed']=sum(1 for t,ch,stage,_,_ in bs if stage=='waiting' and ch in [3,4])
 flags['queue']=sum(c.get('producing')=='UNIT_BUILDER' for t,b in a.items() if offered and t>=offered and (not feudal or t<feudal) for c in b['cities'])
 if 100 in a:
  b=a[100]
  for k in ('library','university','bank','market','lighthouse','monument','granary','water_mill','walls','workshop'):
   flags[k]=sum(k in c['buildings'] for c in b['cities'])
  flags['pops']=[c['pop'] for c in b['cities']]
  flags['notcamp']=[(c['pop'],c['districts'],c['producing'],'DISTRICT_CAMPUS' in c['menu']) for c in b['cities'] if not {'campus','seowon','observatory'}.intersection(c['districts'])]
  flags['sci']=b['science']
  flags['food_routes']=sum(r['yields']['food']>0 for r in b['trade_routes'])
 flags['civicpath']=[(t,k) for t,b in a.items() if t<=min((feudal or 110),110) for k in b['civics'] if k not in a.get(t-1,{}).get('civics',[])]
 return flags
def main():
 f=[r for d in cohort if (r:=scan(d))]
 (lab/'findings.json').write_text(json.dumps(f,indent=1))
 for lane in ['science','diplomatic','religious','culture','all']:
  a=[v for v in f if v['lane']==lane or lane=='all']
  print(lane,len(a),[(k,round(median(vals),1),len(vals)) for k in ('political','offered','feudal','delay','serf','postgod','postblocked','queue','missed') if (vals:=[b[k] for b in a if b[k]!=None])])
  print(collections.Counter((stage,'extra' if ch>=5 else 'regular') for b in a for t,ch,stage,c,p in b['bs'] if t<=110))
 for b in f:
  if b['lane']!='science':continue
  print(b['civ'],b['game'], ' '.join(str(b.get(k)) for k in ['political','defensive','offered','divine','feudal','serf','postgod','postblocked','queue','missed','library','university','bank','market','food_routes']))
  print(' waves',[(t,ch,stage) for t,ch,stage,_,_ in b['bs'] if t<110])
  print(' gaps',b.get('notcamp'))
if __name__=='__main__':main()
