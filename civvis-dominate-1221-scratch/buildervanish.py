import json,collections,glob
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
def one(f):
    seen=set(); prev={}; pt=None; L=[]; ev=collections.defaultdict(list); cities={}; pc={}
    for l in open(f,errors='replace'):
        try: k=l[l.index('"kind": "')+9:]; k=k[:k.index('"')]
        except ValueError: continue
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t); cur={u['id']:((u['x'],u['y']),u['build_charges']) for u in e['units'] if u['kind']=='UNIT_BUILDER'}
            cs={(c['x'],c['y']):c.get('name') for c in e['cities']} if e['cities'] and 'x' in e['cities'][0] else {}
            if pt is not None:
                for u,(p,c) in prev.items():
                    if u not in cur and c>1: L.append([f.split('/')[-2][11:],pt,t,u,p,c,'city lost' if p in pc and p not in cs else 'in city' if p in cs else '', e.get('world_era')])
            prev=cur; pt=t; pc=cs
        elif k not in('tiles','state','actions') and ('BUILDER' in l or 'captur' in l.lower() or '"subject"' in l):
            e=json.loads(l); 
            if 'turn' in e: ev[e['turn']].append((k,e.get('verb') or '',e.get('subject') or e.get('unit') or e.get('id'),l[:260] if 'aptur' in l or 'removed' in l or 'lost' in l else ''))
    for x in L:
        x.append([z[:3] for t in range(x[1],x[2]+1) for z in ev[t] if z[2]==x[3]][:5]); x.append([z[3] for t in range(x[1],x[2]+1) for z in ev[t] if z[3]][:2])
    return L
if __name__=='__main__':
    L=[x for q in Pool(6).map(one,sorted(glob.glob(S+'logs/*/events.jsonl'))) for x in q]
    print(len(L)); print('charges',collections.Counter(x[5] for x in L)); print('gap',collections.Counter(x[2]-x[1] for x in L)); print('where',collections.Counter(x[6] for x in L)); print('last order',collections.Counter(x[8][-1][1].split(':')[0]+':'+x[8][-1][0] if x[8] else 'none' for x in L).most_common(10))
    print('games',collections.Counter(x[0] for x in L).most_common(8)); 
    for x in L[::7][:16]: print(x[:9], [y[:200] for y in x[9]])
