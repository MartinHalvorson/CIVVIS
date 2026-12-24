import json,collections,glob
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
def one(f):
    seen=set(); bt=collections.Counter(); moved=collections.Counter(); prev={}; imp=collections.Counter(); K=collections.Counter(); still=collections.Counter(); ch={}
    lead=''
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t); lead=e.get('leader') or lead
            for u in e['units']:
                if u['kind']=='UNIT_BUILDER':
                    b=t//40*40; bt[b]+=1
                    p=prev.get(u['id'])
                    c=u.get('charges',u.get('build_charges'))
                    if p and p[0]==t-1:
                        if p[1]==(u['x'],u['y']) and p[2]==c: still[b]+=1
                    prev[u['id']]=(t,(u['x'],u['y']),c)
        elif '"kind": "improved"' in l: imp[json.loads(l)['turn']//40*40]+=1
        elif '"kind": "order_verified"' in l and '"order_kind": "unit"' in l:
            e=json.loads(l); K[e['verb'].split(':')[0]]+=1
    return f.split('/')[-2][11:],max(seen or [0]),dict(bt),dict(still),dict(imp),K
if __name__=='__main__':
    R=Pool(8).map(one,sorted(glob.glob(S+'logs/*/events.jsonl')))
    T=collections.Counter();U=collections.Counter();I=collections.Counter(); rows=[]
    for n,mx,bt,st,im,K in R:
        for b in bt: T[b]+=bt[b]; U[b]+=st.get(b,0); I[b]+=im.get(b,0)
        rows.append((sum(st.values()),n,mx,sum(bt.values()),sum(im.values())))
    for b in sorted(T): print(f"t{b}-{b+39}: builder-turns {T[b]} stood still {U[b]} ({U[b]/T[b]:.0%}) improvements {I[b]}")
    rows.sort(reverse=True); print('still, game, turns, builder-turns, improvements'); [print(*r) for r in rows[:14]]
