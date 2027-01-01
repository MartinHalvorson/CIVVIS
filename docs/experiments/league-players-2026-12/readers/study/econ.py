import gzip,json,os,statistics as st
from concurrent.futures import ProcessPoolExecutor
S=os.path.dirname(os.path.abspath(__file__))
rows={r['tag']:r for r in json.load(open(S+'/rows.json'))}
MARK=(40,60,80,100,120)
def one(tag):
    out={}
    with gzip.open(f'{S}/games/{tag}.gz','rt') as fh:
        for l in fh:
            if '"kind": "state"' not in l: continue
            e=json.loads(l); t=e['turn']
            if t not in MARK or t in out: continue
            cs=e['cities']; ps=e.get('public_stats') or {}
            D=lambda k: sum(1 for c in cs for d in c.get('districts',[]) if d['complete'] and k in d['type'])
            B=lambda k: sum(1 for c in cs if k in c.get('buildings',[]))
            tr=e.get('trade_routes') or []
            rv=[r for r in e.get('rivals',[])]
            out[t]=dict(cities=len(cs),pop=ps.get('population'),prod=ps.get('production'),sci=e['science'],cul=e['culture'],cap=e.get('trade_capacity'),routes=len(tr),
              ch=D('COMMERCIAL')+D('HARBOR'),campus=D('CAMPUS'),iz=D('INDUSTRIAL'),mk=B('BUILDING_MARKET')+B('BUILDING_LIGHTHOUSE'),lib=B('BUILDING_LIBRARY'),
              rp=sum((x.get('yields') or {}).get('production',0) for x in tr),rf=sum((x.get('yields') or {}).get('food',0) for x in tr),rg=sum((x.get('yields') or {}).get('gold',0) for x in tr),
              dom=sum(1 for x in tr if x.get('destination_player')==0),amen=st.mean([c.get('happiness_yield_mult') or 0 for c in cs]) if cs else None,
              rsci=max([r.get('science') or 0 for r in rv] or [0]),rcity=max([(r.get('public_stats') or {}).get('city_count') or 0 for r in rv] or [0]),
              builders=sum(1 for u in e['units'] if u['kind']=='UNIT_BUILDER'))
    return tag,out
if __name__=='__main__':
    with ProcessPoolExecutor(6) as ex: d=dict(ex.map(one,list(rows)))
    json.dump(d,open(S+'/econ.json','w'))
    groups={'all':list(d),'Deity':[t for t in d if 'DEITY' in rows[t]['difficulty']],'Prince':[t for t in d if 'PRINCE' in rows[t]['difficulty']]}
    keys='cities pop prod sci cul cap routes dom rp rf rg ch mk campus lib iz amen rsci rcity builders'.split()
    for g,ts in groups.items():
        print(g,len(ts)); print('turn n '+' '.join(f'{k:>6}' for k in keys))
        for m in MARK:
            q=[d[t][m] for t in ts if m in d[t] and d[t][m]['cities']]
            print(m,len(q),' '.join(f"{st.mean([x[k] or 0 for x in q]):6.1f}" for k in keys))
