import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
g={(r['run'],r['turn'],r['name']):r for r in json.load(open(S+'grow.json'))}
hs=json.load(open(S+'drift_hs.json')); key=lambda s:s.replace('BUILDING_','').lower()
allr=[r for r in g.values()]
def F(r): return {key(b) for b in r['buildings']}|{'D:'+d[0][9:]+('' if d[1] else '(un)')+('(pill)' if d[2] else '') for d in r['dist']}|{'P:'+p[7:] for p in r['pol'] or []}|{'X:'+key(p) for p in r['pill'] or []}|{'G:'+str(r['gov'])[11:],'PB:'+str(r.get('pantheon_active'))[7:]}
base=C()
for r in allr: base.update(F(r))
def show(k):
    v=[g.get((a,b,c)) for a,b,c in hs.get(k,[])]; v=[x for x in v if x]
    if not v: return
    print('==',k,len(v),'civ',C(x['civ'][13:] for x in v).most_common(6),'runs',len({x['run'] for x in v}))
    # which building/district/policy is over-represented
    n=len(v); c=C()
    for r in v: c.update(F(r))
    top=sorted(c,key=lambda b:-(c[b]/n)*(c[b]/n)/(base[b]/len(allr)+.02))[:9]
    print('   ',[(b,f"{100*c[b]//n}% v {100*base[b]//len(allr)}%") for b in top])
    for x in v[:2]: print('    eg',x['run'][-16:],x['turn'],x['name'],'host',{q[13:]:x[q] for q in x if q.startswith('housing_from') and x[q]})
for k in ('buildings|-1.0','buildings|-2.0','buildings|-3.0','buildings|1.0','buildings|2.0','buildings|3.0','buildings|6.0','districts|-2.0','water|-3.0','water|-2.0','water|1.0','water|3.0','civics|1.0','civics|2.0','improvements|1.0'): show(k)
