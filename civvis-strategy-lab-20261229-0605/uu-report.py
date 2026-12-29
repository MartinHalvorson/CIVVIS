"""Compare the unique replacements against their own archived decisions and ordinaries."""
from pairs import LAB,digest,compare
from collections import Counter
from pathlib import Path
import sys,json,statistics as st,runpy
finish='finish'in sys.argv
sys.argv=[__file__]
a=runpy.run_path(str(LAB/'armed-audit.py'))
def read(p):return json.loads(p.read_text())
def f(x):return ('%+.2f ± %.2f'%(x['mean'],x['se'])).replace('-','−')
def n(x):return f"{round(x['n']*x['before']/100)} → {round(x['n']*x['after']/100)}"
rows=[];metrics={};allseeds=set();binid=None
out=['### What the change cost on the same maps','',
 'Compare the exact code before and after the civilization correction. Fix the measured civilization and the rest of the list. Within each group of 48, alternate the version that runs first in groups of 16. In the first block, the starts for Nubia are 1867000000 in unassisted Science, 1867200000 in mixed play and 1867400000 in assisted Science. Add 100000 for Maya. For a second block add another 600000 to each first seed. The ordinary control uses 16 mixed maps from 1868200000.','',
 '| Profile | Block | Seat | Pairs | Claims in games | Wins | Gained / lost | Held a city at 100 | Cities lost by 100 |',
 '|---|---:|---|---:|---:|---|---:|---|---:|']
sec=['','| Profile | Block | Military at 60 | Science at 60 | Production at 100 | Cities at 100 | Population at 100 | CPU per turn, % |',
     '|---|---:|---:|---:|---:|---:|---:|---:|']
def report(label,block,name,rows):
 z=a['aggregate'](rows);r=compare([(x,y)for x,y,i in rows]);size=len(rows)
 data=dict(n=size,base=r['base_wins'],test=r['arm_wins'],flips=r['flips'],activation=sum(bool(jobs[x['seed']]['new'])for x,y,k in rows),full=z,compare=r)
 metrics[label+' '+str(block)+' '+name]=data
 if name!='Both':
  out.append(f"| {label} | {block} | {name} | {size} | {data['activation']} | {data['base']} → {data['test']} | {r['flips']['gains']} / {r['flips']['losses']} | {n(z[100]['held'])} | {f(z['cities_lost_100'])} |")
 else:
  sec.append('| '+' | '.join([label,str(block),f(z[60]['military']),f(z[60]['science']),f(z[100]['production']),f(z[100]['cities']),f(z[100]['population']),f(r['log_cpu_secs_per_turn_pct'])])+' |')
  print(label,block,size,data['base'],data['test'],data['flips'],n(z[100]['held']),'loss',f(z['cities_lost_100']),'mil',f(z[60]['military']),'P100',f(z[100]['production']))
jobs={}
for shape,label in [('unassisted','No bonus'),('whole','Mixed'),('science','Bonus')]:
 full=[]
 for block in ([1]if shape=='science'else [1,2]):
  both=[]
  for civ in ['Nubia','Maya']+(['Rome']if block==1 and shape=='whole'else[]):
   name=f'uu-{shape}-{civ}-{block}';d=LAB/name
   if not (d/'claims.json').exists():
    if finish and (block==1 or (d/'results.json').exists()):raise ValueError(name)
    continue
   m=read(d/'manifest.json');modes=set(m['arms'].values())
   assert binid is None or binid==modes
   binid=modes;assert digest(LAB/'tested-bins/uu/gene_screen')in binid
   pack=list(a['gen'](name));c=read(d/'claims.json');assert len(pack)==len(c)==m['n']
   for j in c:
    assert j['seed']not in allseeds
    allseeds.add(j['seed']);jobs[j['seed']]=j
   for x,y,k in pack:assert [x['win'],y['win']]==jobs[x['seed']]['wins']
   report(label,block,civ,pack)
   if civ!='Rome':both+=pack
  if len(both)==96:
   report(label,block,'Both',both);full+=both
 if len(full)==192:report(label,'1 + 2','Both',full)
if finish:
 (LAB/'uu-aggregates.json').write_text(json.dumps(metrics,indent=1)+'\n')
 (LAB/'uu-table.md').write_text('\n'.join(out+sec+['','Both tables use the new code minus the previous code. The second combines equal numbers of Maya and Nubia maps and excludes Rome. CPU is the mean paired log change in processor time per turn, multiplied by 100. The two Science rows differ in both their map samples and the level 2 bonus. A quiet test cannot establish the value of a rule that never ran.'])+'\n')
