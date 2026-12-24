import json,collections,glob
S='/Users/civvis/civvis-dominate-1221-scratch/'
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    txt=open(f.replace('events.jsonl','summary.json')).read()
    if 'PACHACUTI' not in txt and 'Pachacuti' not in txt: continue
    head=open(f,errors='replace').read(400000)
    P={}; Y=collections.Counter(); n=0; seen=set(); era={}; own=collections.Counter(); C=collections.Counter(); ex=[]
    for l in open(f,errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t)
            m=sum(1 for p in P.values() if p.get('o')==0 and 'MOUNTAIN' in str(p.get('t')))
            for c in e['cities']:
                for q in c.get('worked',[]):
                    p=P.get((q['x'],q['y']),{})
                    if 'MOUNTAIN' in str(p.get('t')):
                        Y[(q['yields']['food'],q['yields']['production'],str(p.get('im'))[12:])]+=1; C[c['name']]+=1
            if t%30==0: print('  t',t,'mountains owned',m,'cities',len(e['cities']))
    im=collections.Counter(str(p.get('im'))[12:] for p in P.values() if p.get('o')==0 and p.get('im'))
    print(f.split('/')[-2],max(seen),Y.most_common(8),C.most_common(5),im.most_common(8))
