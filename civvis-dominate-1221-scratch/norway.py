import json,glob,collections
def load(t):
    d=glob.glob('logs/*'+t+'Z')[0]
    for l in open(d+'/events.jsonl',errors='replace'): yield l
# upkeep per unit kind, Harald alt v everyone else
def upkeep(t):
    m=collections.defaultdict(collections.Counter); pol=None
    for l in load(t):
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e.get('frame'): continue
            pol=frozenset(p for p in e.get('policies',[]) if 'CONSCRIPTION' in p or 'LEVEE' in p)
            for u in e['units']:
                if u.get('maintenance') is not None: m[u['kind']][(u['maintenance'],','.join(sorted(pol)))]+=1
    return m
for t in ('192525','145845','204318'):
    m=upkeep(t); print(t,{k[5:]:dict(v) for k,v in sorted(m.items())})
print('--- levy quotes in Harald alt')
c=collections.Counter(); ex=[]
for l in load('192525'):
    if 'levy' in l.lower():
        e=json.loads(l); c[e.get('kind')]+=1
        if e.get('kind')!='state' and len(ex)<4: ex.append(l[:400])
        if e.get('kind')=='state' and len(ex)<8:
            i=l.lower().index('levy'); ex.append(l[max(0,i-200):i+200])
print(c); print('\n'.join(ex))
print('--- pillage in Hardrada')
c=collections.Counter(); ex=[]
for l in load('145845'):
    if 'pillage' in l.lower():
        e=json.loads(l); k=e.get('kind'); c[k]+=1
        if k not in('state','tiles','tiles_delta') and len(ex)<6: ex.append(l[:500])
print(c); print('\n'.join(ex))
