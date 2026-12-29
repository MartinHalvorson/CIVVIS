"""Pair by identical histories, equal weight per game. Measure child CPU using counters recorded at playback."""
import json,math,sys
from pairs import LAB,digest,summary
def read(p):return json.loads(p.read_text())
for profile in sys.argv[1:]:
 p=LAB/'history-replay'/profile
 games=read(p/'comparison.json')['games']
 names=sorted(k.name.removesuffix('-0.json')for k in p.glob('*Z-0.json'));assert len(names)==games
 for field in ['cpu','wall']:
  data=[]
  for name in names:
   a,b=[read(p/f'{name}-{v}.json')for v in (0,1)]
   assert a['inputs']['sha256']==b['inputs']['sha256']
   assert all(not r['game']['trouble']for r in [a,b])
   assert a['inputs']['forces']==b['inputs']['forces'] and a['inputs']['lane']==b['inputs']['lane']
   assert len(a['game']['decisions'])==len(b['game']['decisions'])
   data.append((a[field],b[field]))
  r=summary([100*math.log(b/a)for a,b in data]);print(profile,field,games,'%.2f→%.2fs'%(sum(x for x,y in data),sum(y for x,y in data)),'log %% %+.2f ±%.2f'%(r['mean'],r['se']))
