from pathlib import Path
import os,sys,json,subprocess,time
lab=Path(os.environ['LAB']);d=lab/'early-scout';meta=json.loads((d/'manifest.json').read_text());arg=meta['profile_args']
gene=Path(sys.argv[1]).resolve(); name=sys.argv[2]; a=sys.argv[3] if len(sys.argv)>3 else 'baseline'
out=lab/(name+'.jsonl')
cmd=[str(gene),'--games','1','--start-seed',str(meta['start_seed']),'--jobs','1','--deployment-genome','--live-genome',str(d/f'genome_{a}.txt'),'--out',str(out),'--journal',str(meta['start_seed']),'--quiet',*arg]
start=time.monotonic()
p=subprocess.run(cmd,capture_output=True,text=True,timeout=55)
print(p.returncode,round(time.monotonic()-start,2),p.stderr[-300:])
if p.returncode:sys.exit(1)
for l in out.open():
 r=json.loads(l)
 if r['kind'] in ('header','game'):print(r['kind'],','.join(r.keys())[:615])
 if r['kind']=='game':print('game',r.get('turn'),r.get('secs'),r.get('victory'),r.get('win'),r.get('trace',[])[-1].get('turn'))
