import json,glob,collections,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; Y=sys.argv[1]; lo,hi=float(sys.argv[2]),float(sys.argv[3])
O=[o for o in json.load(open(S+'small.json')) if o[0]==Y and lo<=o[5]<=hi]
g=collections.Counter()
for o in O: g[o[1]]+=o[7]
print(len(O),sum(o[7] for o in O),g.most_common(30))
want=collections.defaultdict(list)
for o in sorted(O,key=lambda o:-o[7])[:14]: want[o[1]].append(o)
for r,os in want.items():
    f=[f for f in glob.glob(S+'logs/*/events.jsonl') if f.split('/')[-2].endswith(r)][0]; civ=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        for o in os:
            if e['turn']==(o[3]+o[4])//2+1:
                for c in e['cities']:
                    if str(c['id'])==str(o[2]) or c['name']==o[2]:
                        print(r,e.get('leader') or e.get('civ') or '',o[2:],'pop',c['pop'],'amen',c['happiness'],[(d['type'][9:],'P' if d['pillaged'] else '') for d in c['districts'] if d['complete']],[b[9:] for b in c['buildings'] if b[9:] in('LIBRARY','UNIVERSITY','RESEARCH_LAB','AMPHITHEATER','MUSEUM_ART','MUSEUM_ARTIFACT','BROADCAST_CENTER','PALACE')],repr((c.get('yield_sources') or {}).get(Y)),'spec',c.get('specialists')); os.remove(o); break
