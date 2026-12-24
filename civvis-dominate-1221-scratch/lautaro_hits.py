import glob,json
from five import states,load
for t in ('211604','121758','161709','202908'):
    for f in glob.glob('logs/*'+t+'Z'):
        prev={}; pid=None; hits=[]
        lost={}
        for l in load(t):
            if '"unit_lost"' in l[:3000]:
                e=json.loads(l)
                if e.get('kind')=='unit_lost': lost.setdefault(e['turn'],[]).append((e.get('unit_type') or e.get('type') or e.get('unit'),e.get('x'),e.get('y'),e.get('by') or e.get('killer') or e.get('killed_by')))
        for e in states(t):
            for r in e['rivals']:
                if r.get('leader')=='LEADER_LAUTARO': pid=(r['player'],r.get('at_war'),r.get('golden_age'))
            for c in e['cities']:
                p=prev.get(c['name'])
                if p and p[2]==e['turn']-1:
                    exp=max(0,min(100,p[0]+p[1])); d=c['loyalty']-exp
                    if d<-8: hits.append((e['turn'],c['name'],round(p[0],1),round(p[1],1),round(c['loyalty'],1),'resid',round(d,1),(c['x'],c['y']),lost.get(e['turn']-1),lost.get(e['turn'])))
                prev[c['name']]=(c['loyalty'],c['loyalty_per_turn'],e['turn'])
        print(t,'lautaro',pid,len(hits)); [print('  ',h) for h in hits[:12]]
