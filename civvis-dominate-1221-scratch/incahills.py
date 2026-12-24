import json,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'
def nb(x,y):
    o=y&1
    return [(x+1,y),(x-1,y),(x+o,y+1),(x+o-1,y+1),(x+o,y-1),(x+o-1,y-1)]
for r in ('civvis-t12-20261222T105623Z','civvis-t12-20261222T120844Z','civvis-t12-20261222T173518Z'):
    P={}; seen=set(); 
    for l in open(S+f'logs/{r}/events.jsonl',errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen or t%25: seen.add(t); continue
            seen.add(t); C=collections.Counter(); m=collections.Counter()
            for q,p in P.items():
                if p.get('o')!=0: continue
                T=str(p['t'])[8:]
                if T.endswith('_HILLS'):
                    n=sum('MOUNTAIN' in str(P.get(z,{}).get('t')) for z in nb(*q))
                    C[(T,str(p.get('f') or '-')[8:],'im:'+str(p.get('im') or '')[12:],'d' if p.get('d') else '', str(p.get('r') or '')[9:], n)]+=1
            print(r[-8:],t,sum(p.get('o')==0 for p in P.values()),C.most_common(12))
