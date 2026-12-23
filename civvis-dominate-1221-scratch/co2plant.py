import json,glob,collections,math
from co2 import M,S
L={'COAL':3.28,'OIL':1.96,'URANIUM':0.768}
def dist(a,b,W):
    c=lambda x,y:(x-(y-(y&1))//2,y); best=99
    for s in(-W,0,W):
        q1,r1=c(a[0]+s,a[1]); q2,r2=c(*b); dq,dr=q1-q2,r1-r2; best=min(best,(abs(dq)+abs(dr)+abs(dq+dr))//2)
    return best
def boards():
    for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
        seen=-1;W=0;out=[]
        for l in open(f,errors='replace'):
            if not W and '"width"' in l:
                try: W=json.loads(l).get('width') or 0
                except Exception: pass
            if '"favor_sources"' not in l: continue
            e=json.loads(l)
            if e['turn']==seen: continue
            seen=e['turn']; out.append(e)
        yield f.split('/')[-2][-22:],W or 74,out
def variants(e,W):
    plants=[]
    for c in e['cities']:
        if 'BUILDING_COAL_POWER_PLANT' in c['buildings'] and not any('COAL_POWER' in str(b) for b in (c.get('pillaged_buildings') or [])):
            for d in c['districts']:
                if d['type'] in('DISTRICT_INDUSTRIAL_ZONE','DISTRICT_HANSA','DISTRICT_OPPIDUM') and d['complete'] and not d.get('pillaged'): plants.append(((d['x'],d['y']),c['name']))
    dem=[(c,(c.get('power') or {}).get('temporary') or 0) for c in e['cities']]
    dem=[(c,p) for c,p in dem if p>0]
    tot=sum(p for _,p in dem); r={'empire':math.ceil(tot/4-1e-9),'city':sum(math.ceil(p/4-1e-9) for _,p in dem)}
    near=collections.Counter(); first=collections.Counter(); own=collections.Counter(); ok=True
    for c,p in dem:
        cand=[(dist(q,(c['x'],c['y']),W),i) for i,(q,_) in enumerate(plants)]; cand=[x for x in cand if x[0]<=6]
        if not cand: ok=False; continue
        near[min(cand)[1]]+=p; first[min(i for _,i in cand)]+=p
        mine=[i for i,(q,n) in enumerate(plants) if n==c['name']]; own[mine[0] if mine else min(cand)[1]]+=p
    r['nearest plant']=sum(math.ceil(v/4-1e-9) for v in near.values()); r['first plant']=sum(math.ceil(v/4-1e-9) for v in first.values()); r['own else nearest']=sum(math.ceil(v/4-1e-9) for v in own.values())
    r['ok']=ok; r['plants']=len(plants); r['tot']=tot; return r
if __name__=='__main__':
    score=collections.defaultdict(lambda:[0,0,0.0]); multi=collections.defaultdict(lambda:[0,0,0.0]); n=0
    for g,W,E in boards():
        by={e['turn']:e for e in E}
        for t in sorted(by):
            if t+1 not in by or t+2 not in by: continue
            a,b,c=by[t],by[t+1],by[t+2]
            if any((x.get('climate') or {}).get('co2_ours') is None for x in(a,b,c)): continue
            if any('FOSSIL' in y or y=='BUILDING_POWER_PLANT' for x in(a,b) for ci in x['cities'] for y in ci['buildings']): continue
            fu=lambda e:collections.Counter(M[u['kind']][0][9:] for u in e['units'] if u['kind'] in M for _ in range(M[u['kind']][1]))
            ua,ub=fu(a),fu(b)
            if ua!=ub or set(ua)&{'URANIUM'}: continue
            st=a.get('strategic_resources'); 
            va,vb=variants(a,W),variants(b,W)
            if not va['ok'] or not vb['ok'] or not va['tot'] or va['tot']!=vb['tot']: continue
            d=(c['climate']['co2_ours']-a['climate']['co2_ours'])/2  # lumps*L over two turns
            d-=ua['COAL']*L['COAL']+ua['OIL']*L['OIL']   # two turns of half a lump, over 2
            lumps=d/(2*L['COAL'])*2
            n+=1
            for k in('empire','city','nearest plant','first plant','own else nearest'):
                w=va[k]+vb[k]; ok=abs(lumps-w)<.65
                for T in ([score,multi] if va['plants']>1 and va['empire']!=va['city'] else [score]):
                    T[k][0]+=1; T[k][1]+=ok; T[k][2]+=lumps-w
    print('pairs',n)
    for nme,T in(('all',score),('more than one plant, rounding matters',multi)):
        print(nme); [print('  ',k,v[0],v[1],round(v[1]/max(1,v[0]),3),'mean',round(v[2]/max(1,v[0]),2)) for k,v in T.items()]
