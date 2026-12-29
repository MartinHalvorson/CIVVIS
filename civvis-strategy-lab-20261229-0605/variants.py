"""Matched offline testing only. A saved baseline is reused only at the same seed/seat and exact rules."""
import pathlib,json,os,subprocess,sys,hashlib,statistics as st
from pairs import LAB,load_rows,compare,digest
from observe import game_rows,norm
TAG='science-feudalism-for-builders'
def load_arm(path,tags,seeds):
 return load_rows(path,set(tags.read_text().split()),seeds)
def run(n,label,source,env=None):
 d=LAB/n;m=json.loads((d/'manifest.json').read_text());r=LAB/'research'/n/label;r.mkdir(exist_ok=True,parents=True)
 settings=m['profile_args'];seeds=range(m['start_seed'],m['start_seed']+m['games'])
 trigger=label in ['recorded','civil','purchase','history-buy','early-card']
 basefile=d/'genome_baseline.txt';tags=(d/('genome_'+TAG+'.txt')) if trigger else basefile
 out=r/'games.jsonl';exe=LAB/source;env0=dict(os.environ,**(env or {}));baseRef=d/'arm_baseline.jsonl'
 if trigger:
  root=r/'boards';root.mkdir(exist_ok=True)
  env0.update(EXPERIMENT_CIVIC_PATH=label,OBSERVE_ECON=str(root))
 hdr,b=load_arm(baseRef,basefile,seeds)
 if 'growth' in label and label!='growth-base':
  ref=LAB/'research'/n/'growth-base/games.jsonl'
  if ref.exists():
   old,pre=load_arm(ref,tags,seeds)
   assert all(norm(pre[s])==norm(b[s]) for s in seeds)
   b=pre;hdr=old
 command=[str(exe),'--games',str(m['games']),'--start-seed',str(m['start_seed']),'--jobs','1','--deployment-genome','--live-genome',str(tags),'--out',str(out),'--quiet',*settings]
 provenance=dict(label=label,command=command,variant=env0.get('EXPERIMENT_CIVIC_PATH'),binary=digest(exe),baseline_binary=hdr['build'].get('binary_sha256'),baseline_input=digest(basefile),genome_input=digest(tags))
 pf=r/'manifest.json'
 if not out.exists():
  pf.write_text(json.dumps(provenance,indent=1)+'\n')
  with open(r/'run.log','w') as log:
   subprocess.run(command,env=env0,stdout=log,stderr=subprocess.STDOUT,check=True)
 else:assert json.load(pf.open())['binary']==provenance['binary']
 h,g=load_arm(out,tags,seeds)
 assert all(h.get(k)==hdr.get(k) for k in hdr if k not in ['build','batch','prior','genes','families'])
 assert all(g[s]['seat']==b[s]['seat'] and g[s]['player_target']==b[s]['player_target']=='science' for s in seeds)
 if trigger:
  assert set(tags.read_text().split())^set(basefile.read_text().split())=={TAG}
 if label=='growth-base':
  delta=sum(norm(b[s])!=norm(g[s]) for s in seeds);print(n,label,'match',len(b)-delta,'/',len(b));assert delta==0
 rows=[(b[s],g[s]) for s in seeds]
 x=compare(rows);x['changed_seeds']=[s for s in seeds if norm(b[s])!=norm(g[s])]
 x['digest']=digest(out);(r/'differences.json').write_text(json.dumps(x,indent=1)+'\n')
 print(n,label,x['changed'],f"{x['base_wins']}->{x['arm_wins']}",x['flips'],*(f"{k} {x[k]['mean']:+.2f} ±{x[k]['se']:.2f}" for k in ('cities_100','production_100','science_100','techs_100','culture_100') if k in x))
if __name__=='__main__':
 for label in sys.argv[1].split(','):
  for n in sys.argv[2:]:
   source={'growth-base':'feud-pre/target/ci/gene_screen','growth':'growth-study/target/ci/gene_screen'}.get(label,'board-study/target/games/gene_screen')
   run(n,label,source)
