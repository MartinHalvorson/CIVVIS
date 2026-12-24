import json,glob,os
from collections import Counter
W='BUILDING_STONEHENGE'
L=os.path.expanduser('~/civvis-civ6-runs/'); B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
seen=set()
for f in sorted(glob.glob(B+'*/events.jsonl')+glob.glob(L+'control/*/events.jsonl')+glob.glob(L+'control/*/*/events.jsonl')+glob.glob(L+'hotseat/*/*/events.jsonl')+glob.glob(L+'hotseat/*/events.jsonl')):
    n=os.path.basename(os.path.dirname(f))
    if n in seen: continue
    prev=None
    for line in open(f,errors='ignore'):
        if 'available_policies' not in line: continue
        try: d=json.loads(line)
        except Exception: continue
        if d.get('kind')!='state': continue
        c=[c for c in d.get('cities') or [] if W in json.dumps([c.get('buildings'),c.get('wonders')])]
        u=Counter((x.get('type') or x.get('kind') or '?') for x in d.get('units') or [])
        if c and prev is not None:
            seen.add(n); cid=c[0]['id']; pc=prev[1].get(cid,{})
            print(n[-24:],'t',d.get('turn'),'apostle',prev[0].get('UNIT_APOSTLE',0),'->',u.get('UNIT_APOSTLE',0),'prophet',prev[0].get('UNIT_GREAT_PROPHET',0),'->',u.get('UNIT_GREAT_PROPHET',0),'| before',json.dumps(pc.get('faiths'))[:150],'pop',pc.get('pop'),'| after',json.dumps(c[0].get('faiths'))[:150],'pending',prev[2],d.get('prophet_pending')); break
        if c: break
        prev=(u,{x['id']:x for x in d.get('cities') or []},d.get('prophet_pending'))
