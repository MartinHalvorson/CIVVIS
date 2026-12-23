import sys,json,collections
sys.path.insert(0,'tools'); import civ6_events as e
logs=e.recent_games(e.RUN_ROOT,40)
c=collections.Counter(); hm=collections.Counter(); ex=[]; tm=collections.Counter()
for p in logs:
    rows=[json.loads(l) for l in open(p) if l.strip().startswith('{')]
    comb=collections.defaultdict(list); strikes=collections.defaultdict(list); mv=collections.defaultdict(list); ver=set()
    for i,r in enumerate(rows):
        k=r.get('kind')
        if k=='combat': comb[r['turn']].append(r)
        elif k=='strike': strikes[(r['turn'],r.get('unit') or r.get('subject') or r.get('id'))].append((i,r))
        elif k=='host_move': mv[(r['turn'],r.get('unit'))].append(r)
        elif k=='order_verified' and r.get('verb')=='ATTACK': ver.add((r['turn'],r['subject']))
    def bump(t,s):
        m=mv[(t,s)]; return any(a.get('from_x')==b.get('x') and a.get('from_y')==b.get('y') and a.get('x')==b.get('from_x') and a.get('y')==b.get('from_y') for a,b in zip(m,m[1:]))
    for t,s in ver: hm['verified melee, stepped in and back' if bump(t,s) else 'verified melee, no']+=1
    for r in rows:
        if r.get('kind')!='order_failed' or r.get('reason')!='attacker_unproven': continue
        t,s=r['turn'],r['subject']
        if any((x.get('attacker') or {}).get('id')==s for x in comb[t]): continue
        st=strikes.get((t,s))
        if not st: c[r['verb'],'no strike row']+=1; continue
        i,sr=st[-1]; tgt=(sr.get('x'),sr.get('y'))
        others=[x for x in comb[t] if ((x.get('defender') or {}).get('x'),(x.get('defender') or {}).get('y'))==tgt and x.get('ours')]
        killed=any(x.get('defender_killed') for x in others)
        c[r['verb'],'others hit it' if others else 'nobody recorded hitting it','and killed it' if killed else '', 'bump' if bump(t,s) else 'no bump']+=1
        if not others and len(ex)<3: ex.append((p.parent.name,t,s,tgt,json.dumps({k:v for k,v in sr.items() if 'path' not in k})[:800]))
for k,v in c.most_common(): print(v,k)
print(hm); [print(x) for x in ex]
