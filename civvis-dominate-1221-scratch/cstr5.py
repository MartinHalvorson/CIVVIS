import json,glob,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
hl=collections.defaultdict(C); frac=C(); pal=collections.defaultdict(C); diff=collections.defaultdict(C)
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2]
    for l in open(f,errors='replace'):
        if '"defender_total_strength"' not in l or '"kind": "strike"' in l: continue
        e=json.loads(l); d=e.get('defender') or {}
        if d.get('type')!='district' or d.get('hp') is None: continue
        t=(e['preview'].get('defender_modifier_text') or {}); q=[re.sub(r'\[.*?\]','',x).strip() for a in t.values() for x in a]
        h=[int(re.match(r'([+-]\d+)',x).group(1)) for x in q if 'Damaged' in x]; hp=d['hp']
        w=(200-hp)/20; v=-h[0] if h else 0
        hl[v][hp]+=1; frac['round' if v==round(w) else '', 'floor' if v==int(w) else '', 'ceil' if v==-(-w//1) else '']+=1
        for x in q:
            if 'Palace' in x: pal[x][(e['turn']//25*25)]+=1
            if 'difficulty' in x: diff[run[:12]][x.split()[0],('ours' if d['player']==0 else 'rival')]+=1
print(frac)
for v,c in sorted(hl.items()): print(v,'hp',min(c),'..',max(c),'n',sum(c.values()))
for k,v in pal.items(): print(k,sorted(v.items()))
for k,v in diff.items(): print(k,dict(v))
rows=json.load(open(S+'cstr.json')); U=json.load(open('/Users/civvis/CIVVIS/data/units.json'))
WALL={'BUILDING_WALLS','BUILDING_CASTLE','BUILDING_STAR_FORT','BUILDING_TSIKHE'}
res=collections.defaultdict(C); tot=C()
for r in rows:
    if r['gar'] : continue
    n=sum(1 for d in r['ds'] if d['complete'] and not d['pillaged'] and d['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER'))
    base=max(r['best']-10,10)+2*n+(3 if r['pal'] else 0)
    x=round(r['d']-base-3*len(set(r['b'])&WALL),1); tot[x]+=1
    if x:
        res[x]['best',r['best']]+=1; res[x]['gov',r['gov']]+=1; res[x]['run',r['run']]+=1; res[x]['pal',r['pal']]+=1
        for p in r['pol']: res[x][p]+=1
print('no garrison',sum(tot.values()),tot.most_common(22))
for x,_ in tot.most_common(9):
    if x: print(x,tot[x],[(k,n) for k,n in res[x].most_common(14)])
