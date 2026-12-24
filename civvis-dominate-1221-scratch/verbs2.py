import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
V=collections.Counter(); G=collections.defaultdict(set); K=collections.Counter(); shown=5; ev=collections.Counter(); evg=collections.defaultdict(set)
for d in sorted(glob.glob(S+'civvis-*')):
    run=os.path.basename(d)[7:]
    p=d+'/decisions.jsonl'
    if os.path.exists(p):
        for l in open(p,errors='replace'):
            try:e=json.loads(l)
            except: continue
            if shown<1: print({k:str(v)[:160] for k,v in e.items()}); shown+=1
            for o in e.get('orders') or []:
                v=str(o.get('verb')); 
                if v.startswith(('BUILDING_','DISTRICT_','UNIT_','TECH_','CIVIC_','PROJECT_','IMPROVEMENT_','POLICY_','PROMOTION_','GOVERNMENT_')): v=v.split('_')[0]+'_*'
                V[(o.get('kind'),v)]+=1; G[(o.get('kind'),v)].add(run)
    for l in []:
        i=l.find('"kind":"'); 
        if '"ctx":"agent"' in l[:4000] or True:
            try:
                e=json.loads(l) if len(l)<20000 else None
            except: e=None
            if e and 'kind' in e: ev[e['kind']]+=1; evg[e['kind']].add(run)
import itertools
R=[(n,len(G[k]),k[0]+':'+k[1]) for k,n in V.most_common() if k[0] not in('order_verified','turn_verified','turn_missing') and n<=300]
print('\n'.join('%d/%d %s'%r for r in R if not r[2].startswith('order_failed'))[:9000])
json.dump([(k,n,len(evg[k])) for k,n in ev.most_common()],open('evkinds.json','w')); print(len(ev))
