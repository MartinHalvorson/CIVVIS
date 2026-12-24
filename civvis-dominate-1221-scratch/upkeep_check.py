import json,glob
d=glob.glob('logs/*192525Z')[0]
rows=[];seen=set()
for l in open(d+'/events.jsonl',errors='replace'):
    if '"favor_sources"' not in l: continue
    e=json.loads(l)
    if e.get('frame') or e['turn'] in seen: continue
    seen.add(e['turn'])
    if e.get('unit_maintenance_total') is None: continue
    disc=e.get('unit_maintenance_discount'); base=[u.get('maintenance') or 0 for u in e['units']]
    net=sum(max(0,b-(disc or 0)) for b in base)
    rows.append((e['turn'],disc,sum(base),net,e['unit_maintenance_total'],any('CONSCRIPTION' in p for p in e.get('policies',[]))))
ok=[r for r in rows if abs(r[3]-r[4])<1e-6]
print('turns',len(rows),'match',len(ok),'discounts',{(r[1],r[5]) for r in rows})
print('mismatch',[r for r in rows if r not in ok][:10])
print('every 12th',[r for r in rows if r[0]%12==0])
print('t84',[r for r in rows if r[0]==84])
