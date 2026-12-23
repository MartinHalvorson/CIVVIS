import json,sys,re,collections,sqlite3,os
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
db=sqlite3.connect('file:'+os.path.expanduser("~/Library/Application Support/Sid Meier's Civilization VI/Firaxis Games/Sid Meier's Civilization VI/Cache/DebugGameplay.sqlite")+'?mode=ro',uri=True)
ERA={r[0]:r[1] for r in db.execute('select GreatWorkType,EraType from GreatWorks')}
Y=collections.defaultdict(dict)
for w,k,v in db.execute('select GreatWorkType,YieldType,YieldChange from GreatWork_YieldChanges'): Y[w][k]=v
fit=collections.Counter(); ex=collections.defaultdict(list); full=collections.Counter()
for d in sorted(os.listdir(S+'logs')):
    try: st=y.load_states(S+'logs/'+d)
    except Exception: continue
    for t,s in st.items():
        for c in s['cities']:
            gw=c.get('great_works'); src=(c.get('yield_sources') or {}).get('culture')
            if not gw or src is None: continue
            m=re.search(r'\+([\d.]+) from GreatWorks',src); got=float(m.group(1)) if m else 0
            base=sum(Y[w['type']].get('YIELD_CULTURE',0) for w in gw)
            same=era=False; bonus_same=bonus_era=0; dup=0
            for b in ('BUILDING_MUSEUM_ART','BUILDING_MUSEUM_ARTIFACT'):
                W=[w for w in gw if w['building']==b]
                if len(W)<3: continue
                per=len({w['creator'] for w in W}); typ=len({w['object'] for w in W}); er=len({ERA.get(w['type']) for w in W}); v=sum(Y[w['type']].get('YIELD_CULTURE',0) for w in W)
                full[(b,'persons',per,'types',typ,'eras',er)]+=1
                if b.endswith('ART'):
                    if per==3 and typ==1: bonus_same+=v
                    if per==3 and er==1: bonus_era+=v
                else: dup+=1
            fit[('shipped rule',got==base+bonus_same)]+=1; fit[('our rule',got==base+bonus_era)]+=1; fit[('never themed',got==base)]+=1
            if got!=base+bonus_same and len(ex[d])<2: ex[d].append((t,c['name'],got,base,bonus_same,[(w['building'][9:],w['object'][17:],w['creator'][32:-5],w['type'][10:]) for w in gw]))
print(fit); print(full.most_common(14))
for d in list(ex)[:9]:
    for e in ex[d][:1]: print(d,e)
