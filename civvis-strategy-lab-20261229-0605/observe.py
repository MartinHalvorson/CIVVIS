import json,os,sys,pathlib,subprocess,re,collections,hashlib,statistics
lab=pathlib.Path(os.environ['LAB'])
def game_rows(jf):return {g['seed']:g for g in map(json.loads,jf.open()) if g.get('kind')=='game'}
def norm(r):return {k:v for k,v in r.items() if k not in ['secs','cpu_secs','genome','game']}
def play(n,arm):
 d=lab/n;meta=json.load((d/'manifest.json').open());o=lab/'observe'/n;root=o/arm;root.mkdir(parents=True,exist_ok=True)
 k='baseline' if arm=='base' else 'science-feudalism-for-builders'
 runner=lab/'board-study/target/games/gene_screen';out=o/(arm+'.jsonl')
 reference=game_rows(d/('arm_'+k+'.jsonl'))
 cmd=[str(runner),'--games',str(meta['games']),'--start-seed',str(meta['start_seed']),'--jobs','1','--deployment-genome','--live-genome',str(d/f'genome_{k}.txt'),'--out',str(out),'--quiet',*meta['profile_args']]
 if not out.exists():
  with open(o/(arm+'.log'),'w') as log:
   subprocess.run(cmd,env=dict(os.environ,OBSERVE_ECON=str(root)),stdout=log,stderr=subprocess.STDOUT,check=True)
 data=game_rows(out);missing=set(reference)^set(data);assert not missing,(len(missing),missing)
 different=[s for s,g in data.items() if norm(g)!=norm(reference[s])]
 print(n,arm,'observations',len(list(root.glob('*.jsonl'))),'rows',len(data),'different',different[:4])
 if different:
  print([k for k,v in norm(data[different[0]]).items() if v!=norm(reference[different[0]])[k]]);sys.exit(2)
 for s,g in data.items():assert (root/f"{s}-{g['seat']}.jsonl").exists(),s
if __name__=='__main__':
 for n in sys.argv[1:]:
  for arm in (['base','test'] if n=='feudal-pilot' else ['test','base']):play(n,arm)
