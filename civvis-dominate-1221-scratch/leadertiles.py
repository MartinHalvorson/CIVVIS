import json,glob,collections
for f in sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')):
    S=open(f.replace('events.jsonl','summary.json')).read(); L=next((x for x in('LEADER_PACHACUTI','LEADER_LAURIER') if '"leader": "'+x+'"' in S),'')
    if L not in('LEADER_PACHACUTI','LEADER_LAURIER'): continue
    P={}; last=None; W=collections.Counter(); Y=collections.Counter(); IM=collections.Counter(); ref=collections.Counter(); T=0; seen=set()
    for l in open(f,errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"favor_sources"' in l:
            e=json.loads(l)
            if e['turn'] in seen: continue
            seen.add(e['turn']); last=e; T+=1
            for c in e['cities']:
                for w in c.get('worked') or []:
                    p=P.get((w['x'],w['y']),{}); t=str(p.get('t'))
                    k='mountain' if 'MOUNTAIN' in t else 'tundra' if 'TUNDRA' in t else 'snow' if 'SNOW' in t else None
                    if k:
                        W[k]+=1; Y[(k,t[8:],p.get('im'),p.get('f'),p.get('r'),json.dumps({a:b for a,b in w.items() if a not in('x','y')})[:110])]+=1
        elif 'improve_refused' in l and ('TUNDRA' in l or 'FARM' in l): ref[l[:0]]+=1
    own=[p for p in P.values() if p.get('o')==0]; 
    print('\n',L,f.split('/')[-2][-20:],'turns',T,'cities',len(last['cities']),'score',last['score'],'worked plots',dict(W)); print('  owned at the end',collections.Counter(('mountain' if 'MOUNTAIN' in str(p.get('t')) else 'tundra' if 'TUNDRA' in str(p.get('t')) else 'snow' if 'SNOW' in str(p.get('t')) else 'other',p.get('im')) for p in own).most_common(12))
    for k,n in Y.most_common(9): print('  ',n,*k)
