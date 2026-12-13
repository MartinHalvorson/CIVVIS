"""Build small, anonymous projections from the raw files. Run in the worktree."""
from pathlib import Path
from hashlib import sha256
from collections import Counter
import csv,json,sys,os,re,subprocess,tarfile,io
d=Path(os.environ['D'])
out=d/'evidence'
out.mkdir(exist_ok=True)
def dump_json(p,data):
 p.parent.mkdir(exist_ok=True,parents=True)
 p.write_text(json.dumps(data,sort_keys=True,indent=1)+'\n')
def dump_csv(p,rows):
 p.parent.mkdir(exist_ok=True,parents=True)
 rows=list(rows)
 keys=list(dict.fromkeys(k for r in rows for k in r))
 with p.open('w',newline='')as stream:
  writer=csv.DictWriter(stream,fieldnames=keys,lineterminator='\n')
  writer.writeheader()
  writer.writerows(rows)
def canon(obj):return json.dumps(obj,sort_keys=True,separators=(',',':'))
def digest(obj):return sha256(canon(obj).encode()).hexdigest()
def full(path):return sha256(path.read_bytes()).hexdigest()
def read(p):return json.loads(p.read_bytes())
def live():
 from live_analysis import data
 rows=[]
 outcomes={x['key']:x['row']['outcome']for x in read(d/'rows.json')}
 timing={x['tag']:x for x in read(d/'science-timing.json')}
 for lane in ['science','culture']:
  a=data(lane)
  for r in a:
   role=['tag','day','cohort','lane','leader','mask','force','n','won','own','dead','end','rival_science','turns','newStatic','earlyCities','droppedDeck','campaign2']
   eco=['cities100','production100','population100','campuses100','science100','science150','techs150','port150','reach_launch','tech45','percent150','tourists150']
   marks=['maxturn','skips','cities_100','prod_100','techs_100','theater_100','holy_100','monument_100','works_100','campus_100','library_100','science_100','pop_100','science_150','techs_150','univ_150','culture_100','culture_150','faith_per_turn_150','t1monument','t1theater','t5theater','t1amph','t1museum','works_150','humanism','cold_war','band','numBands','distinctPlayed','bandlag','travel','cwarleft','concert','concerts','ctourism','tourists','target','pct','radio','industrialization','t1campus','t3campus','t1library','t1univ','t1lab','lab_150','education','chemistry','rocketry','t1spaceport','satellites','nanotechnology','offworld_mission']
   line={k:r.get(k)for k in role+eco+marks}
   line.update(chemistry_first=int('chemistry-before-the-rocket'in r['genome']),
               rocket_first=int('rocketry-before-the-landing'in r['genome']),
               cartography=int('congress-cartography-leads-the-beeline'in r['genome']),
               catchup3=int('research-building-catchup-3'in r['genome']),
               decider_revisions=' '.join(timing.get(r['tag'],{}).get('versions')or[]))
   line.update(outcome=outcomes[r['tag']],num_segments=len(r['seg']),treatment_sha256=digest(sorted(r['genome'])))
   rows.append(line)
 assert all(re.fullmatch('civvis-(?:t[0-9]+-)?[0-9]{8}T[0-9]{6}Z',r['tag']) for r in rows),[r['tag']for r in rows if not r['tag'].endswith("Z")][:5]
 dump_csv(out/'live.csv',sorted(rows,key=lambda r:(r['lane'],r['tag'])))
 print('live',len(rows),'covered by logs',sum(r.get('maxturn')is not None for r in rows))
def screens():
 ss=read(d/'selection.json');tags=sorted(r['tag']for r in ss)
 rows=[dict(r,groups=' '.join(r['groups']),active=' '.join(r['active']))for r in ss if r['tag']in tags]
 dump_csv(out/'genes.csv',rows)
 batches=[];raw=[]
 for b in read(d/'batches.json'):
  e=b['ends']['by_kind']
  r=dict(batch=b['p'],commit=b['gid'],utc=b['t'],era=b['r'],first=b['seed'][0],last=b['seed'][1],games=b['games'],science=e.get('science',{}).get('games',0),culture=e.get('culture',{}).get('games',0))
  batches.append(r)
  if b['r']!='old':
   for t in tags:
    if t in b['genes']:
     g=b['genes'][t]
     raw.append(dict(batch=len(batches),tag=t,tech_diff=g['science_pace']['diff'],tech_se=g['science_pace']['se'],**{k:g[k] for k in ('win_delta_pp','win_se_pp','adjusted_pp','adjusted_se_pp','compute_cost_pct','compute_cost_se_pct')}))
 dump_csv(out/'batches.csv',batches)
 dump_csv(out/'contrasts.csv',raw)
 print('tags, batches, contrasts',len(rows),len(batches),len(raw))
def arm(stage,lane,name,root=d):
 path=root/stage/lane/(name+'.json')
 meta=read(path);cmd=meta['cmd']
 assert not meta['arm']['refused']
 folder=out/'arms'/lane/name
 if root!=d:folder=out/'arms'/root.name/lane/name
 folder.mkdir(parents=True,exist_ok=True)
 for k in ['--with','--without']:
  if k in cmd:
   src=Path(cmd[cmd.index(k)+1]);dst=folder/src.name
   if dst.exists():assert dst.read_bytes()==src.read_bytes()
   else:dst.write_bytes(src.read_bytes())
   assert src.name==k[2:]+'.txt'
   cmd[cmd.index(k)+1]=str(dst.relative_to(out))
 cmd[0]='science_race'
 p=folder/'arm.json'
 if p.exists():assert read(p)==meta['arm']
 else:dump_json(p,meta['arm'])
 return meta
