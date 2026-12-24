import json,os,collections,sys
f=sys.argv[1]
strikes=[];ver={};tiles=collections.defaultdict(list)
for l in open(f,errors='replace'):
    if '"kind":"strike"' in l and 'AIR_ATTACK' in l: strikes.append(json.loads(l))
    elif '"verb":"AIR_ATTACK"' in l and ('"kind":"order_failed"' in l or '"kind":"order_verified"' in l):
        e=json.loads(l); ver[(e['turn'],e.get('subject'))]=e.get('reason','OK')
    elif '"kind":"tiles' in l:
        e=json.loads(l)
        ps=next((v for v in e.values() if isinstance(v,list) and v and isinstance(v[0],dict)),[])
        for t in ps: tiles[(t.get('x'),t.get('y'))].append((e['turn'],t))
c=collections.Counter()
for s in strikes:
    p=s.get('preview') or {}
    c[(p.get('defender_strength')==-1,p.get('damage_to_defender',0)>0,ver.get((s['turn'],s['unit'])))]+=1
print('(empty tile, damage foreseen, verdict)'); [print('  ',k,n) for k,n in c.most_common()]
keys=collections.Counter(k for h in tiles.values() for _,t in h for k in t); print(keys)
for s in strikes:
    p=s.get('preview') or {}
    if p.get('defender_strength')==-1:
        h=tiles[(s['x'],s['y'])]; b=[x for x in h if x[0]<=s['turn']][-1:]; a=[x for x in h if x[0]>s['turn']][:1]
        g=lambda x:[(q[0],{k:v for k,v in q[1].items() if k not in('ap','cl','ct','f','flooded','fw','i','ri','rv','submerged','t','vis','w','x','y','yl')}) for q in x]
        print(s['turn'],(s['x'],s['y']),s['unit'],ver.get((s['turn'],s['unit'])),'before',g(b),'after',g(a))
