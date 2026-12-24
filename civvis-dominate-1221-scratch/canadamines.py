import json,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'
for r in ('civvis-t12-20261222T111250Z','civvis-t12-20261222T180605Z'):
    P={}; C=collections.Counter(); own=set(); last=0
    for l in open(S+f'logs/{r}/events.jsonl',errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"favor_sources"' in l:
            last=json.loads(l)['turn']
    T=collections.Counter()
    for p in P.values():
        if p.get('o')==0 and str(p.get('t'))[8:].startswith(('TUNDRA','SNOW')): T[(str(p['t'])[8:],str(p.get('f') or '')[8:],str(p.get('im') or '')[12:])]+=1
    print(r,last,sum(1 for p in P.values() if p.get('o')==0),T.most_common(14))
