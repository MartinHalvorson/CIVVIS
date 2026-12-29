"""Summarize only sealed, independently aligned pairs. Keep profile, seed, and source separate."""
from pairs import LAB,digest
from collections import Counter
import json,sys
from pathlib import Path
def read(p):return json.loads(p.read_text())
def delta(q,nd=2):
 if q.get('se')==None: return '—'
 return f"{q['mean']:+.{nd}f} ± {q['se']:.{nd}f}"
labels={'slot':'District slots','mach':'Machinery','repair':'Repair path','guard':'Garrison','uu':'Opening Archer','bundle':'Six corrections'}
prs={'slot':12323,'mach':12352,'repair':12365,'guard':12380,'uu':12404}
f=['### Checks on changes to existing decisions','',
'Both binaries get the same genome for the same seat. Keep the original game index, leader, start, settings and five rivals. Alternate which binary plays first over groups of 16 maps. Run one game at a time. Each entry measures the change from the code in the base column. A matched game can have the same winner, yet a different duration or economy. The count of changed games excludes CPU and elapsed time. A zero difference in a small sample can mean the rule did not affect a single game.','',
'The mixed profile opens every victory and has no seat bonus. The Science profile turns Diplomacy off and uses level 2 seat bonuses. The third profile takes the same Science setup without that assistance. These tests look for regressions. The few wins that change require particular caution.','',
'| Change | Base | Profile | Start seed | Changed / pairs | Wins | Gained / lost | Win change (pp ± SE) | Production at 100 | CPU per turn (log %) | Elapsed per turn (log %) |',
'|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|']
seen=set();n=0
for name in labels:
 kinds=[('whole','Mixed'),('verify','Mixed'),('science','Science'),('unassisted','Unassisted Science')]
 if name=='uu':kinds=[(q+'-'+civ+'-'+rep,title+', '+civ)for q,title in kinds if q!='verify' for civ in ('Maya','Nubia','Rome')for rep in ('1','2')]
 for shape,profile in kinds:
  root=LAB/(name+'-'+shape)
  if not (root/'results.json').exists():continue
  meta=read(root/'manifest.json');z=read(root/'results.json');p=read(root/'proof.json');n+=z['n']
  assert len(p)==z['n']==meta['n']
  assert z['proof_hash']==digest(root/'proof.json') and digest(root/'genome.txt')==meta['genome_sha256']
  assert sum(bool(v['changes']) for v in p)==z['changed']
  assert sum(not v['journals_equal'] for v in p)==z['journal_differences']
  assert sum(1 for v in p if v['win']==[0,1])==z['flips']['gains']
  assert sum(1 for v in p if v['win']==[1,0])==z['flips']['losses']
  assert sum(v['win'][0] for v in p)==z['base_wins'] and sum(v['win'][1] for v in p)==z['arm_wins']
  start=meta['start'];seeds={v['seed'] for v in p}; assert seeds==set(range(start,start+z['n'])) and not seeds&seen;seen|=seeds
  assert ('--seat-cheat-level' in meta['options'])==(profile.split(',')[0]=='Science')
  if name=='uu':assert meta['options'][-2:]==['--seat-civ',shape.split('-')[1]]
  ch=z['flips'];title=labels[name] if name not in prs else f"[{labels[name]}](https://civvis.ai/github/pull/{prs[name]})"
  f.append(f"| {title} | `{meta['source_revision'][:10]}` | {profile} | {start} | {z['changed']} / {z['n']} | {z['base_wins']} → {z['arm_wins']} | {ch['gains']} / {ch['losses']} | {delta(z['win_pp'])} | {delta(z['production_100'])} | {delta(z['log_cpu_secs_per_turn_pct'])} | {delta(z['log_secs_per_turn_pct'])} |")
  print(name,shape,z['changed'],f"of {z['n']}, journals {z['journal_differences']}",delta(z['win_pp']),z['flips'])
print(n,'pairs')
(LAB/'code-checks.md').write_text('\n'.join(f)+'\n')
