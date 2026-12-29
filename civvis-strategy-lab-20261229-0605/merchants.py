import gzip,json,sys,collections as C,statistics as S
from pairs import LAB,digest
from pathlib import Path
K='GREAT_PERSON_CLASS_MERCHANT';J='PROJECT_ENHANCE_DISTRICT_COMMERCIAL_HUB'
def load(p):return json.loads(p.read_text())
def name(g):return g.get('individual','').replace('GREAT_PERSON_INDIVIDUAL_','')
def game(v):
 t0=Path(v['file']);assert digest(t0)==v['source'];data=[];units={};orders=[]
 with gzip.open(t0) as f:
  for l in f:
   if b'"state"' not in l and b'"order_verified"'not in l:continue
   b=json.loads(l);t=b.get('turn',0)
   if t>110:break
   if b['kind']=='order_verified':
    if J in (b.get('verb')or''):orders.append([t,b.get('subject')])
    continue
   if b['kind']!='state' or b.get('terminal_snapshot'):continue
   for u in b['units']:
    if 'MERCHANT'in u['kind']:units.setdefault(name(u.get('great_person',{})),t)
   offer=(b.get('great_person_offers') or {}).get(K,{})
   person=name(offer)
   if not person:continue
   quotes=[]
   for c in b['cities']:
    offer_item=next((x for x in c.get('buildable',[]) if x['t']==J),None)
    if offer_item:quotes.append(dict(cid=c['id'],turns=offer_item['p'],work=c.get('producing'),progress=c.get('production_progress'),cost=offer_item['c'],name=c['name']))
   data.append(dict(t=t,f=b.get('frame',0),offer=person,can_buy=offer.get('can_patron_faith')or offer.get('can_patron_gold'),cost=(b.get('great_person_costs')or{}).get(K),points=(b.get('great_person_points')or{}).get(K,0),income=(b.get('great_person_points_per_turn')or{}).get(K,0),foreign=(b.get('great_person_rival_points')or{}).get(K,[]),projects=quotes,active=sum(c.get('producing')==J for c in b['cities']),war=any(r.get('at_war') for r in b.get('rivals',[])),mercs=len(units)))
 return dict(tag=v['tag'],lane=v['lane'],frames=data,orders=orders,units=units)
def analyze(a):
 print(len(a),'offers start',C.Counter(x['frames'][0]['offer']if x['frames']else'-'for x in a),'projects proposed/reported',sum(len(x['orders'])for x in a),sum(any(p['active']for p in x['frames'])for x in a))
 by=C.defaultdict(list)
 for q in a:
  f=q['frames']
  for ind in sorted(set(t['offer']for t in f if t['cost'] and t['cost']<=60)):
   rows=[t for t in f if t['offer']==ind];p0,p1=rows[0],rows[-1];last=next((t['t']for t in f if t['t']>=p1['t']and t['offer']!=ind and f.index(t)>f.index(p1)),None)
   has=any(t['projects'] for t in rows);won=ind in q['units']
   valid=[(t['t'],c['turns'],c['cid'],c['name'])for t in rows for c in t['projects'] if not c['work'] and not t['war'] and c['turns'] and 0<c['turns']<(last or 111)-t['t']]
   active=any(t['active']for t in rows);gold=any(t['can_buy'] for t in rows);m=dict(key=q['tag'],won=won,offered=has,active=active,can_buy=gold,valid=valid,ends=last,points=p1['points'],cost=p1['cost']);by[ind].append(m)
 for ind,r in sorted(by.items(),key=lambda v:-len(v[1]))[:8]:
  print(ind,len(r),{k:sum(bool(o[k])for o in r) for k in ['won','offered','active','can_buy','valid']},'lost-open',sum(not o['won']and bool(o['valid']) and o['ends']is not None for o in r))
 return by
if __name__=='__main__':
 cases=load(LAB/'plots-logs/cases.json')
 for g in sys.argv[1:]:
  f=LAB/('merchants-'+g+'.json')
  if not f.exists():f.write_text(json.dumps([game(v)for v in cases.values()if v['label']==g])+'\n')
  r=analyze(load(f));(LAB/('merchant-opportunities-'+g+'.json')).write_text(json.dumps(r,indent=1)+'\n')
