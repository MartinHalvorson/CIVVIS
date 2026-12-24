import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
def fam(v): return v.split(';')[0]
A=collections.Counter(); P=collections.defaultdict(collections.Counter); I=collections.defaultdict(collections.Counter); ex=[]
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; H={}; O=collections.defaultdict(dict); p=d+'/decisions.jsonl'
    if not os.path.exists(p): continue
    for l in open(p,errors='replace'):
        if '"produce' not in l: continue
        e=json.loads(l); t=int(e['decision']['turn'])
        for o in e['orders']:
            if o['kind']=='produce_next': H[(t,o['subject'])]=fam(o['verb'])
            elif o['kind']=='produce': O[t][o['subject']]=fam(o['verb'])
    B={}; last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']; B[t]={c['id']:(c.get('producing') or '',c.get('turns_left')) for c in e['cities']}
    for (t,c),h in H.items():
        if t+1 not in B or c not in B.get(t,{}) or c not in B[t+1]: continue
        now=B[t][c][0]; nxt=B[t+1][c][0]; o=O.get(t+1,{}).get(c)
        kind=h.split('_')[0]
        if nxt==now and now!=h: r='current item not finished'
        elif nxt==h: r='hint was running at the turn start'+(' but replaced by order' if o and o!=h else '')
        elif not nxt: r='queue empty: ordered '+('the hint' if o==h else 'something else' if o else 'nothing')
        else: r='something else running'
        A[r]+=1; P[kind][r]+=1
        if h=='DISTRICT_GOVERNMENT':
            I['plaza'][r]+=1
            if len(ex)<25: ex.append((g[4:19],t,now,'->',nxt,'order',o,r))
for k,n in A.most_common(): print(n,k)
for k in P: print(k,dict(P[k]))
print(dict(I['plaza'])); [print(x) for x in ex]
