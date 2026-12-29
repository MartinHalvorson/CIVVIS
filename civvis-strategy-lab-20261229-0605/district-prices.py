"""Exact historical site prices, hints at legal sites and actual outcomes, kept separate by cohort."""
from pathlib import Path
import json,gzip,sys,collections as C,statistics as st
from pairs import LAB,digest
def read(p):return json.loads(p.read_text())
names={'DISTRICT_'+s for s in ('CAMPUS','COMMERCIAL_HUB','INDUSTRIAL_ZONE','HARBOR')}
def xy(c):return c.get('x'),c.get('y')
def scan(g,m):
 f=Path(m['file']);assert digest(f)==m['source']
 tape=read(LAB/'history-replay'/'bundle'/(g+'-1.json'))
 assert tape['inputs']['sha256']==m['source']
 frames=tape['game']['decisions'];j=0
 open_menu={};started={};prices=C.defaultdict(list);hints={};all_sites=C.defaultdict(dict);present=C.defaultdict(set);worked=C.defaultdict(set);verified=set()
 totals=C.Counter()
 with gzip.open(f)as h:
  for line in h:
   if b'"kind":"order_verified"'in line or b'"kind": "order_verified"' in line:
    r=json.loads(line)
    if r['order_kind']=='produce' and r.get('verb')in names:verified.add((r['turn'],int(r['subject']),r['verb']))
   if b'"kind":"state"'not in line and b'"kind": "state"'not in line:continue
   r=json.loads(line)
   if r.get('kind')!='state':continue
   t=r['turn']
   if t>101:break
   at=j;j+=1;date,sub,orders=frames[at];assert (t,r.get('frame')or 0)==(date,sub),(g,t,j)
   if t>100 or r.get('terminal_snapshot'):continue
   cells={}
   for c in r['cities']:
    cid=c['id'];present[cid].add(t);worked[t].update(xy(a) for a in c.get('worked',[]))
    city=(cid,c['x'],c['y']);cells[str(cid)]=city
    options={a['t']:a for a in c['buildable']if a['t'] in names and (a.get('c')or 0)>0}
    districts={a['type']:a for a in c['districts']}
    for typ,a in districts.items():
     key=city,typ;pos=xy(a);all_sites[city].setdefault((typ,pos),(t,at))
     if typ not in names or a.get('complete') is not False:continue
     b=options.get(typ)
     if key not in started:
      started[key]=dict(index=at,t=t,site=pos,name=c['name'],paid=b['c'] if b else None,active=c.get('producing')==typ,invested=b.get('pr') if b else None,earliest=open_menu.get((key,pos)))
     if b and pos==started[key]['site']:prices[key].append((t,b['c']))
    for typ,b in options.items():
     if typ in districts or b.get('pr'):continue
     key=city,typ
     for a in b.get('s',[]):
      site=xy(a)
      if (key,site)not in open_menu:
       open_menu[key,site]=dict(t=t,index=at,price=b['c'],turns=b.get('p'),head=c.get('producing'),work=site in worked[t],pop=c['pop'])
   if t>90:continue
   for w in orders:
    if w[0]!='produce_next'or w[1]not in names:continue
    totals['hints']+=1
    if w[2]not in cells or 'None'in w[3:5]:continue
    typ=w[1];city=cells[w[2]];key=city,typ
    if key in hints:continue
    c=next(c for c in r['cities']if c['id']==city[0])
    if any(a['type']==typ for a in c['districts']):continue
    b=next((a for a in c['buildable']if a['t']==typ and (a.get('c')or 0)>0 and not a.get('pr')),None)
    site=tuple(map(int,w[3:5]))
    if not b or site not in [xy(m)for m in b.get('s',[])]:continue
    hints[key]=dict(t=t,index=at,price=b['c'],site=site,name=c['name'],typ=typ,cid=city[0],work=site in worked[t],n=b.get('n'),turns=b.get('p'),head=c.get('producing'),eta=c.get('production_turns'),war=any(a.get('at_war')for a in r.get('rivals',[])),settler=any(a.get('kind')=='UNIT_SETTLER'for a in r.get('units',[])))
 out=[]
 for (city,typ),v in started.items():
  cid=city[0];a=prices[city,typ];p=v['earliest'];q=v['paid']
  d=dict(**v,typ=typ,cid=cid,price_points=len(set(t for t,b in a)),prices=sorted(set(b for t,b in a)),confirmed=any((v['t']+i,cid,typ)in verified for i in (-1,0)),first_price=None,first_lag=None)
  if p and q and p['t']<v['t']:
   d['first_price']=q-p['price'];d['first_lag']=v['t']-p['t']
  out.append(d)
 for key,v in hints.items():
  city,typ=key;t=v['t'];cid=city[0];z=started.get(key)
  before=[(day,kind,site) for (kind,site),(day,idx) in all_sites[city].items()if idx>v['index']and day<=t+10 and kind!=typ]
  enough=all(x in present[cid] for x in range(t,t+11))
  found=[(day,site) for (kind,site),(day,idx) in all_sites[city].items()if idx>v['index'] and day<=t+10 and kind==typ]
  v.update(complete_followup=enough,earlier_other=sorted(before),lag=None,delta=None,placed=None,worked_while_waiting=None)
  if found:
   day,pos=min(found);v['lag']=day-t;v['placed']=pos;result='same'if pos==v['site']else 'different'
   v['earlier_other']=[b for b in sorted(before)if b[0]<day]
   if z and z['t']==day and z['site']==pos and z['paid'] and result=='same':v['delta']=z['paid']-v['price']
   v['worked_while_waiting']=sum(pos in worked[u]for u in range(t,day))
  elif not enough:result='incomplete'
  elif before:result='another'
  else:result='none'
  v['result']=result
 return dict(tag=g,source=m['source'],label=m['label'],lane=m['lane'],n=j,totals=totals,hints=list(hints.values()),starts=out)
if __name__=='__main__':
 cases=read(LAB/'plots-logs/cases.json')
 for cohort in sys.argv[1:]:
  res=[];dest=LAB/f'district-prices-{cohort}.json'
  for g,m in cases.items():
   if not(cohort==m['label'] or cohort=='pilot'and m['lane']=='science'):continue
   x=scan(g,m);res.append(x)
   print(m['label'],g,len(x['starts']),len(x['hints']),flush=True)
   if cohort=='pilot'and len(res)==3:break
  dest.write_text(json.dumps(res,indent=1)+'\n')