def compress(r,quick=False,opponents=False):
 # Exact subset of fields. Keep rivals on pilot and confirmation controls for calibration.
 keys=['seed','arm','field','barbarians','difficulty','shape','victories','play_on','seat','civs','commit','first_victory','won','won_culture','won_science','finish','finish_censored','eliminated','turn_end','milestones','quick_stop','city_turns','cities_lost','our_projects','spaceport','rule_evaluations']
 assert r['seat']==0
 row={k:r[k]for k in keys if k in r}
 row['marks']={t:(seats if opponents and t in ('100','150') else [seats[0]])for t,seats in r['marks'].items()if t in ('100','125','150')}
 row['trajectory_sha256']=digest({k:v for k,v in r.items()if k not in ('arm','secs','rule_evaluations')})
 return row
def stage(name,root=d,folder=None):
 dest=out/'removed' if name=='removed' else out/'paired'/(folder or name)
 meta={}
 for l in ['science','culture']:
  for path in sorted((root/name/l).glob('*.jsonl')):
   if not path.stat().st_size:continue
   label=path.stem
   armdata=arm(name,l,label,root)
   dst=dest/l/path.name
   dst.parent.mkdir(parents=True,exist_ok=True)
   data=[json.loads(line)for line in path.open()]
   seeds={r['seed']for r in data}
   assert len(seeds)==len(data)
   assert all(r['arm']['hash']==armdata['arm']['hash']and r['commit']==armdata['commit']for r in data)
   with dst.open('w')as stream:
    for r in sorted(data,key=lambda v:v['seed']):stream.write(canon(compress(r,opponents=label=="base" and name in ("pilot","confirm","stock")))+'\n')
   spec={k:v for k,v in armdata.items()if k!='arm'}
   spec['inputs_sha256']={t:full(out/t)for t in spec['cmd'] if t.endswith('.txt')}
   spec.update(arm_hash=armdata['arm']['hash'],games=len(data),first=min(seeds),last=max(seeds),jsonl_sha256=full(dst))
   if path.with_suffix('.cpu').is_file():
    chunks=[json.loads(line)for line in path.with_suffix('.cpu').open()]
    if sorted(s for block in chunks for s in block['seeds'])==sorted(seeds):
     spec.update(cpu_seconds=sum(block['seconds']for block in chunks),cpu_blocks=chunks)
   meta[l+'/'+label]=spec
  print(name,l,sum(spec['games'] for key,spec in meta.items()if key.startswith(l+'/')))
 if meta:dump_json(dest/'index.json',meta)
 if (root/name/'protocol.json').exists():dump_json(dest/'protocol.json',read(root/name/'protocol.json'))
 if name=="confirm" and folder=="bridge":dump_json(dest/'blind-controls.json',read(root/'blind-controls.json'))
 if name in ("pilot","transfer","confirm","stock"):
  result=subprocess.check_output(["python3","-B",str(out/"outcomes.py"),folder or name],text=True)
  (dest/"comparisons.csv").write_text(result)
  print(name,'comparisons',len(result.splitlines())-1)

def model():
 from modelrun import validate
 data=validate(['old','contact','current'])
 graphs=[]
 for arm,games in data.items():
  for seed,x in sorted(games.items()):
   roles=[(r['seat'],r['civ'],r.get('player_target'),r['genome'])for r in x]
   winners=[r for r in x if r['win']]
   win=winners[0] if winners else {}
   graphs.append(dict(arm=arm,seed=seed,chairs_sha256=digest(roles),victory=x[0]['victory'],winner=x[0]['winner'],winner_target=win.get('player_target'),turn=x[0]['turn'],cpu_seconds=x[0]['cpu_secs']))
 dump_csv(out/'tourism.csv',graphs)
 print('tourism games',len(graphs))
def diagnostics():
 # Text patch with paths relative to the pinned baseline.
 paths=['src/game.rs','src/game/actions.rs','src/game/boosts.rs','src/game/tourism.rs','src/game/visibility.rs']
 import difflib
 lines=[]
 for path in paths:
  before=subprocess.check_output(['git','show','342f7659d8:'+path],text=True)
  after=(d/'diagnostic'/path).read_text()
  lines.extend(difflib.unified_diff(before.splitlines(keepends=True),after.splitlines(keepends=True),fromfile='a/'+path,tofile='b/'+path))
 (out/'tourism-probe.diff').write_text(''.join(lines))
def pack():
 final=Path('docs/eval/2026-12-12-victory-gene-recovery.evidence.tar.xz')
 with tarfile.open(final,'w:xz',preset=6)as f:
  for p in sorted(out.rglob('*')):
   if p.is_file()and '__pycache__'not in str(p)and not p.name.startswith('.'):
    tar=tarfile.TarInfo('victory-gene-recovery/'+p.relative_to(out).as_posix())
    tar.size=p.stat().st_size
    with p.open('rb')as item:f.addfile(tar,item)
 print('packed',final.stat().st_size,full(final))
if __name__=='__main__':
 for x in sys.argv[1:]:
  if x in ['live','screens','model','diagnostics','pack']:globals()[x]()
  else:stage(x)
