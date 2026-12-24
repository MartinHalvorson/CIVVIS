import json,collections,glob
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
def one(f):
    H=collections.defaultdict(dict); seen=set(); V=collections.Counter(); W=collections.defaultdict(list)
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in seen: continue
            seen.add(t)
            for u in e['units']:
                if u['kind']=='UNIT_BUILDER': H[u['id']][t]=((u['x'],u['y']),u.get('build_charges'))
        elif '"kind": "order_verified"' in l and '"order_kind": "unit"' in l:
            e=json.loads(l)
            if e['subject'] in H: V[e['verb'].split(':')[0]]+=1
    # segments between charge spends
    C=collections.Counter(); seg=[]; life=[]
    for u,h in H.items():
        ts=sorted(h); start=ts[0]; path=[h[start][0]]; life.append((len(ts),h[ts[0]][1],h[ts[-1]][1]))
        for a,b in zip(ts,ts[1:]):
            if b!=a+1: path=[h[b][0]]; continue
            same=h[a][0]==h[b][0]; spent=(h[a][1] or 0)>(h[b][1] or 0)
            C['spent' if spent else 'still' if same else 'walked']+=1
            if not same and not spent and h.get(a-1) and h[a-1][0]==h[b][0] and h[a][0]!=h[b][0]: C['back']+=1
            path.append(h[b][0])
            if spent: seg.append((len(path)-1,len(set(path)))); path=[h[b][0]]
        C['last-charge builders ended with '+str(h[ts[-1]][1])]+=1
    return f.split('/')[-2][11:],C,V,seg,life
if __name__=='__main__':
    R=Pool(8).map(one,sorted(glob.glob(S+'logs/*/events.jsonl')))
    C=collections.Counter(); V=collections.Counter(); seg=[]
    for n,c,v,s,l in R: C+=c; V+=v; seg+=s
    print(C.most_common()); print(V.most_common(12))
    d=collections.Counter(min(x,12) for x,_ in seg); n=sum(d.values()); print('turns between charges',{k:round(d[k]/n,2) for k in sorted(d)}, 'mean',sum(x for x,_ in seg)/n)
    print('long segments: turns v distinct tiles',[ (k,round(sum(b for a,b in seg if a==k)/max(1,sum(a==k for a,b in seg)),1)) for k in (4,6,8,10,14)])
    rows=sorted(((c['back'],n,c['walked'],c['spent'],c['still']) for n,c,*_ in R),reverse=True); print('back, game, walked, spent, still'); [print(*r) for r in rows[:10]]
