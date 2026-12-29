"""Test a modest Mine premium on productive crew work. One thread, interleaved, explicit seat and original game index."""
from pairs import LAB,load_rows,compare,digest,summary
from pathlib import Path
import os,sys,json,statistics as st,subprocess,collections as C,time,itertools
exe=LAB/'board-study/target/games/gene_screen'
def readf(p):return json.loads(p.read_text())
def invariant(p,doc):
 txt=json.dumps(doc,sort_keys=True,indent=1)+'\n'
 if p.exists():assert p.read_text()==txt,p
 else:p.write_text(txt)
def metric(f,s):
 r=[json.loads(line) for line in f.open()];assert r and all(a['seed']==s for a in r)
 turns=[a['turn'] for a in r];assert len(turns)==len(set(turns)),turns[:10]
 tech='apprenticeship'
 def first(test):
  return next((a['turn'] for a in r if test(a)),None)
 def mines(a):return sum(i[1]=='mine' and not i[2] for c in a['cities'] for i in c['improved'])
 t=first(lambda a:tech in a['techs'])
 b=first(lambda a:tech in a['eurekas'])
 return dict(boost=b,appr=t,active=first(lambda a:a['research']==tech),mine3=first(lambda a:mines(a)>=3),
             boosted=b is not None and (t is None or b<=t),appr_by_65=t is not None and t<=65,cap100=min(t or 101,101),
             mines50=next((mines(a) for a in r if a['turn']==50),None))
def play(n,variant):
 d=LAB/n;m=readf(d/'manifest.json');b=LAB/'mine-pilot'/n/variant;b.mkdir(parents=True,exist_ok=True)
 tags=d/'genome_baseline.txt';ids=set(tags.read_text().split())
 seeds=range(m['start_seed'],m['start_seed']+m['games']);dest=b/'games.jsonl';root=b/'boards';root.mkdir(exist_ok=True)
 cmd=[str(exe),'--games',str(len(seeds)),'--start-seed',str(seeds[0]),'--jobs','1','--deployment-genome','--live-genome',str(tags),'--out',str(dest),'--quiet',*m['profile_args']]
 env=dict(os.environ,EXPERIMENT_MINE=variant,OBSERVE_ECON=str(root))
 invariant(b/'manifest.json',dict(cmd=cmd,mode=variant,exe=digest(exe),tags=digest(tags)))
 if not (b/'complete.json').exists():
  assert not dest.exists() and not list(root.glob('*.jsonl'))
  with (b/'run.log').open('w') as fp:subprocess.run(cmd,env=env,stdout=fp,stderr=subprocess.STDOUT,check=True)
 invariant(b/'complete.json',dict(hash=digest(dest)))
 h,r=load_rows(dest,ids,seeds);_,ref=load_rows(d/'arm_baseline.jsonl',ids,seeds)
 z=compare([(ref[s],r[s]) for s in seeds]); assert all(r[s]['game']==s-seeds[0] and all(r[s][k]==ref[s][k] for k in ('seat','civ','starting_land','player_target')) for s in seeds)
 if variant=='base':assert z['changed']==0,z['changed']
 obs={s:metric(root/f"{s}-{g['seat']}.jsonl",s) for s,g in r.items()}
 invariant(b/'measurements.json',obs)
 print(n,variant,z['changed'],'changes, wins',z['base_wins'],'->',z['arm_wins'],'boost, completed, by65',sum(x['boosted'] for x in obs.values()),sum(x['appr']!=None for x in obs.values()),sum(x['appr_by_65'] for x in obs.values()))
 return r,obs
def evaluate(n,states,variant):
 (x,u),(y,v)=states['base'],states[variant]
 z=compare([(x[s],y[s]) for s in x]);z['econ']={}
 for k in next(iter(u.values())):
  points=[(u[s][k],v[s][k]) for s in u if u[s][k]!=None and v[s][k]!=None]
  z['econ'][k]=dict(**summary([b-a for a,b in points]),base=st.fmean(a for a,b in points) if points else None,cand=st.fmean(b for a,b in points) if points else None)
 (LAB/'mine-pilot'/n/(variant+'.json')).write_text(json.dumps(z,indent=1)+'\n')
 for keys,table in [(('boosted','appr','cap100','mine3','mines50'),z['econ']),(('production_100','science_100','cities_100','log_cpu_secs_per_turn_pct'),z)]:
  print(' '.join(f"{k} {table[k]['mean']:+.2f} ±{table[k]['se']:.2f}" for k in keys if k in table and table[k]['se']!=None))
for i,n in enumerate(['feudal-pilot','feudal-unassisted']):
 modes=['base','ahead']
 states={m:play(n,m) for m in (modes[::-1] if i else modes)}
 evaluate(n,states,'ahead')
