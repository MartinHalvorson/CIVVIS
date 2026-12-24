import json,glob,collections
def nb(x,y,W=None):
    o=y&1
    return [(x+dx,y+dy) for dx,dy in ([(1,0),(-1,0),(o,1),(o-1,1),(o,-1),(o-1,-1)])]
LUX=set('AMBER CINNAMON CITRUS CLOVES COCOA COFFEE COTTON DIAMONDS DYES FURS GYPSUM HONEY INCENSE IVORY JADE MARBLE MERCURY OLIVES PEARLS SALT SILK SILVER SPICES SUGAR TEA TOBACCO TRUFFLES WHALES WINE TURTLES'.split())
for g in ('095224','130308'):
    f=glob.glob(f'logs/*T{g}Z')[0]+'/events.jsonl'
    T={}; cath=None; W=None; seen=collections.defaultdict(list)
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l)
            for r in e['rivals']:
                if r.get('leader')=='LEADER_CATHERINE_DE_MEDICI_ALT': cath=r['player']
        elif '"kind": "tiles' in l or '"kind":"tiles' in l:
            e=json.loads(l); W=e.get('width') or W
            for t in next((v for v in e.values() if isinstance(v,list) and v and isinstance(v[0],dict)),[]):
                k=(t['x'],t['y']); T.setdefault(k,{}).update(t); T[k]['turn']=e['turn']
                r=(t.get('r') or '').replace('RESOURCE_','')
                if cath is not None and t.get('o')==cath and t.get('im') and r in LUX and t.get('yl') and t.get('vis'):
                    ad=[(T.get(((a)%W,b)) or {}) for a,b in nb(*k)]
                    near=sorted({(a.get('d') or a.get('im') or '').replace('DISTRICT_','').replace('IMPROVEMENT_','') for a in ad if a.get('d')=='DISTRICT_THEATER' and a.get('dc') or a.get('im')=='IMPROVEMENT_CHATEAU'})
                    seen[(r,t['im'].replace('IMPROVEMENT_',''),bool(t.get('p')),tuple(near))].append((e['turn'],k,t['yl']))
    print(g,'player',cath,'width',W,'theaters',sum(1 for t in T.values() if t.get('o')==cath and t.get('d')=='DISTRICT_THEATER'),'chateaux',sum(1 for t in T.values() if t.get('im')=='IMPROVEMENT_CHATEAU'))
    for k,v in sorted(seen.items()): print('  ',k,len(v),v[0],v[-1])
