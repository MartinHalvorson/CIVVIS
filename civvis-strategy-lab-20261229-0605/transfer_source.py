from pathlib import Path
from pairs import LAB,digest
import json,sys,subprocess,os,collections as C
def read(p):return json.loads(p.read_text())
def game(f,s):
 return next(g for g in map(json.loads,f.open()) if g.get('kind')=='game' and g['seed']==s)
def norm(r):return {k:v for k,v in r.items() if k not in ('cpu_secs','secs')}
def play(label,mode,seed):
 group=label.split('-')[0];orig=LAB/"prototypes"/label;x=LAB/'read-only'/(group+'-'+mode)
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
