"""Observe governor timing without imputing a bonus from a different ruleset."""
from pairs import LAB,digest
from pathlib import Path
import collections as C,gzip,json,statistics as S,sys
def xy(a):return a['x'],a['y']
def head(a):return a['origin_x'],a['origin_y']
def tail(a):return (a['dest_x'],a['dest_y']) if 'dest_x'in a else (a['destination_x'],a['destination_y'])
def magnus(d):
 return next((q for q in d.get('governors',[]) if q['type']=='GOVERNOR_THE_RESOURCE_MANAGER'),{})
def active(d):
 q=magnus(d)
 return bool(q.get('established')and not q.get('neutralized_turns') and q.get('city_player')==0)
def bonus(d):return active(d) and 'GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS' in magnus(d)['promotions']
def unit(q,m):return {u['id']:u for u in q['units'] if u['kind']=='UNIT_'+m}
def scan(info):
 tag=info['tag'];p=Path(info['file']);assert digest(p)==info['source'];c=C.Counter()
 receipts=set();starts=[];seen=set();sight={};prev=None
 with gzip.open(p) as fh:
  for l in fh:
   if b'"kind": "state"'in l or b'"kind":"state"'in l:
    v=json.loads(l);t=v['turn']
    if t>101:break
    if v.get('terminal_snapshot'):continue
    g=magnus(v)
    if t<=100 and t not in seen:
     seen.add(t);rr=v.get('trade_routes',[])
     domestic=[r for r in rr if r['destination_player']==0]
     c['routes']+=len(rr);c['domestic']+=len(domestic);c['turns']+=1
     for level,test in [('hired',bool(g)),('on',active(v)),('promo',bonus(v))]:
      if not test:continue
      c[level]+=1;sight.setdefault(level,t)
      c[level+'_all']+=len(rr);c[level+'_dom']+=len(domestic)
      c[level+'_to']+=sum(tail(r)==xy(g) for r in domestic if 'x'in g)
      c[level+'_from']+=sum(head(r)==xy(g) for r in domestic if 'x'in g)
    if prev is not None and t<=100 and bonus(prev):
     last={(r['trader'],head(r),tail(r))for r in prev.get('trade_routes',[])}
     mg=xy(magnus(prev))
     for r in v.get('trade_routes',[]):
      if (r['trader'],head(r),tail(r)) in last:continue
      tr=unit(prev,'TRADER').get(r['trader'])
      if tr is None or tr['moves']<=0 or xy(tr)!=head(r):continue
      options=[o for o in prev.get('route_options',[])if head(o)==head(r)]
      match=next((o for o in options if tail(o)==tail(r)),None)
      if not match:continue
      c['matched_promo']+=1
      mg_offer=next((o for o in options if tail(o)==mg and o['dest_player']==0),None)
      if not mg_offer:continue
      offer=mg_offer['yields'];chosen=match['yields']
      cities={xy(u):u for u in prev['cities']};origin=cities[head(r)]
      starts.append(dict(tag=tag,t=prev['turn'],f=prev.get('frame',0),at=head(r),trader=r['trader'],city=origin['name'],pop=origin['pop'],surplus=origin['food_surplus'],housing=origin['housing'],amenities=origin['amenities']-origin['amenities_needed'],cash=prev['gold'],net=prev['gold_per_turn'],taken=tail(r)==mg,to=tail(r),magnus=mg,mg_offer=offer,chosen=chosen,own=r['destination_player']==0,highest=all(offer[k]>=chosen[k] for k in chosen) and offer!=chosen))
    prev=v
   elif b'REMOVE_FEATURE'in l and b'order_verified'in l:
    o=json.loads(l)
    if o['kind']=='order_verified'and o.get('order_kind')=='unit'and o.get('verb')=='REMOVE_FEATURE'and o['turn']<=100:
     c['receipts']+=1;receipts.add((o['turn'],o['subject']))
 checks=[]
 if receipts:
  c['unique']=len(receipts);board={};prev=None;updated=set();found=set()
  with gzip.open(p) as fh:
   for l in fh:
    if b'"kind": "tiles"'in l or b'"kind":"tiles"'in l:
     for q in json.loads(l)['plots']:
      pos=xy(q);old=board.get(pos,{})
      if old.get('f')and not q.get('f'):updated.add((pos,old['f'],old.get('oc'),old.get('o')))
      board[pos]=q
    elif b'"kind": "state"'in l or b'"kind":"state"'in l:
     v=json.loads(l)
     if v['turn']>101:break
     if prev:
      for t,id in receipts-found:
       if t!=prev['turn']:continue
       a=unit(prev,'BUILDER').get(id);b=unit(v,'BUILDER').get(id)
       if not a or not b or a['build_charges']!=b['build_charges']+1:continue
       removed=[u for u in updated if u[0]==xy(b)and u[3]==0]
       if len(removed)!=1:continue
       pos,feat,cid,owner=removed[0];city=next((u for u in prev['cities']if u['id']==cid),{})
       if not city:continue
       checks.append(dict(t=t,f=prev.get('frame',0),unit=id,pos=pos,feature=feat,city=city['name'],queue=city.get('producing'),governor=active(prev),magnus=active(prev)and magnus(prev).get('city')==cid))
       found.add((t,id))
     prev=v;updated=set()
 return dict(tag=tag,label=info['label'],lane=info['lane'],last=max(seen),first=sight,counts=dict(c),trades=starts,cleared=checks)
def summary(label,rows):
 c=sum((C.Counter(v['counts']) for v in rows),C.Counter())
 print(label,len(rows),'hired, established, promoted',[(k,len(y),S.median(y)if y else None)for k in ['hired','on','promo']for y in [[r['first'][k]for r in rows if k in r['first']]]])
 a=[z for r in rows for z in r['trades']];b=[z for r in rows for z in r['cleared']]
 print('routes, domestic, eligible all, dom, to, from; match, offer, owned, picked, alternative dominates',*[c[k]for k in ['routes','domestic','promo_all','promo_dom','promo_to','promo_from','matched_promo']],len(a),sum(w['own']for w in a),sum(w['taken']for w in a),sum(w['highest']for w in a))
 print('clear receipts, unique, checked, with Governor, matching',c['receipts'],c['unique'],len(b),sum(q['governor']for q in b),sum(q['magnus']for q in b))
for label in sys.argv[1:]:
 dest=LAB/('magnus-'+label+'.json')
 if not dest.exists():
  d=json.loads((LAB/'plots-logs/cases.json').read_text())
  data=[scan(x)for x in d.values()if x['label']==label]
  dest.write_text(json.dumps(data,indent=1))
 data=json.loads(dest.read_text())
 summary(label,data);summary(label+'-science',[r for r in data if r['lane']=='science'])
