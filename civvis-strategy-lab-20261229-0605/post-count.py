from collections import Counter
import os,json,glob,sys
from pairs import LAB
root=LAB/(sys.argv[1] if len(sys.argv)>1 else 'post-probe')
trials={};changes=[]
for f in root.glob('*-*.json'):
 if f.name.endswith('-receipts.json'):continue
 d=json.load(f.open())
 for c in d['cases']:
  k=c['tag'],c['turn'],c['uid']
  assert not k in trials
  props=tuple(r[1].split(':')[0] for r in d['orders'] if r[0]=='unit' and r[2]==str(c['uid']))
  other=sum(r[0]=='unit' and r[1]=='UPGRADE' and r[2]!=str(c['uid']) for r in d['orders'])
  trials[k]=dict(c,actions=props,other=other,order='UPGRADE' in props)
posts=[r for q in (LAB/'post-upgrades').glob('*.json') for r in json.load(q.open())['posts']]
assert set(trials)=={(c['tag'],c['turn'],c['uid']) for c in posts if not c['reason']}
for desc,p in [('all',list(trials.values())),('lost',[v for v in trials.values() if v['loss']]),('healthy',[v for v in trials.values() if v['hp']>=60 and v['moves']>0])]:
 print(desc,len(p),len(set((c['tag'],c['uid']) for c in p)),'units',sum(c['verified'] for c in p),'verified',sum(c['order'] for c in p),'predicted',sum(c['other']>0 for c in p),'alternative',Counter(c['actions'] for c in p).most_common(7))
 print('idle',[(v['name'],v['turn'],v['kind'][5:],int(v['gold']-v['cost']),int(v['net']),v['other']) for v in p if v['actions'] in ((),('FORTIFY',))][:5])
print(len(set((c['tag'],c['turn']) for c in trials.values())),'prefixes')
