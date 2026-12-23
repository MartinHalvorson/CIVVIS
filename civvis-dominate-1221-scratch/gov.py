# aid_gift cooldown and policy_government_pending: do they delay anything? turns between the first refusal and success
import json,os,re,collections,statistics as st
R=os.path.expanduser('~/civvis-civ6-runs/control/'); runs=sorted((d for d in os.listdir(R) if d.startswith('civvis-t')),key=lambda d:re.search(r'\d{8}T\d+Z',d)[0])[-60:]
pend=[];
for d in runs:
    p=R+d+'/events.jsonl'
    if not os.path.exists(p): continue
    run=[]; last=None; gov=None; g=[]
    for l in open(p,errors='replace'):
        if 'policy_government_pending' in l:
            e=json.loads(l)
            if e.get('kind')=='orders': run.append(e['turn'])
        if '"state"' in l and '"government"' in l:
            try:e=json.loads(l)
            except Exception: continue
            if e.get('kind')=='state' and e.get('government')!=gov: gov=e.get('government'); g.append((e['turn'],gov))
    if run:
        ts=sorted(set(run)); pend.append(len(ts))
        if len(pend)<=14: print(d[-18:],'pending turns',ts,'governments',[(t,str(x)[11:]) for t,x in g])
print('games',len(pend),'turns with a refused deck',sum(pend),'median',st.median(pend),'max',max(pend))
