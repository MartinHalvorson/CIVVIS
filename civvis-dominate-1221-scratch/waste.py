import json,glob,collections,statistics as S
from multiprocessing import Pool
B=[(1,40),(41,80),(81,120),(121,160),(161,400)]
def one(f):
    last={}; 
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); last[e['turn']]=e     # the last state row of the turn: after our orders
    R=[]
    for t,e in sorted(last.items()):
        b=next(i for i,(a,z) in enumerate(B) if a<=t<=z); c=e['cities']; n=max(1,len(c))
        idle=sum(not x.get('producing') for x in c)
        gov=(e.get('governor_points') or 0)-(e.get('governor_points_spent') or 0)
        slots=(e.get('policy_slots') or 0)-len([p for p in e.get('policies') or [] if p])
        spies=sum(u['kind']=='UNIT_SPY' for u in e['units'])
        R.append((b,dict(idle_cities=idle/n,free_routes=max(0,(e.get('trade_capacity') or 0)-len(e.get('trade_routes') or [])),trade_capacity=e.get('trade_capacity') or 0,governor_titles=max(0,gov),envoys=e.get('envoys_free') or 0,empty_slots=max(0,slots),spy_room=max(0,(e.get('spy_capacity') or 0)-spies),gold=e.get('gold') or 0,gold_income=e.get('gold_per_turn') or 0,faith=e.get('faith') or 0,favor=e.get('favor') or 0,no_research=not e.get('research'),no_civic=not e.get('civic'))))
    return f.split('/')[-2],R
if __name__=='__main__':
    A=collections.defaultdict(lambda: collections.defaultdict(list)); PG=collections.defaultdict(list)
    with Pool(6) as p:
        for g,R in p.imap_unordered(one,sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'))):
            for b,d in R:
                for k,v in d.items(): A[k][b].append(float(v))
            for k in ('free_routes','governor_titles','envoys','empty_slots','spy_room'): PG[k].append(sum(d[k] for _,d in R))
    print('%-16s'%'mean per turn',*['t%d-%d'%x for x in B],sep='\t')
    for k in A: print('%-16s'%k,*['%.2f'%S.mean(A[k][b]) if A[k][b] else '-' for b in range(5)],sep='\t')
    print('median gold',*['%.0f'%S.median(A['gold'][b]) for b in range(5)],'median faith',*['%.0f'%S.median(A['faith'][b]) for b in range(5)])
    for k,v in PG.items(): print(k,'turns unused per game: median',S.median(v),'mean %.1f'%S.mean(v),'worst',max(v))
