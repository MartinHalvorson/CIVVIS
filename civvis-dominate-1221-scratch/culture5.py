import sys,json,collections
sys.argv=[sys.argv[0],sys.argv[1]]
sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from seats4 import S
for k,t in (('us',110),('p5',110),('p5',90),('p5',130),('p1',110)):
    e=S[k].get(t) or S[k][t+1]
    print('=====',k,t,'leader',(e.get('ctx') or {}) if not isinstance(e.get('ctx'),str) else e['ctx'][:80],'gov',e.get('government'),'policies',e.get('policies'))
    cs=sorted(e['cities'],key=lambda c:-((c.get('yields') or {}).get('culture') or 0))
    if k=='us' : print(json.dumps(cs[0].get('yield_sources'))[:900]); print(cs[0].get('yields'))
    for c in cs[:4]:
        y=c.get('yields') or {}
        print(c['name'],'pop',c['pop'],{a:round(b) for a,b in y.items()},'wonders',[ (w if isinstance(w,str) else w.get('type','')).replace('BUILDING_','')[:16] for w in c.get('wonders') or []][:12],'works',len(c.get('great_works') or []))
        ys=c.get('yield_sources') or {}
        cul=ys.get('culture') or ys.get('YIELD_CULTURE')
        print('   culture sources',json.dumps(cul)[:420])
