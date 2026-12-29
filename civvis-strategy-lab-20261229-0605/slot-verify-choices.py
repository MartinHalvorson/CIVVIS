"""Trace the changed trade routes on previously sealed pairs. No new wins counted here."""
import os,json,subprocess,sys,collections as C
from pairs import LAB,digest,compare,load_rows
exe=LAB/'slot-trace/target/games/gene_screen'
def read(p):return json.loads(p.read_text())
for n in sys.argv[1:]:
 s=LAB/n;res=read(s/'results.json');meta=read(s/'manifest.json');pairs=read(s/'proof.json');d=LAB/'route-choices'/n;d.mkdir(exist_ok=True,parents=True)
 summary=[]
 for p in sorted([p for p in pairs if p['changes'] or not p['journals_equal']],key=lambda x:x['win'][0]==x['win'][1]):
  seed=p['seed']; i=seed-meta['start'];total=meta['n'];gen=s/'genome.txt';tags=set(gen.read_text().split());block=(i%(total//16))*16
  boards=[];evaluations=[]
  for mode in ('base','test'):
   original=s/f'{mode}-{block:03}.jsonl';seeds=range(meta['start']+block//16,meta['start']+total,total//16)
   assert seed in seeds and digest(original)==original.with_suffix('.sha256').read_text().strip()
   h,full=load_rows(original,tags,seeds)
   dest=d/f'{seed}-{mode}.jsonl';log=dest.with_suffix('.log');env=dict(os.environ)
   if mode=='base':env.update(SLOT_OLD='1')
   cmd=[str(exe),'--games',str(total),'--start-seed',str(meta['start']),'--slice',f'{i}/{total}','--jobs','1','--deployment-genome','--live-genome',str(gen),'--out',str(dest),'--quiet','--journal',str(seed),*meta['options']]
   spec=dict(cmd=cmd,binary=digest(exe),old=('SLOT_OLD' in env));pf=dest.with_suffix('.meta')
   if not pf.exists():
    assert not dest.exists()
    with log.open('w') as f:subprocess.run(cmd,stdout=f,stderr=subprocess.STDOUT,check=True,env=env)
    pf.write_text(json.dumps(spec))
   else:assert read(pf)==spec
   hdr,test=load_rows(dest,tags,[seed]);x,y=full[seed],test[seed];assert x['game']==y['game']==i
   delta=[k for k in x.keys()|y.keys() if k not in ('secs','cpu_secs') and x.get(k)!=y.get(k)]
   assert not delta,(seed,mode,delta)
   assert digest(type(dest)(str(dest)+'.journal.'+str(seed)+'.txt'))==digest(type(original)(str(original)+'.journal.'+str(seed)+'.txt'))
   states={};notes=[]
   for line in log.open():
    if line.startswith('BOARD '):
     r=json.loads(line[6:]);assert r['seat']==p['seat'];states[r['turn']]=r
    elif line.startswith('SLOT '):
     fields=list(map(float,line.split()[1:])); assert fields[1]==p['seat'],(fields[1],p['seat'])
     if fields not in notes:notes.append(fields)
   assert states
   boards.append(states);evaluations.append(notes)
  common=sorted(set(boards[0])&set(boards[1]))
  first={k:next((t for t in common if boards[0][t][k]!=boards[1][t][k]),None) for k in ['cities','traders','active']}
  def changes(field,t):
   if t==None:return None
   x,y=[b[t][field] for b in boards]
   return [[u for u in x if u not in y],[v for v in y if v not in x]]
  r=first['active'];q=dict(seed=seed,seat=p['seat'],win=p['win'],first=first,
     earliest=[a[0] if a else None for a in evaluations],
     traders=changes('traders',first['traders']),routes=changes('active',r))
  q['opportunities']=[v for v in evaluations[0] if not r or v[0]<=r]
  if r:
   origins=set(y[0] for x in q['routes'] for y in x)
   q['market']=[c for c in boards[0][max(1,r-1)]['cities'] if c[0] in origins]
  print(seed,p['win'],first,'opportunities',len(q['opportunities']),str(q['routes'])[:134],flush=True)
  summary.append(q)
 (d/'summary.json').write_text(json.dumps(summary,indent=1)+'\n')
