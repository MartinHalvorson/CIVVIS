import json,glob,collections
from multiprocessing import Pool
S='/Users/civvis/civvis-dominate-1221-scratch/'
def go(f):
    rows={}; conv=collections.Counter()
    for l in open(f,errors='replace'):
        if 'CONVERT_REACTOR' in l and '"favor_sources"' not in l: conv['mentions']+=1
        if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]=e
    n=0; idle=[]; dark=0; lost=collections.Counter(); prod=collections.Counter()
    for t,e in sorted(rows.items()):
        r=e.get('strategic_resources') or {}
        d=[c for c in e['cities'] if (c.get('power') or {}).get('required') and not c['power'].get('fully_powered')]
        if not d: continue
        n+=1; dark+=len(d)
        cr=r.get('RESOURCE_COAL',0)
        oil=r.get('RESOURCE_OIL',0); ur=r.get('RESOURCE_URANIUM',0)
        pl=sum(1 for c in e['cities'] for b in c['buildings'] if 'POWER' in b)
        if (oil>=8 or ur>=3): idle.append((t,len(d),cr,oil,ur,pl))
        for c in d:
            for b in c['buildings']:
                if b=='BUILDING_RESEARCH_LAB': lost['science']+=5
                if b=='BUILDING_FACTORY': lost['production']+=3
                if b=='BUILDING_STOCK_EXCHANGE': lost['gold']+=7
                if b=='BUILDING_BROADCAST_CENTER': lost['culture']+=4
    return f.split('/')[-2][-17:],n,dark,len(idle),idle[:1]+idle[len(idle)//2:len(idle)//2+1]+idle[-1:],dict(lost),dict(conv),max(rows) if rows else 0
if __name__=='__main__':
    with Pool(6) as p: R=p.map(go,sorted(glob.glob(S+'logs/*/events.jsonl')))
    R=[r for r in R if r[1]]
    print(len(R),'games with a dark city; turns',sum(r[1] for r in R),'city-turns',sum(r[2] for r in R),'| turns with oil>=8 or uranium>=3 idle',sum(r[3] for r in R))
    for r in sorted(R,key=lambda r:-r[2]): print(r)
