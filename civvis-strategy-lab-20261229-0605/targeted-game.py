from pairs import LAB,digest
from observe import game_rows,norm
import os,sys,json,pathlib,subprocess
label,arm,exename=sys.argv[1:4];exe=LAB/exename
d=LAB/label;m=json.load((d/'manifest.json').open());dest=LAB/'targeted'/label/arm/exename.replace('/','_');dest.mkdir(exist_ok=True,parents=True)
tags=d/('genome_'+arm+'.txt')
for s in map(int,sys.argv[4:]):
 b=next(b for b in m.get('confirm_runs',[m]) if b['start_seed']<=s<b['start_seed']+b['games'])
 ref=game_rows(pathlib.Path(b['baseline_jsonl'] if arm=='baseline' else next(r['jsonl'] for r in b['arms'] if r['tag']==arm)))[s]
 out=dest/(str(s)+'-sliced.jsonl');env=dict(os.environ)
 if os.environ.get('BOARDS'):
  root=dest/(str(s)+'-boards');root.mkdir(exist_ok=True);env['OBSERVE_ECON']=str(root)
 cmd=[str(exe), '--games',str(b['games']),'--start-seed',str(b['start_seed']),'--slice',str(ref['game'])+'/'+str(b['games']),'--jobs','1','--deployment-genome','--live-genome',str(tags),'--out',str(out),'--quiet','--journal',str(s),*m['profile_args']]
 proof=out.with_suffix('.provenance')
 if not out.exists():
  proof.write_text(json.dumps(dict(command=cmd,binary=digest(exe),tags=digest(tags),seed=s)))
  with open(out.with_suffix('.log'),'w') as fp:subprocess.run(cmd,env=env,stdout=fp,stderr=subprocess.STDOUT,check=True)
 else:assert json.loads(proof.read_text())['binary']==digest(exe)
 rec=game_rows(out)[s]
 diffs=[k for k in sorted(norm(rec).keys()|norm(ref).keys()) if norm(rec).get(k)!=norm(ref).get(k)]
 print(label,arm,s,ref['civ'],rec['player_target'],ref['win'],rec['win'],diffs,flush=True)
 assert rec['game']==ref['game'] and rec['genome']==ref['genome'] and not diffs
