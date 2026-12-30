from explain import *
from collections import Counter
for name in sys.argv[1:]:
 d=json.load(open(name+'-summary.json'))
 print('game',d.get('decider_revisions'),d.get("last_turn"),d.get("outcome",{}).get('kind'),d.get('reason'))
 arm=json.load(open('live-latest.json'))['civvis-t12-20261230T'+name+'Z']
 print(arm)
 r=dict(tag='civvis-t12-20261230T'+name+'Z',lane=arm['target'],file=name+'.gz')
 data=[]
 for binary in ['before','after']:
  label='post-'+binary
  replay('./'+binary,label,r,60)
  data.append(list(map(json.loads,gzip.open(label+'/'+name+'.jsonl.gz'))))
  print('strand',Path(label+'/'+name+'.log').read_text().count('Settler is stranded at'))
 print('frames',len(data[0]),'differences',sum(x!=y for x,y in zip(*data,strict=True)))
 for l in gzip.open(r['file']):
  x=json.loads(l)
  if x['kind']=='state' and x.get('frame')==0 and x['turn']in [30,40,50,60,80,100]:
   print(x['turn'],len(x['cities']),len([u for u in x['units'] if u['kind']=='UNIT_SETTLER']),[q['player']for q in x['rivals']if q['at_war']])
