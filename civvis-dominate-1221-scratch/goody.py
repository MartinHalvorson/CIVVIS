# goody.py: unexplained one-turn jumps in Faith and Gold on turns where one of our units reached a tribal village
import json,glob,collections
fj=collections.Counter(); gj=collections.Counter(); base=collections.Counter(); basef=collections.Counter(); n=0
for f in sorted(glob.glob('*/events.jsonl')):
    st={}; huts=set(); hut_turn=set(); 
    for l in open(f,errors='replace'):
        if '"kind": "tiles' in l or '"kind":"tiles' in l:
            continue
        if '"state"' not in l[:9000] and 'kind": "state"' not in l and '"kind":"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state': continue
        st.setdefault(e['turn'],[]).append((e['gold'],e['faith'],e['gold_per_turn'],e['faith_per_turn'],json.dumps(e.get('moments') or e.get('historic_moments') or '')))
    ts=sorted(st)
    for t in ts:
        if t>70: break
        # within one turn: later frames of the same turn, no income in between
        a=st[t]
        for x,y in zip(a,a[1:]):
            d=round(y[1]-x[1],1); 
            if d>0: fj[d]+=1
            d=round(y[0]-x[0],1)
            if d>0: gj[d]+=1
        if t+1 in st:
            x,y=a[-1],st[t+1][0]
            d=round(y[1]-x[1]-x[3]); 
            if d>=5: basef[d]+=1
print('faith within a turn',fj.most_common(25)); print('gold within a turn',gj.most_common(40)); print('faith across a turn beyond income',basef.most_common(25))
