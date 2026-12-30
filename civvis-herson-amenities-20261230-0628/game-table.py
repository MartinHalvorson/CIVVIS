"""Create portable table, ON minus OFF. Keep each shape separate."""
from pathlib import Path
import csv,json,sys,re
rows=[]
for profile in sys.argv[1:]:
 folder=Path('sim-'+profile)
 effects=json.load(open(folder/'effects.json'))
 blocks=json.load(open(folder/'block-checks.json'))
 r=json.load(open(folder/'readback.json'))
 log=Path(folder.name+'.log').read_text()
 matches=re.findall(r'Per-block confirmation .`([^`]+)`',log)
 tags=re.findall(r'^\| \d+ \| `(connect-the-luxury|first-luxury-first-2)`',log,re.M)
 statuses=dict(zip(tags,matches))
 assert set(statuses)==set(effects),(statuses,matches,tags)
 for tag,q in sorted(effects.items()):
  fields=dict(profile=profile,tag=tag,commit=r['build']['commit'],seat_bonus=r.get('seat_cheat_level')or 0,victories=r['victories'],status=statuses[tag])
  for i,b in enumerate(q['blocks']):
   for k in ['off','on','up','down']:fields['block'+str(i)+'_'+k]=b[k]
   for k in ['luxuries','amenity_balance','production','science']:
    fields['block'+str(i)+'_'+k+'_t100']=blocks[tag][i][k]['delta']
  for k in ['pairs','off','on','up','down','pp','se','p']:fields[k]=q[k]
  for k in ['production_100','science_100','luxuries_100','amenity_balance_100','log_cpu_secs_per_turn_pct','log_secs_per_turn_pct','score_share']:
   for metric in ['mean','se','n']:fields[k+'_'+metric]=q[k][metric]
  rows.append(fields)
  print(profile,tag,fields['status'],fields['off'],fields['on'],f"{q['pp']:+.2f} ± {q['se']:.2f}",*(f"{q[k]['mean']:+.2f} ± {q[k]['se']:.2f}"for k in ['production_100','science_100','luxuries_100','log_cpu_secs_per_turn_pct']))
with open('paired-games.csv','w')as f:
 w=csv.DictWriter(f,fieldnames=list(rows[0]));w.writeheader();w.writerows(rows)
