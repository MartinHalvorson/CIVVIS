"""Run a same-genome code comparison in alternating blocks using the repo's calibrated profiles."""
from pathlib import Path
import json,os,subprocess,sys,statistics as st,hashlib,math,time,collections as C
from pairs import LAB,load_rows,digest,compare
import deity_gene_screen as ds
label,arm_name=sys.argv[1:3]; shape='whole' if label=='slot' and arm_name=='verify' else arm_name; base,cand=[Path(s).resolve() for s in sys.argv[3:5]]
if label=="slot" and os.environ.get("SLOT_BASELINE_LOCK")!="1":
 print("Pilot stopped to hold the five simulated rivals fixed.")
 sys.exit(0)
assert label in ['slot','mach','repair','guard'] and (shape in ['whole','science'] or (label in ['repair','guard','mach'] and shape=='unassisted'))
total=128 if shape=='whole' else 64;idx=0 if label=='slot' else 1
start=(1864100000 if shape=='whole' else 1864300000)+100000*idx
if label=='slot' and shape=='whole':start=1865000000
if arm_name=='verify':start=1866700000;total=256
if label=='repair':start=1864500000 if shape=='whole' else 1864600000;total=128
if shape=='unassisted':start=1864700000;total=64
if label=='mach' and shape=='unassisted':start=1868400000
if label=='guard':start={'whole':1866000000,'science':1866100000,'unassisted':1866200000}[shape];total=64 if shape=='unassisted' else 128
profile='rhai-5-live-'+('science' if shape=='unassisted' else shape)
settings=ds.profile_cli_args(ds.PROFILES[profile],turns=None,difficulty=None,target_mix=None,extra_args=())
if shape=='unassisted':
 settings=list(settings);loc=settings.index('--seat-cheat-level');assert str(settings[loc+1])=='2';del settings[loc:loc+2]
 profile+='-unassisted'
tags,name=ds.baseline_genome('live' if shape=='whole' else 'live-science')
assert 'trade-growth-to-district' in tags and '--turns' in settings
assert ('--seat-cheat-level' in settings)==(shape=='science')
d=LAB/(label+'-'+arm_name);d.mkdir(exist_ok=True)
def set_once(p,s):
 if p.exists():assert p.read_text()==s,(p,'frozen input changed')
 else:p.write_text(s)
gen=d/'genome.txt';set_once(gen,'\n'.join(sorted(tags))+'\n')
meta=dict(n=total,start=start,profile=profile,options=list(settings),baseline=name,genome_sha256=digest(gen),arms={str(p):digest(p) for p in [base,cand]},block=16,source_revision=(LAB/('source-'+label+'-before.txt')).read_text().strip())
assert len(set(meta['arms'].values()))==2
set_once(d/'manifest.json',json.dumps(meta,sort_keys=True,indent=1)+'\n')
rows=[];proof=[];changes=[];t0=time.monotonic()
for i in range(0,total,16):
 if os.environ.get('READ_SEALED') and not all((d/f'{k}-{i:03}.sha256').exists() for k in ['base','test']):sys.exit(0)
 seeds=range(start+i//16,start+total,total//16);arms={};head={};journals={}
 for which in ([0,1] if i//16%2==0 else [1,0]):
  mode=['base','test'][which];exe=[base,cand][which];dest=d/f'{mode}-{i:03}.jsonl'
  cmd=[str(exe),'--games',str(total),'--start-seed',str(start),'--slice',f'{i//16}/{total//16}','--jobs','1','--deployment-genome','--live-genome',str(gen),'--out',str(dest),'--quiet','--journal',','.join(map(str,seeds)),*settings]
  set_once(dest.with_suffix('.cmd'),json.dumps(cmd)+'\n')
  seal=dest.with_suffix('.sha256')
  if not seal.exists():
   measured=['/usr/bin/time','-l',*cmd]
   set_once(dest.with_suffix('.measured'),json.dumps(measured)+'\n')
   with dest.with_suffix('.log').open('w') as fh:subprocess.run(measured,stdout=fh,stderr=subprocess.STDOUT,check=True)
   seal.write_text(digest(dest)+'\n')
  assert digest(dest)==seal.read_text().strip()
  head[which],arms[which]=load_rows(dest,set(tags),seeds)
  journals[which]=dest
  assert all(Path(str(dest)+'.journal.'+str(s)+'.txt').is_file() for s in seeds)
 a,b=head[0],head[1]
 assert set(a)==set(b)
 assert all(a[k]==b[k] for k in a if k not in ['batch','build']),(list(k for k in a if a[k]!=b[k]))
 for s in seeds:
  x,y=arms[0][s],arms[1][s]
  assert x['game']==y['game']==s-start
  for k in ('seed','seat','civ','player_target','genome','starting_land'):
   assert x[k]==y[k],(s,k,x[k],y[k])
  rows.append((x,y));delta=sorted(k for k in x.keys()|y.keys() if k not in ['cpu_secs','secs','game'] and (k not in x or k not in y or x[k]!=y[k]))
  if delta:changes.append(s)
  paths=[Path(str(journals[j])+'.journal.'+str(s)+'.txt') for j in [0,1]]
  journals_equal=digest(paths[0])==digest(paths[1]);first=None
  if not journals_equal:
   from itertools import zip_longest
   with paths[0].open() as la,paths[1].open() as lb:
    for left,right in zip_longest(la,lb):
     if left!=right:
      first=[left,right];break
  proof.append(dict(seed=s,civ=x['civ'],seat=x['seat'],lane=x['player_target'],win=[x['win'],y['win']],length=[x['turn'],y['turn']],changes=delta,journals_equal=journals_equal,first_difference=first))
 (d/'proof.json').write_text(json.dumps(proof,indent=1)+'\n')
 x=compare(rows)
 print(f"{label} {shape} {len(rows)}/{total} paired, changed {len(changes)}, wins {x['base_wins']}->{x['arm_wins']}, gain/loss {x['flips']}, elapsed {time.monotonic()-t0:.0f}s",flush=True)
assert len(rows)==total and len(proof)==total
x.update(changed_seeds=changes,journal_differences=sum(not q['journals_equal'] for q in proof),proof_hash=digest(d/'proof.json'))
(d/'results.json').write_text(json.dumps(x,indent=1)+'\n')
print('deltas',*(f"{k}: {x[k]['mean']:+.3f} ±{x[k]['se']:.3f}" for k in ('win_pp','cities_lost_100','production_100','science_100','log_cpu_secs_per_turn_pct','log_secs_per_turn_pct')))
