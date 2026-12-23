# goody3.py: jumps in Gold and Faith beyond income over a turn (first frame of t to first frame of t+1), by which moment rose
import json,glob,collections
out=collections.defaultdict(collections.Counter)
def tot(m,k): return json.dumps({a:v for a,v in m.items() if k in a},sort_keys=True)
for f in sorted(glob.glob('*/events.jsonl')):
    first={}; frames=collections.defaultdict(list)
    for l in open(f,errors='replace'):
        if '"kind": "state"' not in l and '"kind":"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state' or e['turn']>90: continue
        frames[e['turn']].append((e['gold'],e['faith'],e.get('moments') or {}))
    for t in sorted(frames):
        if t+1 not in frames: continue
        a=frames[t]; end=frames[t+1][0][2]; m=a[0][2]
        hut=tot(end,'GOODY')!=tot(m,'GOODY'); camp=tot(end,'CAMP_DESTROYED')!=tot(m,'CAMP_DESTROYED')
        # positive in-turn jumps
        gs=[round(y[0]-x[0],1) for x,y in zip(a,a[1:]) if y[0]-x[0]>0.5]; fs=[round(y[1]-x[1],1) for x,y in zip(a,a[1:]) if y[1]-x[1]>0.5]
        tag='village+camp' if hut and camp else 'village' if hut else 'camp' if camp else 'neither'
        for g in gs: out[tag][('G',g)]+=1
        for g in fs: out[tag][('F',g)]+=1
        out[tag]['turns']+=1
for k,c in out.items(): print(repr(k),c.most_common(16))
