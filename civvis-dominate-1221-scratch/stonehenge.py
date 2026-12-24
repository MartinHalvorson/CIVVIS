import json,glob,os
from collections import Counter
W='BUILDING_STONEHENGE'
L=os.path.expanduser('~/civvis-civ6-runs/'); B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
seen=set(); shown=False
for f in sorted(glob.glob(B+'*/events.jsonl')+glob.glob(L+'control/*/events.jsonl')+glob.glob(L+'control/*/*/events.jsonl')+glob.glob(L+'hotseat/*/*/events.jsonl')+glob.glob(L+'hotseat/*/events.jsonl')):
    n=os.path.basename(os.path.dirname(f))
    if n in seen: continue
    prev=None; had=None; hit=False
    for line in open(f,errors='ignore'):
        if 'available_policies' not in line: continue
        try: d=json.loads(line)
        except Exception: continue
        if d.get('kind')!='state': continue
        if not shown:
            shown=True; print([k for k in d if 'rel' in k or 'proph' in k or 'great' in k or 'faith' in k or 'panth' in k or 'exh' in k])
        own=W in json.dumps([[c.get('buildings'),c.get('wonders')] for c in d.get('cities') or []])
        u=Counter((x.get('type') or x.get('kind') or '?') for x in d.get('units') or [])
        r={k:d.get(k) for k in ('founded_religion','religion_founded','my_religion','religion_type','leader','civ') if k in d}
        ex=[k for k in d if 'exhaust' in k]; e=d.get(ex[0]) if ex else None
        if own and had is False:
            seen.add(n); print(n[-28:],'t',d.get('turn'),'apostle',prev[0].get('UNIT_APOSTLE',0),'->',u.get('UNIT_APOSTLE',0),'prophet',prev[0].get('UNIT_GREAT_PROPHET',0),'->',u.get('UNIT_GREAT_PROPHET',0),'|',prev[1],'|',str(prev[2])[:160]); break
        had=own; prev=(u,r,e)
