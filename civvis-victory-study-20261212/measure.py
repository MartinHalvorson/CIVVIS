from compare import *
import statistics as st
def subset(r,s):
 if not s or not s.get("genome_treatments"):return 'unknown'
 n=len(s.get('forced') or [])
 if r['utc'][:10]<'2026-11-16':return 'early'
 if r['utc'][:10]<'2026-11-22':return 'early-win'
 if n<350:return 'small'
 if n<550:return 'cut'
 if r['tag'].startswith('civvis-t7-') and r['utc']<'2026-11-28T01:40':return 'pre'
 if r['tag'].startswith('civvis-t7-') and r['utc']<'2026-12-04':return 'pre'
 if r['tag'].startswith('civvis-t7-'):return 'late T7'
 if n>=720 and 'hint-runs-the-claims' in forced(s):return 'fleetB'
 if n<720:return 'fleetA'
 return 'recent'
def field(s, k):
 for level in k.split('.'):
  if not isinstance(s,dict): return None
  s=s.get(level)
 return s
def report(lane,lv=8):
 by=defaultdict(list); victory=Counter()
 masks=Counter()
 for r,s in get():
  if ls.level(r['difficulty'])!=lv or r["target"]!=lane:continue
  k=subset(r,s);vs=field(s,'seat.victories') or {}
  mask=''.join(v[0].upper() for v in ('diplomatic','religious') if vs.get(v)) or ('-' if vs else '?')
  masks[k,mask]+=1
  if s and (field(s,'seat.rival_mods') or s['speed']!='GAMESPEED_ONLINE' or not vs.get('technology' if lane=='science' else 'culture')): victory[k,str(field(s,'seat.rival_mods')),s['speed'],str(vs)]+=1
  by[k].append((r,s,mask)); by[k+(' open' if vs.get("diplomatic") else ' shut')].append((r,s,mask))
 print(lane,lv,'Settings variants',victory.most_common(10))
 print(masks)
 print('period        n win target elim sp<=150 avg_100 cities pop prod sci camp faith / 150 sci tech tourism% tourists / completedLaunches deals')
 for k,x in by.items():
  def agg(name):
   vals=[field(s,name) for r,s,m in x if field(s,name)!=None]
   return f'{st.mean(vals):.1f}' if vals else '-'
  keys=['economy_marks.100.'+field for field in ('cities','population','production','science','campuses','faith')]+['economy_marks.150.science','tech_marks.150.techs','culture_marks.150.percent','culture_marks.150.tourists','launch_marks.launches_completed','deals.closed']
  print(f'{k:15s}',len(x),sum(r['outcome']=='win' for r,s,m in x),sum(r['outcome']=='win' and ls.victory_name(r).lower()==lane for r,s,m in x),sum(r['outcome']=='defeat' for r,s,m in x),sum((field(s,'launch_marks.spaceport_turn') or 999)<151 for r,s,m in x),*(agg(key) for key in keys))
if __name__=='__main__':
 for lane in ('science','culture'):report(lane)
