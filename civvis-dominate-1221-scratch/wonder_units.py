# For each real game: units and religion before and after our seat finished a given Wonder
import json,glob,os,sys
from collections import Counter
W=sys.argv[1]; K=sys.argv[2]
L=os.path.expanduser('~/civvis-civ6-runs/'); B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
seen=set()
for f in sorted(glob.glob(B+'*/events.jsonl')+glob.glob(L+'control/*/events.jsonl')+glob.glob(L+'control/*/*/events.jsonl')+glob.glob(L+'hotseat/*/*/events.jsonl')+glob.glob(L+'hotseat/*/events.jsonl')):
    n=os.path.basename(os.path.dirname(f))
    if n in seen: continue
    prev=None; had=None
    for line in open(f,errors='ignore'):
        if 'available_policies' not in line: continue
        try: d=json.loads(line)
        except Exception: continue
        if d.get('kind')!='state': continue
        own=W in json.dumps([[c.get('buildings'),c.get('wonders')] for c in d.get('cities') or []])
        u=Counter((x.get('type') or x.get('kind') or '?') for x in d.get('units') or [])
        if own and had is False:
            seen.add(n); print(n[-30:],'t',d.get('turn'),K,prev[0].get(K,0),'->',u.get(K,0),'religion',prev[1],'->',d.get('religion'),'prophets',prev[0].get('UNIT_GREAT_PROPHET',0),'->',u.get('UNIT_GREAT_PROPHET',0)); break
        had=own; prev=(u,d.get('religion'))
