import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
d=glob.glob(S+'*20261222T115503*')[0]; prev=None; last=None; first=True
dec={}
for l in open(d+'/decisions.jsonl',errors='replace'):
    e=json.loads(l); t=int(e['decision']['turn'])
    for o in e['orders']:
        if 'route' in json.dumps(o).lower() or o.get('verb') in('TRADE_ROUTE','MAKE_TRADE_ROUTE'): dec.setdefault(t,[]).append((o['kind'],o.get('verb'),o.get('subject'),o.get('x'),o.get('y')))
for l in open(d+'/events.jsonl',errors='replace'):
    if '"favor_sources"' not in l: continue
    e=json.loads(l)
    if e.get('frame') or e['turn']==last: continue
    last=e['turn']
    if first: first=False; print([k for k in e if any(w in k for w in('trade','route','tech','research'))]); print({k:(v if len(str(v))<200 else str(v)[:300]) for k,v in e['cities'][0].items() if 'plot' in k or 'tile' in k or 'own' in k} if e['cities'] else 'no city')
    tr=[(u['x'],u['y']) for u in e['units'] if u.get('kind')=='UNIT_TRADER']
    cap={k:e[k] for k in e if ('trade' in k or 'route' in k) and isinstance(e[k],(int,float))}
    row=(len(e['cities']),tr,cap,'TECH_POTTERY' in json.dumps(e.get('techs')),'CIVIC_FOREIGN_TRADE' in json.dumps(e.get('civics')))
    if row!=prev and e['turn']<70: print(e['turn'],row,dec.get(e['turn'],'')); prev=row
