import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'; n=0
for d in sorted(glob.glob(S+'civvis-*')):
    last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: 
            if 'spy' in l[:3000].lower() and len(l)<4000 and n<6 and '"kind":"spy' in l: print(l[:900]); n+=1
            continue
        try:e=json.loads(l)
        except: continue
        if e['turn']<130 or e.get('frame'): continue
        sp=[u for u in e['units'] if u['kind']=='UNIT_SPY']
        if sp and last is None: last=1; print(e['turn'],json.dumps(sp[0])[:2500]); print([k for k in e if 'spy' in k.lower() or 'espion' in k.lower()])
    if last: break
