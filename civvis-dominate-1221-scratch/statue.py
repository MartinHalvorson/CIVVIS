# Units our seat gained on the turn a given Wonder was finished
import json,glob,os,re,sys
W=sys.argv[1]; L=os.path.expanduser('~/civvis-civ6-runs/control/'); B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
files=sorted(set(glob.glob(L+'*/events.jsonl')+glob.glob(L+'*/*/events.jsonl')+glob.glob(B+'*/events.jsonl')))
for f in files:
    prev=None; had=False; n=0
    for line in open(f,errors='ignore'):
        if 'available_policies' not in line: continue
        try: d=json.loads(line)
        except Exception: continue
        if d.get('kind')!='state': continue
        own=any(W in json.dumps(c.get('buildings',c.get('wonders',[]))) for c in d.get('cities') or [])
        cnt=len([u for u in d.get('units') or [] if (u.get('type') or u.get('kind') or '')=='UNIT_SETTLER'])
        if own and not had and prev is not None:
            print(os.path.basename(os.path.dirname(f))[-28:],'turn',d.get('turn'),'settlers before',prev,'after',cnt)
        had=had or own; prev=cnt
