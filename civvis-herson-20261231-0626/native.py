"""Check the derived tables without loading the host recordings."""
import collections as co,csv,statistics as st,sys,json,hashlib,re,math
from pathlib import Path
def records(name):
 with open(name+'.csv') as f:return list(csv.DictReader(f))
cases=json.load(open("cases.json"))
assert len({x['tag'] for x in cases})==len(cases)==218
assert all(x['lane']=='science' and len(x['sha'])==64 for x in cases)
for g in ('dev','check'):
 cases_g={x['tag']for x in cases if x['group']==g}
 sample=records(g)
 assert {x['tag']for x in sample}==cases_g
 print(g,len(sample),'starts',dict(sorted(co.Counter(x['outcome'] for x in sample).items())))
 print('victories',dict(sorted(co.Counter(x['victory'] for x in sample if x['outcome']=='win').items())))
 print('diplo',co.Counter(x['dip'] for x in sample))
 for k in ['observed','labturns','poweredturns','grantturns','oxford_started','oxford','oxford_option','education','university','chemistry','rocketry','lab','powered_lab','spaceport']+sorted(k for k in sample[0] if k.startswith('PROJECT')):
  v=[int(r[k]) for r in sample if r.get(k)]
  print(k,len(v),sum(v)if 'turns'in k or k=='observed'else st.median(v) if v else 0)
 print('chemistry to lab',st.median(int(r['lab'])-int(r['chemistry'])for r in sample if r['lab'] and r['chemistry']))
 shown=records('fuel-'+g)
 assert sum(int(x['dark'])for x in shown)==sum(int(x.get('labturns')or 0)-int(x.get('poweredturns')or 0)for x in sample)
 print('dark turns',len(shown),'in reach',sum(int(x['in_reach'])>=2 for x in shown))
 gap=[x for x in shown if int(x['gold'])>=100 and float(x['income'])>=0 and int(x['in_reach'])>=2 and int(x['coal'])<10 and 0<int(x['rate']) and int(x['net'])<=int(x['rate'])<int(x['gross'])]
 for subset in [gap,[x for x in gap if int(x['quote'])>=10]]:
  print('low fuel',len(subset),len({x['tag'] for x in subset}), 'mixed',sum(int(x['oilplants'])>0 for x in subset))
 light=records('lights-'+g)
 for subset in [light,[x for x in light if int(x['matched'])],[x for x in light if int(x['matched']) and int(x['on_second'])]]:
  diffs=[float(r['lab_on'])-float(r['lab_off'])for r in subset]
  city=[float(r['science_on'])-float(r['science_off'])for r in subset]
  print('lights',len(subset),len({x['tag'] for x in subset}),'projects',sum(int(x['via_project'])for x in subset),'positive',sum(x>0 for x in diffs),'>=5',sum(x>=5 for x in diffs),'min/median/max',min(diffs),st.median(diffs),max(diffs),'city median',st.median(city))
 bids=records('actual-'+g)
 print('bids',len(bids),'games',len({x['tag']for x in bids}),'verified',sum(x['verified']=='order_verified'for x in bids),'closed',sum(x['closed']=='True'for x in bids))
 assert all(x['tag']in cases_g and x['reply']in ('','2')for x in bids)
 def verdict(x):
  if not x['reply']:return 'missing'
  assert not int(x['worth'])
  if 0<int(x['payment'])<=int(x['ceiling']):assert int(x['theirs'].split('=')[1].split('x')[0])>=int(x['amount'])
  return 'zero' if not int(x['payment'])else 'over'if int(x['payment'])>int(x['ceiling'])else 'in'
 print('verdict',dict(sorted(co.Counter(map(verdict,bids)).items())))
 for x in bids:
  if verdict(x)=='in':print(x['tag'],x['t'],x['payment'],x['ceiling'])
 if 'early' in sys.argv:continue
 data=json.load(open(g+'-selected.json'))
 assert {x['tag']for x in data['rows']}==cases_g
 assert sum(r['frames']for r in data['rows'])==data['count']
 assert sum(r['changed']for r in data['rows'])==len(data['changes'])
 changes={(r['tag'],r['idx']):r for r in data['changes']}
 audited=records('selected-'+g)
 assert len(audited)==len(changes)==len(data['changes'])
 print('replay',data['count'],'frames',len(changes),'changes',len({k[0]for k in changes}),'games')
 count=co.Counter()
 for x in audited:
  r=changes[x['tag'],int(x['idx'])]
  assert r['turn']==int(x['t']) and r['frame']==int(x['frame'])
  for k in ('drop','add'):
   count.update([(k,a['kind'],a['verb'])for a in r[k]])
  if not int(x['ask']):continue
  assert int(x['peace'])==1 and 10<=int(x['amount'])<=min(int(x['listed']),20) and int(x['cap'])>0
  assert any(o['verb']=='RESOURCE_COAL='+x['amount']and int(o['subject'])==int(x['seller'])and int(o['x'])==int(x['cap'])for o in r['add'])
 print('delta',sorted(count.items()))
 added=[x for x in audited if int(x['ask'])]
 print('asked',len(added),len({(x['tag'],x['t'])for x in added}),len({x['tag']for x in added}),'first',sum(x['frame']=='0'for x in added))
 if added:
  for k in ('net','rate','gross','in_reach','coal','amount','cap','oilplants'):
   vals=[int(x[k])for x in added]
   print(k,min(vals),st.median(vals),max(vals))
if 'early' not in sys.argv and Path('cost.csv').exists():
 for k in ('inst','cycle'):
  a=[100*math.log(int(r[k+'_after'])/int(r[k+'_before'])) for r in records('cost')]
  print(k,len(a),round(st.mean(a),4),round(st.stdev(a)/math.sqrt(len(a)),4))
if 'early' not in sys.argv:
 a=records('stream-check')
 assert len(a)==len(cases)==len({r['tag']for r in a})
 assert len({r['genome']for r in a})==1
 assert all((r['before']==r['selected'])==(int(r['differences'])==0)for r in a)
 assert len(Path('planner-genome.txt').read_text().splitlines())==669
 assert {r['genome']for r in a}=={hashlib.sha256(json.dumps(sorted(Path('planner-genome.txt').read_text().splitlines())).encode()).hexdigest()}
 print('verified stream checks',sum(int(x['frames'])for x in a),sum(int(x['differences'])for x in a))
 print('recorded sales',sum(r['worth']for g in ('dev','check')for r in json.load(open('sales-'+g+'.json'))))
 damaged=set(json.load(open('damaged-plants.json')))
 guard=json.load(open('plant-delta.json'))
 assert {r['tag'] for r in guard['rows'] if r['damage']}==damaged
 assert {r['tag'] for r in guard['rows']}=={x['tag']for x in cases}
 assert not guard['changes'] and guard['count']==sum(r['frames']for r in guard['rows'])
 print('guard',len(damaged),sum(r['frames']for r in guard['rows']if r['damage']),guard['count'])
