from study import *
from measure import field
from statistics import median,mean
def cohort(g,s,n):
 family=g['family']
 if family=='civvis-t7-':
  if n<90: return 'T7 cut'
  if g['launched']<'2026-12-01':return 'T7 pre'
  return 'T7 return'
 if family=='civvis-t11-':
  if len(s['forced'])==290: return 'T11 290'
  return 'T11 restored'
 if family=='civvis-t12-':return 'T12 modded'
 if family=='civvis-' and g['launched']>='2026-11-16':return 'Nov16-21'
 return 'other'
def segments(g):
 return sorted(set(r['tag'] for r in g['runs'])|{g['key']},key=ls.segment)
def sample():
 drops={l:dropped(l) for l in refs}
 groups=json.loads((d/'rows.json').read_text())
 for g in groups:
  r=g['row'];lane=r["target"]
  if g['launched']<'2026-11-16' or not ls.benchmark_setup(r):continue
  p=d/'live'/ls.last_segment(g)['tag']
  if not p.exists():continue
  s=json.loads(p.read_bytes())
  if not s.get('genome_treatments'):continue
  settings=field(s,'seat.victories')
  if not(settings and settings.get('culture' if lane=='culture' else 'technology') and s['speed']=='GAMESPEED_ONLINE'):continue
  n=len(drops[lane]&eff(s));c=cohort(g,s,n)
  if c=='other':continue
  if c!='T12 modded' and field(s,'seat.rival_mods'):continue
  metric={}
  for t in ['100','150']:
   for k in ['economy_marks','tech_marks','culture_marks']:
    for name,v in (field(s,k+'.'+t) or {}).items():
     metric[name+t]=v
  for k in ['launch_marks','deals']:metric.update(s.get(k)or{})
  alive=r['outcome']!='defeat'
  w=r['outcome']=='win';own=w and ls.victory_name(r).lower()==lane
  metric.update(deity=ls.level(r['difficulty'])==8,level=ls.level(r['difficulty']),cohort=c,tag=g['key'],lane=lane,day=g['launched'],civ=ls.civ_name(r),leader=r['leader'],won=int(w),own=int(own),dead=int(not alive),end=ls.victory_name(r),turns=r['turns'],n=n,force=len(s['forced']),mask=('D' if settings.get('diplomatic') else '-')+('R' if settings.get('religious') else '-'),dpi=settings.get('diplomatic'),port150=int((field(s,'launch_marks.spaceport_turn') or 999)<=150),reach_launch=int((field(s,'launch_marks.launches_completed')or 0)>=4),rival_science=int(not w and ls.victory_name(r)=='Science'),score=r.get('score',0),seg=segments(g),genome=sorted(eff(s)),era=field(s,'seat.ruleset'))
  yield metric
def cache():
 x=list(sample());(d/'cohorts.json').write_text(json.dumps(x))
def read_sample():return json.loads((d/'cohorts.json').read_bytes())
def live(lane,rows=None,level=8):
 if rows is None:rows=read_sample()
 return [r for r in rows if r['lane']==lane and r['level']==level]
def log(rows,title=''):
 by=defaultdict(list)
 for r in sorted(rows,key=lambda r:r['day']):
  by[r['cohort']].append(r)
  if r['lane']=='science':by[r['cohort']+(' D' if r['dpi'] else ' -')].append(r)
 print(title)
 print('cohort          n win own dead  min..max restored   port150 launch   mean;n')
 keys=['cities100','population100','production100','campuses100','science100','science150','techs150','tourists150','percent150','closed']
 print(keys)
 for k,x in by.items():
  def agg(t):
   v=[r[t] for r in x if r.get(t)!=None];return f'{mean(v):.1f}({len(v)})' if v else '--'
  print(f'{k:16s}',len(x),*(sum(r[t]for r in x) for t in ['won','own','dead']),min(r['n']for r in x),max(r['n']for r in x),*(sum(r[t]for r in x) for t in ['port150','reach_launch']),*(agg(t)for t in keys))
if __name__=='__main__':
 cache()
 for l in refs:log(live(l),l)
