import sys,json,collections
sys.path.insert(0,'tools'); import civ6_events as e
logs=e.recent_games(e.RUN_ROOT,40)
sig=collections.Counter(); ex={}
for p in logs:
    rows=[json.loads(l) for l in open(p) if l.strip().startswith('{')]
    bad={(r['turn'],r['subject'],r['verb']) for r in rows if r.get('kind')=='order_failed' and r.get('reason')=='attacker_unproven'}
    if not bad: continue
    by=collections.defaultdict(list)
    subs={s for _,s,_ in bad}
    for r in rows:
        ids={v for k,v in r.items() if isinstance(v,int) and not isinstance(v,bool) and v in subs and k not in('t',)}
        for s in ids: by[(r.get('turn'),s)].append(r)
    for t,s,v in bad:
        ks=tuple(sorted({(r.get('kind')+(':'+str(r.get('reason') or r.get('phase') or r.get('verdict') or '') )) for r in by[(t,s)] if r.get('kind')!='order_failed'}))
        sig[(v,ks)]+=1; ex.setdefault((v,ks),(p.parent.name,t,s))
for (k,n) in sig.most_common(16): print(n,k[0],' | '.join(k[1])[:330],ex[k])
k=sig.most_common(1)[0][0]; name,t,s=ex[k]
for r in map(json.loads,open(e.RUN_ROOT/name/'events.jsonl')):
    if r.get('turn')==t and s in [v for v in r.values() if isinstance(v,int)]: print(json.dumps({a:b for a,b in r.items() if a not in('run','utc','ctx')})[:420])
