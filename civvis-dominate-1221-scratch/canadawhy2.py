import json
S='/Users/civvis/civvis-dominate-1221-scratch/'
W={'civvis-t12-20261222T180605Z':[(132,'Quebec City'),(132,'Hamilton'),(126,'Montréal'),(156,'Toronto'),(71,'Quebec City')],'civvis-t12-20261222T111250Z':[(126,'Vancouver')]}
for r,w in W.items():
    P={}; H={}; seen=set()
    for l in open(S+f'logs/{r}/events.jsonl',errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t)
            for c in e['cities']:
                nm=c.get('name','')
                H[(t,nm)]=(c['yields'].get('production'),c['pop'],{(q['x'],q['y']):(q['yields'],{k:P.get((q['x'],q['y']),{}).get(k) for k in('t','f','im','r')},{k:v for k,v in q.items() if k not in('yields',)}) for q in c.get('worked',[])},c.get('yield_sources'),c.get('buildings'))
    names={n for _,n in H}
    for t,n in w:
        n=next((x for x in names if x==n or n.upper().replace(' ','_').replace('É','E') in x.upper()),n)
        for d in(-1,0):
            h=H.get((t+d,n))
            if not h: print(r[-8:],t+d,n,'none'); continue
            print(r[-8:],t+d,n,'prod',h[0],'pop',h[1]); 
        a,b=H.get((t-1,n)),H.get((t,n))
        if a and b:
            for k in a[2].keys()|b[2].keys():
                if a[2].get(k)!=b[2].get(k): print('   ',k,a[2].get(k),'->',b[2].get(k))
