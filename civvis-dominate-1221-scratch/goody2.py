# goody2.py: Gold and Faith jumps between two frames of one turn, split by which moment count rose between them
import json,glob,collections
out=collections.defaultdict(collections.Counter)
def cnt(m,k): return sum((v[0] if isinstance(v,list) else v) for a,v in m.items() if k in a)
def tot(m,k): return sum((v[1] if isinstance(v,list) else v) for a,v in m.items() if k in a)
for f in sorted(glob.glob('*/events.jsonl')):
    prev=None
    for l in open(f,errors='replace'):
        if '"kind": "state"' not in l and '"kind":"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state': continue
        m=e.get('moments') or {}
        if prev and prev['turn']==e['turn'] and e['turn']<120:
            pm=prev.get('moments') or {}
            g=round(e['gold']-prev['gold'],1); fa=round(e['faith']-prev['faith'],1)
            hut=[cnt(m,'GOODY')-cnt(pm,'GOODY'),tot(m,'GOODY')-tot(pm,'GOODY')]; camp=[cnt(m,'BARBARIAN_CAMP_DESTROYED')-cnt(pm,'BARBARIAN_CAMP_DESTROYED'),tot(m,'BARBARIAN_CAMP_DESTROYED')-tot(pm,'BARBARIAN_CAMP_DESTROYED')]
            tag=('village ' if any(hut) else '')+('camp' if any(camp) else '')
            if g>0 or fa>0 or tag: out[tag or 'neither'][(('G',g) if g>0 else ())+(('F',fa) if fa>0 else ())]+=1
        prev=e
for k,c in out.items(): print(repr(k),c.most_common(18))
