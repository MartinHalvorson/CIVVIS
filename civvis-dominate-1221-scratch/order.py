import sys,os,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
c=collections.Counter(); ex=[]
for d in sorted(os.listdir(S+'logs')):
    try: st=y.load_states(S+'logs/'+d)
    except Exception: continue
    seen={}
    for t in sorted(st):
        ids=[x['id'] for x in st[t]['cities']]
        for i in ids: seen.setdefault(i,len(seen))
        o=[seen[i] for i in ids]; ok=o==sorted(o); c['same order' if ok else 'different order']+=1
        w=[x for x in st[t]['cities'] if x.get('great_works')]
        if not ok and len(w)>1: c['different order with works in 2+ cities']+=1; ex.append((d,t))
print(c,ex[:5])
