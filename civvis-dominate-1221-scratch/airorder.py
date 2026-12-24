import json,os,collections,sys
f=sys.argv[1]
state={};S=[];pend=[]
for i,l in enumerate(open(f,errors='replace')):
    if '"kind":"tiles' in l or '"kind": "tiles' in l:
        e=json.loads(l)
        ps=next((v for v in e.values() if isinstance(v,list) and v and isinstance(v[0],dict)),[])
        for t in ps:
            xy=(t.get('x'),t.get('y')); 
            for s in pend:
                if s['xy']==xy and 'after' not in s: s['after']=(e['turn'],t)
            state[xy]=(e['turn'],e.get('frame'),t)
    elif 'AIR_ATTACK' in l[:900] and ('"kind":"strike"' in l or '"kind": "strike"' in l):
        e=json.loads(l); p=e.get('preview') or {}
        if p.get('defender_strength')==-1:
            s={'turn':e['turn'],'xy':(e['x'],e['y']),'unit':e['unit'],'before':state.get((e['x'],e['y']))}; pend.append(s)
def what(t): return (t.get('d') or t.get('im') or 'nothing').replace('DISTRICT_','').replace('IMPROVEMENT_','')
c=collections.Counter()
for s in pend:
    b=s['before']; a=s.get('after'); bp=b[2].get('p') if b else None; ap=a[1].get('p') if a else None
    k='already pillaged' if bp else ('pillaged by it' if ap else ('no later look' if a is None else 'still whole after'))
    c[k]+=1; print(s['turn'],s['xy'],s['unit'],what(b[2]) if b else None,'seen t%s'%(b[0] if b else None),'pillaged' if bp else 'whole','-> t%s'%(a[0] if a else None),what(a[1]) if a else None,'pillaged' if ap else 'whole','::',k)
print(c)
