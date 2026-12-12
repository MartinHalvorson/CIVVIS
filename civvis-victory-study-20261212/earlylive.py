from readlive import *
from package_study import dump_csv,out
from statistics import mean
versions=json.loads((d/'ledgerversions.json').read_bytes())
def drop(k):
 keys=list(versions)
 return set(versions[keys[keys.index(k)-1]])-set(versions[k])
first=drop('fa29ddc336');second=drop('28d24b3ee1');nov9=drop('8ffc039e81')
def rows():
 for g in json.loads((d/'rows.json').read_bytes()):
  r=g['row']
  if not ('2026-11-04'<=g['launched']<'2026-11-22' and ls.level(r['difficulty'])==8): continue
  p=d/'live'/ls.last_segment(g)['tag']
  s=json.loads(p.read_bytes()) if p.exists()else {}
  genes=set((s.get('genome_treatments') or {}).get('treatments',[]))
  seat=s.get('seat')or{}
  settings=seat.get('victories')or{}
  mask=('D' if settings.get('diplomatic') else '-')+('R' if settings.get('religious') else '-') if settings else '?'
  y=dict(tag=g['key'],day=g['launched'],lane=r['target'],leader=r['leader'],result=r['outcome'],turns=r['turns'],victory=ls.victory_name(r),won=int(r['outcome']=='win'),own=int(r['outcome']=='win'and ls.victory_name(r).lower()==r['target']),mask=mask,n_genes=len(genes),nov9=len(genes&nov9)if genes else None,nov12=len(genes&first)if genes else None,nov28=len(genes&second)if genes else None,n_force=len(s.get('forced') or []),host=seat.get('max_turns')or s.get('max_turns')or seat.get('turn_limit'),rival_mods=int(bool(seat.get('rival_mods'))))
  if genes:
   y.update(omitted_nov12=' '.join(sorted(first-genes)),forced_nov12=len(first&set(s['genome_treatments']['forced'])))
  yield y
if __name__=='__main__':
 data=list(rows())
 dump_csv(out/'november.csv',sorted(data,key=lambda r:(r['lane'],r['tag'])))
 for lane in ('science','culture'):
  for t0,t1 in [('2026-11-04','2026-11-09'),('2026-11-09','2026-11-13'),('2026-11-13','2026-11-16'),('2026-11-16','2026-11-22')]:
   a=[r for r in data if r['lane']==lane and t0<=r['day']<t1]
   if not a:continue
   def stat(k):
    vals=[r[k] for r in a if r[k]!=None]
    return (min(vals),round(mean(vals),1),max(vals),len(vals))if vals else ''
   print(lane,t0,len(a),sum(r['own']for r in a),sum(r['result']=='abandoned'for r in a),stat('nov9'),stat('nov12'),Counter(r['mask']for r in a),Counter(r['host']for r in a))
