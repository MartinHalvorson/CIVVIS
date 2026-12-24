# owner of each tile over time against the Traders' steps
import json,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
d=glob.glob(S+'*20261222T115503*')[0]; own={}; hist=collections.defaultdict(list); cities={}; steps=[]; last=None; seat=None; prevpos={}
def cube(x,y): q=x-(y-(y&1))//2; return q,y,-q-y
def dist(a,b,W=None):
    best=99
    for s in ((0,) if not W else (0,W,-W)):
        A=cube(a[0]+s,a[1]);B=cube(*b); best=min(best,max(abs(i-j) for i,j in zip(A,B)))
    return best
for l in open(d+'/events.jsonl',errors='replace'):
    if '"kind": "seat"' in l and seat is None: seat=json.loads(l)['local_player']
    if '"plots"' in l and ('"tiles"' in l or '"tiles_delta"' in l):
        e=json.loads(l)
        if e.get('kind') in('tiles','tiles_delta') and isinstance(e['plots'],list):
            for p in e['plots']:
                k=(p['x'],p['y'])
                if own.get(k,'?')!=p['o']: hist[k].append((e['turn'],own.get(k,'?'),p['o'])); own[k]=p['o']
    if '"favor_sources"' in l:
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for c in e['cities']: cities.setdefault((c['x'],c['y']),t)
        for u in e['units']:
            if u.get('kind')=='UNIT_TRADER':
                p=(u['x'],u['y'])
                if prevpos.get(u['id'])!=p: steps.append((t,u['id'],p)); prevpos[u['id']]=p
print('seat',seat,'cities',sorted(cities.items(),key=lambda x:x[1]))
visited={}
for t,_,p in steps: visited.setdefault(p,t)
n=collections.Counter()
for p,t in sorted(visited.items(),key=lambda x:x[1]):
    ds=sorted((dist(p,c),c) for c,ct in cities.items() if ct<=t); near=ds[0][0] if ds else 99
    before=[o for (tt,a,o) in hist[p] if tt<t]; b=before[-1] if before else '?'
    after=[(tt,o) for (tt,a,o) in hist[p] if tt>=t]
    c='own already' if b==seat else 'other owner' if b not in('?',-1) else 'unclaimed, near<=3' if near<=3 else 'unclaimed, far'
    got=next((tt for tt,o in after if o==seat),None); n[(c,'ours within 1 turn' if got is not None and got<=t+1 else 'ours later' if got else 'never ours')]+=1
    if c!='own already': print('Trader first at',p,'t',t,'dist',near,'owner before',b,'then',after[:3])
for k,v in sorted(n.items()): print(k,v)
