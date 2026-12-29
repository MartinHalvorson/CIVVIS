"""Summarize disjoint code checks. Verify all maps whose win flipped."""
from pairs import LAB,digest
from pathlib import Path
import json
def read(p):return json.loads(p.read_text())
def get(name):return (LAB/(name+'.md')).read_text().strip()
def val(z):return ('%+.2f ± %.2f'%(z['mean'],z['se'])).replace('-','−')
lines=['### Playing the six changes forward','',
       'Alternate the two versions in groups of 16 matched games. A change in the decision journal may be a different description of the same move. Count a game as changed only if the measured game row changes beyond timing. Keep the three profiles separate. The uncertainty here is one paired standard error. The full table includes conservative win intervals even where no game changed winner.','',
       '| Setting | Start | Different journals | Different games | Wins / pairs | Gains / losses | Cities lost by 100 | Production at 100 |',
       '|---|---:|---:|---:|---:|---:|---:|---:|']
public=['Play the same two versions on the following starts. The games use the profiles above. A different journal can be a change in wording alone. Count the games in which measured results changed beyond timing.','',
       '| Setting | First seed | Changed games / pairs | Wins | Gain / loss | Change (points, 95% interval) |','|---|---:|---:|---|---:|---|']
table=read(LAB/'comparisons.json');flips=[]
for label,title in [('whole','Mixed'),('unassisted','Science without bonus'),('science','Science with bonus')]:
 d=LAB/('bundle-'+label);q=read(d/'results.json');m=read(d/'manifest.json')
 assert digest(d/'proof.json')==q['proof_hash'] and digest(LAB/'bundle.patch')==m['patch']
 changed=q['changed'];n=q['n'];wins=f"{q['base_wins']} → {q['arm_wins']}"
 assert len(read(d/'proof.json'))==n
 delta=f"{q['flips']['gains']} / {q['flips']['losses']}"
 record=read(d/'swings.json')
 assert len(record)==sum(q['flips'].values())
 for r in record:
  assert r['results'][0]['win']!=r['results'][1]['win']
  flips.append(r['seed'])
  print(title,r['seed'],r['civ'],r['start'],r['changes'])
 row=[title,str(m['start']),str(q['journal_differences']),str(changed),f'{wins} / {n}',delta,val(q['cities_lost_100']),val(q['production_100'])]
 lines.append('| '+' | '.join(row)+' |')
 c,=[a for a in table if a['run']==d.name]
 assert c['pairs']==n and c['changed_rows']==changed
 ci=('%+.2f (%+.2f to %+.2f)'%(c['delta_pp'],c['lower95_pp'],c['upper95_pp'])).replace('-','−')
 public.append('| '+' | '.join([title,str(m['start']),f'{changed} / {n}',wins,delta,ci])+' |')
if flips!=[1870800034]:
 lines+=['',get('additional-swings')];public+=['',get('public-swings')]
lines+=['',get('babylon')]
public+=['',get('public-babylon')]
(LAB/'combined-outcomes.md').write_text('\n'.join(lines)+'\n')
(LAB/'public-combined.md').write_text(get('public-combined-base')+'\n\n'+'\n'.join(public)+'\n')
