import json,collections,sys
p='logs/%s/events.jsonl'%sys.argv[1]
T={}; W=44; C=collections.Counter(); ex={}
FEAT={'FEATURE_FOREST':1,'FEATURE_JUNGLE':-1,'FEATURE_MARSH':-1,'FEATURE_FLOODPLAINS':-1,'FEATURE_FLOODPLAINS_GRASSLAND':-1,'FEATURE_FLOODPLAINS_PLAINS':-1,'FEATURE_OASIS':1}
def nb(x,y):
    # rows count upwards in the host; odd rows sit half a tile to the right
    o=[(1,0),(-1,0),(0,1),(0,-1)]+([(1,1),(1,-1)] if y%2 else [(-1,1),(-1,-1)])
    return [((x+a)%W,y+b) for a,b in o]
def judge(turn):
    for (x,y),t in T.items():
        if t.get('ap') is None: continue
        ns=[T.get(q) for q in nb(x,y)]
        if any(n is None for n in ns): continue
        if any(n.get('d') or n.get('im') or n.get('wo') or n.get('pl') for n in ns): continue
        if t.get('d') : continue
        s=1 if t.get('ri') else 0; bad=False; mine=other=0
        for n in ns:
            tt=n['t']
            if 'MOUNTAIN' in tt or tt in('TERRAIN_COAST',): s+=1
            f=n.get('f')
            if f:
                if f not in FEAT and f not in('FEATURE_REEF','FEATURE_ICE','FEATURE_GEOTHERMAL_FISSURE'): bad=True;break
                s+=FEAT.get(f,0)
            if f=='FEATURE_JUNGLE':
                if n.get('o')==0: mine+=1
                else: other+=1
        if bad or mine+other==0: continue
        C[('tile ours' if t.get('o')==0 else 'tile not ours','our jungles %d'%mine,'other jungles %d'%other,'host minus rule %d'%(t['ap']-s))]+=1
turn=None
for l in open(p):
    if '"tiles' not in l: continue
    e=json.loads(l)
    if e.get('kind') not in('tiles','tiles_delta'): continue
    W=e.get('width',W)
    if e.get('turn')!=turn and turn is not None and turn%10==0: judge(turn)
    turn=e.get('turn')
    P=e.get('plots')
    if isinstance(P,list):
        for q in P: T[(q['x'],q['y'])]=q
judge(turn)
for k,v in sorted(C.items()): print(v,*k,sep=' | ')
