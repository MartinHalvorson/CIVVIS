import json,sys,re,collections,sqlite3,os
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
db=sqlite3.connect('file:'+os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")+'?mode=ro',uri=True)
ERA={r[0]:r[1] for r in db.execute('select GreatWorkType,EraType from GreatWorks')}
Y=collections.defaultdict(dict)
for w,k,v in db.execute('select GreatWorkType,YieldType,YieldChange from GreatWork_YieldChanges'): Y[w][k]=v
tab=collections.defaultdict(collections.Counter); ex={}; fields=set(); tot=collections.Counter()
for d in sorted(os.listdir(S+'logs')):
    try: st=y.load_states(S+'logs/'+d)
    except Exception: continue
    last={}
    for t in sorted(st):
        for c in st[t]['cities']:
            gw=c.get('great_works'); src=(c.get('yield_sources') or {}).get('culture')
            key=sorted((w['building'],w['type']) for w in gw or []); same=last.get(c['id'])==key; last[c['id']]=key
            if not gw or src is None or not same: continue
            for w in gw: fields|=set(w)
            m=re.search(r'\+([\d.]+) from GreatWorks',src); got=float(m.group(1)) if m else 0
            cul=lambda w: Y[w['type']].get('YIELD_CULTURE',0)
            other=sum(cul(w) for w in gw if 'MUSEUM' not in w['building'])
            for b in ('BUILDING_MUSEUM_ART','BUILDING_MUSEUM_ARTIFACT'):
                W=[w for w in gw if w['building']==b]
                if not W: continue
                rest=sum(cul(w) for w in gw if w['building']!=b)
                sig=(b[16:],len(W),'artists',len({w['creator'] for w in W}),'types',len({w['object'] for w in W}),'eras',len({ERA.get(w['type']) or w.get('era') for w in W}))
                tab[sig][got-rest]+=1; ex.setdefault((sig,got-rest),(d,t,c['name'],[(w['type'][10:],w['creator'][-24:],w['object'][16:],w.get('era')) for w in W]))
            ours=sum(cul(w) for w in gw); real=other
            for b in ('BUILDING_MUSEUM_ART','BUILDING_MUSEUM_ARTIFACT'):
                W=[w for w in gw if w['building']==b]
                if not W: continue
                per=len({w['creator'] for w in W}); v=3*per+(len(W)-per) if b.endswith('_ART') else sum(cul(w) for w in W)
                if b.endswith('_ART') and len(W)==3 and per==3 and len({w['object'] for w in W})==1: v*=2
                real+=v
                if len(W)==3 and per==3 and len({ERA.get(w['type']) for w in W})==1: ours+=9
            tot[('ours',got==ours)]+=1; tot[('shipped',got==real)]+=1
print(fields); print(tot)
for k,v in sorted(tab.items(),key=lambda kv:-sum(kv[1].values())): print(sum(v.values()),k,dict(v.most_common(5)))
for k in list(ex):
    if k[0][0]=='ARTIFACT' and k[0][1]==3: print(k,ex[k])
