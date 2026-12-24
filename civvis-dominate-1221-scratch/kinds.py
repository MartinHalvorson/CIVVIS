# Last turn, event kinds and refusals of each given run log
import json,sys,os
from collections import Counter
for f in sys.argv[1:]:
    k=Counter(); r=Counter(); t=0; last=None; score=None
    for line in open(f,errors='ignore'):
        try: d=json.loads(line)
        except Exception: continue
        q=d.get('kind'); k[q]+=1
        if isinstance(d.get('turn'),int): t=max(t,d['turn'])
        if q and ('refus' in q or 'reject' in q or 'fail' in q or 'error' in q): r[(q,str(d.get('verb') or d.get('reason') or d.get('op') or '')[:50])]+=1
        if q in('outcome','game_over','result'): last={a:d[a] for a in d if a in('won','kind','winner','victory','turn','score','reason')}
    print(os.path.relpath(f,os.path.expanduser('~/civvis-civ6-runs')),'turn',t,'outcome',last); print('  ',k.most_common(14)); print('  ',r.most_common(14))
