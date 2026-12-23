import json,glob,collections,re
rows,_=json.load(open('landed3.json')); gap=lambda x:x['landed']-x['production']*x['model']
want=collections.defaultdict(list)
for x in rows:
    if x['landed']>0: want[x['run']].append(x)
tab=collections.Counter(); left=collections.Counter()
for run,v in want.items():
    last={}
    for line in open(f'logs/{run}/events.jsonl',errors='replace'):
        if not('"kind": "state"' in line or '"kind":"state"' in line): continue
        e=json.loads(line); last.setdefault(e['turn'],[None,None]); s={c['name']:c for c in e.get('cities') or []}
        if last[e['turn']][0] is None: last[e['turn']][0]=s
        last[e['turn']][1]=s
    for x in v:
        t=x['turn']; k='more' if gap(x)>1.5 else 'as ours or nearly'
        a=(last.get(t-1) or [None,None])[1]; first=(last.get(t) or [None,None])[0]
        c=a and a.get(x['city'])
        if not c: tab[k,'no board the turn before']+=1; continue
        if c.get('producing')==x['item']: tab[k,'already building it']+=1; continue
        tab[k,'started it this turn']+=1
        if k=='more' and c.get('production_progress') is not None and (q:=next((b for b in c.get('buildable') or [] if b['t']==c.get('producing')),None)):
            P=(c.get('yields') or {}).get('production') or 0
            spill=c['production_progress']+P*x['model']-q['c']
            left['spill explains the gap' if abs(spill-gap(x))<=2 else 'spill larger' if spill>gap(x) else 'spill smaller']+=1
print(tab); print(left)
