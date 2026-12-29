from pathlib import Path
from pairs import LAB,digest
import json,sys,subprocess,os,collections as C
def read(p):return json.loads(p.read_text())
def game(f,s):
 return next(g for g in map(json.loads,f.open()) if g.get('kind')=='game' and g['seed']==s)
def norm(r):return {k:v for k,v in r.items() if k not in ('cpu_secs','secs')}
def play(label,mode,seed):
 group=label.split('-')[0];orig=LAB/label;x=LAB/'read-only'/(group+'-'+mode)
 exe=x/'watch';info=read(x/'manifest.json');assert digest(exe)==info['observer']
 d=LAB/'measured-boards'/label;d.mkdir(exist_ok=True,parents=True)
 if label=='repair-exact':
  report=next(v for v in read(orig/'report.json') if v['args'][0].endswith('gene_screen') and v['exe']==info['app'])
  args=report['args'];source=orig/(mode+'.jsonl');assert digest(source)==report['games']
 else:
  m=read(orig/'manifest.json');n=m['n'];i=seed-m['start'];source=orig/f'{mode}-{16*(i%(n//16)):03}.jsonl';assert digest(source)==source.with_suffix('.sha256').read_text().strip()
  args=read(source.with_suffix('.cmd'));args[args.index('--slice')+1]=f'{i}/{n}';args[args.index('--journal')+1]=str(seed)
  assert m['arms'][args[0]]==info['app']
 a=game(source,seed)
 leaf=d/(str(seed)+'-'+mode);done=leaf/'result.json';out=leaf/'game.jsonl';board=leaf/f"{seed}-{a['seat']}.jsonl"
 args[0]=str(exe);args[args.index('--out')+1]=str(out)
 if not done.exists():
  leaf.mkdir(exist_ok=False)
  with (leaf/'stderr').open('w') as handle:subprocess.run(args,env=dict(os.environ,OBSERVE_ECON=str(leaf)),stderr=handle,stdout=handle,check=True)
  old=digest(Path(str(source)+'.journal.'+str(seed)+'.txt'));new=digest(Path(str(out)+'.journal.'+str(seed)+'.txt'));assert old==new,(label,seed,mode,'journal')
  z=game(out,seed);assert norm(a)==norm(z),(label,seed,mode,[k for k in norm(a) if a[k]!=z[k]])
  done.write_text(json.dumps(dict(app=info['app'],observer=info['observer'],journal=new,board=digest(board),seed=seed,seat=a['seat'],win=z['win'],victory=z['victory'],turns=z['turn'],reproduced=True),indent=1)+'\n')
 stamp=read(done);assert stamp['board']==digest(board) and stamp['observer']==info['observer']
 return {c['turn']:c for c in map(json.loads,board.open())}
def analyze(label,seed,bs):
 a,b=bs; common=sorted(set(a)&set(b));k=next(t for t in common if a[t]!=b[t]) if any(a[t]!=b[t] for t in common) else None
 if k is None:return dict(seed=seed,first=None)
 changed=sorted(m for m in a[k] if a[k][m]!=b[k][m])
 r=dict(seed=seed,first=k,keys=changed)
 if label.startswith('slot-'):
  def diff(f,at):
   if at is None:return None
   x,y=a[at][f],b[at][f];return [[v for v in x if v not in y],[v for v in y if v not in x]]
  for f in ['traders','active','cities']:
   t=next((t for t in common if a[t][f]!=b[t][f]),None)
   r[f]=dict(t=t,values=diff(f,t) if f!='cities' else None)
  r['slots']=a[k-1]['slots']
 return r
if __name__=='__main__':
 for label in sys.argv[1:]:
  seeds=[1862925000] if label=='repair-exact' else [v['seed'] for v in read(LAB/label/'proof.json') if not v['journals_equal'] or v['changes']]
  summary=[]
  for j,s in enumerate(seeds):
   modes=['base','test']; res={mode:play(label,mode,s) for mode in modes[::1 if j%2==0 else -1]}
   v=analyze(label,s,[res[m] for m in modes]);summary.append(v)
   print(label,s,v['first'],v.get('keys'),str(v.get('active',{}).get('values'))[:129],flush=True)
  dest=LAB/'measured-boards'/label;dest.mkdir(exist_ok=True,parents=True);(dest/'summary.json').write_text(json.dumps(summary,indent=1)+'\n')
