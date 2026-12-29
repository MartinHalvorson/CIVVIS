"""Report the target and independent check with the same two removal directions."""
from pairs import LAB
import json,sys
def read(s):return json.loads((LAB/(s+'.json')).read_text())
def x(v):return ("%+.2f ± %.2f"%(v['mean'],v['se'])).replace('-','−')
l=['### Should the first Trader cost Gold or a build?','',
   'Herson buys a first Trader in the opening guide. One CIVVIS rule spends Gold on a Trader when a route is empty. Another reserves time in a city queue. The rules can overlap. Remove each from the same live mixed list at `e70964e73e`. Leave the other in place. A city can still buy or train a Trader. The queue rule also affects Settler replacement and trade during war.','',
   'Keep the 144-map pilot from seed 1868900000 separate from the two fresh blocks of 300 at 1870400000 and 1870500000. For each map, find the first ten-turn snapshot from turn 10 to 100 with a route. Use 110 if none has one. This captures delays and failures to start. A route that ends between snapshots may never appear.','',
   '| Trial | Rule removed | Wins by block | Switched to win / loss | Win change, points | Delay, turns | Route seen by 40, points | Defeat by 100, points |','|---|---|---|---:|---:|---:|---:|---:|']
other=['','| Trial | Rule removed | Turn | Active routes | Production | Population | Science | Culture |','|---|---|---:|---:|---:|---:|---:|---:|']
for name,study in [('Pilot','trade-scout'),('Repeat','trade-check')]:
 if name=='Repeat'and '--pilot' in sys.argv:continue
 m=read(study+'.paired');t=read(study+'-trade')
 for rule,tag in [('Gold','gold-buys-the-idle-trader'),('Queue','trader-fills-the-idle-route')]:
  k=m['by_tag'][tag];blocks=m['blocks'][tag];s=t[tag]
  assert sum(b['n']for b in blocks)==k['n']
  wins=', '.join(f"{b['base_wins']} → {b['arm_wins']}"for b in blocks)
  l.append('| '+' | '.join([name,rule,wins,f"{k['flips']['gains']} / {k['flips']['losses']}",x(k['win_pp']),x(s['first']),x(s['route40']),x(s['early_loss100'])])+' |')
  for turn in ['60','100']:
   a=[s[key+turn] for key in ['trade_routes','production','population','science','culture']]
   n=min(q['n']for q in a);assert all(q['n']==n for q in a)
   other.append('| '+' | '.join([name,rule,turn+(f" ({n})"if n!=k['n']else'')]+list(map(x,a)))+' |')
lines=l+other+['','Parentheses show the available pairs where a snapshot is missing. Both tables give changes after removal. The outcomes come from three runs of each map, with a shared control.']
print('\n'.join(lines[6:10]+lines[-5:]))
if '--pilot'not in sys.argv:(LAB/'trade-comparison.md').write_text('\n'.join(lines)+'\n')
