"""Reproduce identical games and count instructions, without any claim on release speed."""
from pairs import LAB,digest,summary,load_rows
from speed_ab import read_counts
from pathlib import Path
import json,subprocess,sys,math,statistics as st
label=sys.argv[1];d=LAB/label;q=d/'instructions';q.mkdir(exist_ok=True)
def read(p):return json.loads(p.read_text())
m=read(d/'manifest.json');r=read(d/'results.json');assert r['proof_hash']==digest(d/'proof.json')
u=sorted(x['seed'] for x in read(d/'proof.json') if x['journals_equal'] and not x['changes'])[:6];assert len(u)==6
def norm(g):return {k:v for k,v in g.items() if k not in ['cpu_secs','secs']}
gen=d/'genome.txt';assert m['genome_sha256']==digest(gen);tags=set(gen.read_text().split());n=m['n'];start=m['start']
results=[]
for j,s in enumerate(u):
 i=s-start;x=i%(n//16);y=x*16;tab={}
 for mode in (['base','test'] if j%2==0 else ['test','base']):
  old=d/f'{mode}-{y:03}.jsonl';args=read(old.with_suffix('.cmd'));exe=Path(args[0]);assert m['arms'][str(exe)]==digest(exe)
  assert digest(old)==old.with_suffix('.sha256').read_text().strip()
  _,rows=load_rows(old,tags,range(start+x,start+n,n//16));assert rows[s]['game']==i
  dest=q/f'{s}-{mode}.jsonl';report=dest.with_suffix('.time');meas=dest.with_suffix('.json')
  if not meas.exists():
   for option,b in [('--slice',f'{i}/{n}'),('--out',str(dest)),('--journal',str(s))]:args[args.index(option)+1]=b
   with report.open('w') as log:subprocess.run(['/usr/bin/time','-l',*args],stderr=log,stdout=log,check=True)
   info=read_counts(report.read_text());assert info['instructions']>0
   meas.write_text(json.dumps(dict(args=args,exe=digest(exe),game=digest(dest),**info))+'\n')
  item=read(meas);assert item['game']==digest(dest)
  _,now=load_rows(dest,tags,[s]);assert norm(rows[s])==norm(now[s])
  def journal(p):return digest(Path(str(p)+'.journal.'+str(s)+'.txt'))
  assert journal(dest)==journal(old)
  tab[mode]={**item,'journal':journal(dest),'secs':now[s]['secs'],'cpu_secs':now[s]['cpu_secs'],'turns':now[s]['turn']}
 a,b=tab.values();assert a['journal']==b['journal']
 delta={k:100*math.log(tab['test'][k]/tab['base'][k]) for k in ['instructions','cycles','secs','cpu_secs']}
 results.append(dict(seed=s,tab=tab,delta=delta))
 print(s,'first',next(iter(tab)),'instructions',round(delta['instructions'],4),'cycles',round(delta['cycles'],4),flush=True)
agg={k:summary([v['delta'][k] for v in results]) for k in delta}
(q/'results.json').write_text(json.dumps(dict(pairs=results,agg=agg),indent=1)+'\n')
print('six identical games',*(f"{k} {v['mean']:+.4f} ±{v['se']:.4f}%" for k,v in agg.items()))
