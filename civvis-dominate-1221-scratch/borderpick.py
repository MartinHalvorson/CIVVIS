# borderpick.py RUNGLOB…: does Culture take the plot our influence formula prices lowest?
import json,glob,os,sys,collections
W=74
def nb(p):
    x,y=p; o=y&1
    return [((x+1)%W,y),((x-1)%W,y),((x+o)%W,y+1),((x+o-1)%W,y+1),((x+o)%W,y-1),((x+o-1)%W,y-1)]
def cube(p): x,y=p; return x-(y-(y&1))//2,y
def dist(a,b):
    best=99
    for d in(-W,0,W):
        q1,r1=cube(a); q2,r2=cube((b[0]+d,b[1])); dq=q1-q2; dr=r1-r2; best=min(best,(abs(dq)+abs(dr)+abs(dq+dr))//2)
    return best
def picks(f):
    """yields (turn, city, centre, plots that arrived between turns, board before) a city a turn"""
    B={}; centre={}; last=0; founded={}
    pend=[]; pt=None
    for l in open(f,errors='ignore'):
        if '"kind":"tiles",' not in l and '"kind":"state"' not in l: continue
        try: e=json.loads(l,strict=False)
        except Exception: continue
        t=e.get('turn',0)
        if e['kind']=='state':
            for c in e.get('cities',[]):
                founded.setdefault(c['id'],t)
                for d in c['districts']:
                    if d['type']=='DISTRICT_CITY_CENTER': centre[c['id']]=(d['x'],d['y'])
            if pend:
                by=collections.defaultdict(list)
                for q,oc in pend: by[oc].append(q)
                for oc,qs in by.items():
                    if oc in centre and founded.get(oc,t)<t: yield t,oc,centre[oc],qs,snap
                pend=[]
            continue
        start=t>last
        if start and pt!=t: snap={q:v for q,v in B.items()}; pt=t; pend=[]
        if e.get('frame') in (None,0) and pt==t:
            for p in e['plots']:
                q=(p['x'],p['y']); old=snap.get(q)
                if old is not None and old.get('o',-1)==-1 and p.get('o',-1)!=-1 and p.get('oc') is not None: pend.append((q,p['oc']))
        for p in e['plots']: B[(p['x'],p['y'])]=p
        if e.get('frame') or 0: last=t
        last=max(last,t)
if __name__=='__main__':
    keys=collections.Counter(); n=collections.Counter(); size=collections.Counter(); T=collections.defaultdict(collections.Counter)
    for g in sys.argv[1:]:
        for f in sorted(glob.glob(os.path.expanduser(g)+'/events.jsonl')):
            for t,c,ce,qs,b in picks(f):
                size[len(qs)]+=1; n[f.split('/')[-2]]+=1
                for q in qs:
                    for k,v in b[q].items():
                        keys[k]+=1
                        if isinstance(v,(str,bool)): T[k][v]+=1
    print(n); print('arrivals a city a turn',size); print(keys)
    for k,v in T.items(): print(k,v.most_common(12))
