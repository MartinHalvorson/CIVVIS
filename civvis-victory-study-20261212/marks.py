from ledger_study import *
from collections import Counter
def load_marks(r):
 paths=[d/'telemetry'/k for k in r['seg']]
 if any(not path.exists() for path in paths):return None
 segs=[json.loads(path.read_bytes())for path in paths]
 maps={}
 known={}
 bands={}
 concerts={}
 # Follow the last recording of a turn when resuming an earlier save.
 last=0
 for s in reversed(segs):
  if s['turns']:
   last=max(map(int,s['turns']));break
 source={int(t):i for i,s in enumerate(segs)for t in s['turns'] if int(t)<=last}
 for i,s in enumerate(segs):
  maps.update({int(k):v for k,v in s['turns'].items() if source.get(int(k))==i})
  for tag,turn in s['known'].items():
   if source.get(turn)==i:known[tag]=min(known.get(tag,999),turn)
  for tag,turn in s['bands'].items():
   if source.get(turn)==i:bands[tag]=min(bands.get(tag,999),turn)
  for q in s['concerts']:
   if source.get(q['turn'])==i:concerts[(q['unit'],q.get('turn'),q.get('x'),q.get('y'))]=q
 cts=sorted(concerts.values(),key=lambda q:q['turn'])
 return maps,known,bands,cts
def add(r):
 raw=load_marks(r)
 if not raw:return None
 maps,nodes,b,concerts=raw
 maxturn=max(maps)
 a=dict(r)
 a.update(maxturn=maxturn,numturn=len(maps),skips=maxturn-len(maps),offset=r['turns']-maxturn)
 for k,v in nodes.items():
  if k.startswith(('TECH_','CIVIC_')):a[k.split('_',1)[-1].lower()]=v
 for m in ['theater','monument','amph','campus','library','spaceport','museum','univ','lab','holy','temple','commercial','industrial','works','routes']:
  for count in [1,3,5]:
   t=min((k for k,v in maps.items()if v[m]>=count),default=None)
   a['t'+str(count)+m]=t
 a['numBands']=len(set(b)|{str(q['unit']) for q in concerts})
 a['band']=min([*b.values(),*(q['turn'] for q in concerts)],default=None)
 a['concerts']=len(concerts);a['concert']=concerts[0]['turn'] if concerts else None
 a['ctourism']=sum(q['tourism'] for q in concerts)
 a['distinctPlayed']=len({q['unit']for q in concerts})
 a['venues']=len({(q['x'],q['y'])for q in concerts})
 a['bandlag']=a['band']-a['cold_war'] if a['band']and 'cold_war' in a else None
 a['travel']=a['concert']-a['band'] if concerts else None
 a['cwarleft']=maxturn-a['cold_war'] if 'cold_war'in a else None
 a['tourists']=maps[maxturn].get('foreign_tourists')
 a['target']=maps[maxturn].get('culture_tourists_required')
 a['pct']=100*a['tourists']/a['target'] if a['target'] and a['tourists'] is not None else None
 a['maxpct']=max((100*x['foreign_tourists']/x['culture_tourists_required'] for x in maps.values()if x.get('culture_tourists_required') and x.get('foreign_tourists')is not None),default=None)
 a['bandTourist']=sum(q['tourism']for q in concerts if q['turn']<=maxturn)
 for turn in [40,50,60,70,75,80,90,100,110,120,125,130,140,150,160,170,180,185,190,200]:
  if turn not in maps:continue
  for k,v in maps[turn].items():
   if type(v)in(int,float):a[k+'_'+str(turn)]=v
  a['c_'+str(turn)]=sum(q['turn']<=turn for q in concerts)
  a['b_'+str(turn)]=sum(t<=turn for t in b.values())
  a['cYield_'+str(turn)]=sum(q['tourism'] for q in concerts if q['turn']<=turn)
  cur=maps[turn]
  if cur.get('culture_tourists_required'):a['pct_'+str(turn)]=100*cur['foreign_tourists']/cur['culture_tourists_required']
 a['monumentCT']=sum(x['monument'] for t,x in maps.items() if t<=100)
 a['gpCardsCT']=sum(len([p for p in x.get('policies') or [] if p and str(p).endswith(('INSPIRATION','REVELATION','LITERARY_TRADITION','INVENTION','FRESCOES','SYMPHONIES','SCIENCE_FOUNDATIONS','NOBEL_PRIZE','LAISSEZ_FAIRE'))]) for t,x in maps.items() if t<=150)
 return {k:v for k,v in a.items()if k!='genome'}
def cache_marks():
 items=[y for l in refs for r in live(l) if (y:=add(r))]
 (d/'marks.json').write_text(json.dumps(items))
 print(len(items),Counter(y['offset']for y in items).most_common(8),Counter(y["skips"]for y in items).most_common(8))
def marked(l=None):
 return [r for r in json.loads((d/'marks.json').read_bytes()) if l==None or r['lane']==l]
def describe(gs,fields,stat=mean):
 groups=list(gs)
 print(f'{"field":17s}',*(f'{k:>12s}' for k,g in groups))
 print(f'{"n":17s}',*(f'{len(g):12d}'for k,g in groups))
 for k in fields.split():
  cells=[]
  for _,g in groups:
   b=[x[k]for x in g if x.get(k) is not None]
   cells.append(f'{stat(b):.1f}/{len(b)}' if b else '-')
  print(f'{k:17s}',*(f'{c:>12s}'for c in cells))
def group(a,subsets=None):
 if not subsets:subsets=list(dict.fromkeys(r['cohort']for r in a))
 return [(k,[r for r in a if r['cohort']==k])for k in subsets]
if __name__=='__main__':
 cache_marks()
 a=marked('culture')
 describe([('win',[r for r in a if r['own']])]+group(a),"own maxturn cities_100 t1monument monument_100 drama_poetry t1holy t1theater t3theater pop_100 culture_100 theater_100 t1amph t1museum works_150 gpCardsCT humanism conservation culture_150 faith_per_turn_150 faith_150 tourism_per_turn_150 percent150 cold_war cwarleft band concert bandlag numBands distinctPlayed travel concerts ctourism tourists target pct maxpct")
 a=marked('science')
 x=[r for r in a if r['cohort']=='T11 restored' and not r['dpi']]
 describe([('win',[r for r in a if r['own']]),('T11 -R',[r for r in x if r['mask']=='-R']),('T11 --',[r for r in x if r['mask']=='--']),('Dec 4-7',[r for r in x if r['day']<'2026-12-08']),('Dec 8+',[r for r in x if r['day']>='2026-12-08'])],"own maxturn t1campus t1library t3campus t1univ t1lab writing education chemistry cities_100 pop_100 science_100 campus_100 library_100 science_150 techs_150 univ_150 lab_150 rocketry t1spaceport satellites nanotechnology smart_materials offworld_mission")
