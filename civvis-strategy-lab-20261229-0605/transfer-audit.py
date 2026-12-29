"""Distinguish a successful origin shift, a route next turn, and the intended destination."""
import sys,collections as C,json,re
from pathlib import Path
from pairs import LAB,digest
def read(p):return json.loads(p.read_text())
def run(profile):
 p=LAB/'prototypes'/('transfer-'+profile);info=read(p/'manifest.json')
 patt=re.compile('^t(\\d+) p(\\d+) Economy (Move|Sent) Trader (\\d+) to (\\d+) from (\\d+) \\| magnus-([a-z-]+):')
 out=[];tested=0;departures=0;diffs=0;first=C.Counter();proof=read(p/'proof.json')
 for r in proof:
  f,=p.glob(f"test-*.jsonl.journal.{r['seed']}.txt")
  events=[]
  for l in f.open():
   if not any(q in l for q in ['magnus-origin-trial','magnus-departure-observation']):continue
   z=patt.match(l);assert z,l
   t,seat,mode,uid,to,fr,tag=z.groups()
   assert int(seat)==r['seat']
   if mode=='Sent':departures+=1
   events.append(dict(t=int(t),mode=mode,unit=int(uid),origin=int(fr),dest=int(to)))
  moves=[a for a in events if a['mode']=='Move']
  assert len({(a['t'],a['unit'])for a in moves})==len(moves)
  tested+=bool(moves);diffs+=bool(r['changes'])
  if not r['journals_equal']:first['seen'if 'magnus-origin-trial' in (r['first_difference'][1]or'') else 'other']+=1
  if r['changes'] or not r['journals_equal']:assert moves,(r['seed'],r['first_difference'])
  for m in moves:
   nxt=next((v for v in events if v['unit']==m['unit']and v['t']>m['t']),None)
   if nxt is None:code='no later dispatch'
   elif nxt['mode']!='Sent':code='moved again'
   elif nxt['origin']!=m['dest'] or nxt['dest']!=m['origin']:code='other city'
   elif nxt['t']==m['t']+1:code='immediate'
   else:code='delayed'
   out.append(dict(seed=r['seed'],move=m,next=nxt,result=code))
 a=C.Counter(v['result']for v in out)
 print(profile,'pairs',len(proof),'shift games',tested,'record changes',diffs,'departures',departures,'moves',len(out),a,first)
 if len(proof)==info['n'] and (p/'results.json').exists():
  full=read(p/'results.json');assert digest(p/'proof.json')==full['proof_hash'];print('wins',full['base_wins'],full['arm_wins'],*[f"{k} {full[k]['mean']:+.2f} ± {full[k]['se']:.2f}"for k in ['cities_100','production_100','science_100','cities_lost_100','trade_routes_100']])
  (p/'transfer-check.json').write_text(json.dumps(dict(games=tested,n=len(out),moves=out,counts=dict(a),first=first,all_routes=departures),indent=1)+'\n')
def host(label):
 p=LAB/'prototypes/native-transfer';cases=read(p/f'{label}.json')
 for group in ['study','holdout']:
  v=[x for x in cases if x['group']==group];allr=[(r['game'],z)for r in v for z in r['records']]
  d={(g,z['t'],z['trader']):z for g,z in reversed(allr)};fr=list(d.values())
  print(label,group,len(v),sum(r['frames']for r in v),sum(q['changed']for q in v),sum(q['routes']for q in v),len(allr),'unique',len(fr),'games',len({g for g,t,o in d}),'quoted again',sum(bool(z.get('still_good'))for z in fr),'historical',sum(z['historical']for z in fr),'other',sum(len(r['other'])for r in v))
  print(' sizes',C.Counter(q['size']for q in fr),' exceptions',C.Counter(z for q in fr for z in q.get('exceptions')or []))
for s in sys.argv[1:]:
 if s.startswith('native-'):host(s[7:])
 else:run(s)
