from machine import *
import re,csv
from collections import Counter
def receipts(q):
 tag=q['tag'];offers=[];events=[];seen=[]
 for l in gzip.open(q['file']):
  if len(l)>5400:continue
  if not (b'RESOURCE_COAL'in l or b'RESOURCES:41'in l):continue
  e=json.loads(l)
  if e['kind']=='deal_offer'and e.get('direction')=='buy'and re.fullmatch('RESOURCE_COAL=[0-9]+',e.get('verb','')):offers.append(e)
  elif e.get('direction')=='buy' and e.get('want')=='RESOURCES:41' or e.get('order_kind')=='buy':events.append(e)
 if not offers:return
 states={}
 for l in gzip.open(q['file']):
  if b'"kind": "state"'not in l or b'"frame": 0,'not in l:continue
  x=json.loads(l);t=x['turn']
  if t in states:continue
  labs=[v for v in x['cities']if 'BUILDING_RESEARCH_LAB'in v['buildings'] and 'BUILDING_RESEARCH_LAB'not in v['pillaged_buildings']]
  states[t]=dict(coal=x['strategic_resources'].get('RESOURCE_COAL'),rate=x['strategic_resource_income'].get('RESOURCE_COAL'),gold=x['gold'],gpt=x['gold_per_turn'],labs=len(labs),powered=sum(z['power']['fully_powered']for z in labs))
 for a in offers:
  t=a['turn'];k=a['target'];v=a['verb']
  relevant=[z for z in events if z.get('from',z.get('subject'))==k and z.get('asked_turn',z['turn'])==t]
  res=next((z for z in relevant if z['kind']=='deal_response'and z.get('matches')and z.get('theirs','').startswith('RESOURCES:41=')),{})
  closed=any(z['kind']=='deal_closed'for z in relevant)
  order=next((z['kind']for z in relevant if z['kind'].startswith('order_')and z.get('verb')==v),None)
  row=dict(tag=tag,t=t,target=k,amount=int(v.split('=')[1]),ceiling=a.get('ceiling'),submitted=a.get('submitted'),reply=res.get('action'),worth=res.get('worth'),payment=res.get('pay'),ours=res.get('ours'),theirs=res.get('theirs'),closeable=res.get('closable'),budget=res.get('within_budget'),closed=closed,verified=order)
  for delta,end in [(0,''),(1,'_next'),(2,'_later')]:
   row.update({i+end:b for i,b in states.get(t+delta,{}).items()})
  yield row
if __name__=='__main__':
 sel=group(sys.argv[1])
 if sys.argv[1]=='dev':
  tags={r['run']for r in json.load(open('receipts-dev.json')) if r.get('direction')=='buy'and r.get('verb','').startswith('RESOURCE_COAL')}
  sel=[q for q in sel if q['tag']in tags]
 data=[z for q in sel for z in receipts(q)]
 write_csv('actual-'+sys.argv[1],data)
 print(len(data),len(set(z['tag']for z in data)),Counter(z['verified'] for z in data),sum(z['closed']for z in data))
 print(Counter((z['reply'],z['closeable'],z['budget'])for z in data))
 print([(z['tag'][-7:],z['t'],z['amount'],z['ceiling'],z['payment'],z['coal'],z.get('coal_next'))for z in data[:6]])
 print([z for z in data if z['closed']][:1])
