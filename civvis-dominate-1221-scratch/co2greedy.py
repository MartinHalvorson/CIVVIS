from co2plant import *
def groups(e,W):
    plants=[(d['x'],d['y']) for c in e['cities'] if 'BUILDING_COAL_POWER_PLANT' in c['buildings'] for d in c['districts'] if d['type'] in('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM') and d['complete']]
    dem=[(c['id'] if 'id' in c else c['name'],(c['x'],c['y']),(c.get('power') or {}).get('temporary') or 0) for c in e['cities']]
    return [(p,[i for i,q in enumerate(plants) if dist(q,at,W)<=6]) for _,at,p in dem if p>0]
def greedy(D,order):
    left=collections.Counter(); lumps=0
    cnt=collections.Counter(i for _,r in D for i in r)
    D=sorted(D,key=lambda x:len(x[1])) if order!='listed' else D
    for p,r in D:
        for i in sorted(r,key=lambda i:left[i]): 
            u=min(p,left[i]); left[i]-=u; p-=u
        if p>0:
            i=max(r,key=lambda i:(cnt[i],-i)) if order!='first' else min(r)
            n=math.ceil(p/4-1e-9); lumps+=n; left[i]+=4*n-p
    return lumps
if __name__=='__main__':
    sc=collections.defaultdict(lambda:[0,0,0.]); df=collections.defaultdict(lambda:[0,0]); miss=[]
    for g,W,E in boards():
        by={e['turn']:e for e in E}
        for t in sorted(by):
            if t+1 not in by or t+2 not in by: continue
            a,b,c=by[t],by[t+1],by[t+2]
            if any((x.get('climate') or {}).get('co2_ours') is None for x in(a,b,c)): continue
            if any('FOSSIL' in y or y=='BUILDING_POWER_PLANT' for x in(a,b) for ci in x['cities'] for y in ci['buildings']): continue
            fu=lambda e:collections.Counter(M[u['kind']][0][9:] for u in e['units'] if u['kind'] in M for _ in range(M[u['kind']][1]))
            ua=fu(a)
            if ua!=fu(b) or ua['URANIUM']: continue
            va,vb=variants(a,W),variants(b,W)
            if not va['ok'] or not vb['ok'] or not va['tot'] or va['tot']!=vb['tot']: continue
            lumps=((c['climate']['co2_ours']-a['climate']['co2_ours'])/2-ua['COAL']*L['COAL']-ua['OIL']*L['OIL'])/L['COAL']/2
            D=groups(a,W); v={'empire':va['empire'],'city':va['city'],**{'shared, '+o:greedy(D,o) for o in('fewest','listed','first')}}
            for k,x in v.items():
                ok=abs(lumps-x)<.33; sc[k][0]+=1; sc[k][1]+=ok; sc[k][2]+=lumps-x
                if va['empire']!=va['first plant']: df[k][0]+=1; df[k][1]+=ok
            if abs(lumps-v['shared, fewest'])>=.33: miss.append((g,t,round(lumps,2),v['empire'],v['shared, fewest'],D,dict(ua),a['strategic_resources'].get('RESOURCE_COAL') if isinstance(a['strategic_resources'],dict) else a['strategic_resources']))
    for k,v in sc.items(): print(k,v[0],v[1],round(v[1]/v[0],3),'mean',round(v[2]/v[0],2),'| where a city is out of reach',tuple(df[k]))
    print(len(miss)); print(collections.Counter(m[0] for m in miss).most_common(12)); [print(*m) for m in miss[::max(1,len(miss)//14)]]
