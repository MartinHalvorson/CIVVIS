# incoming.py: every host city reading with an "Incoming Trade Routes" line, and how far our model misses that yield
import json,collections,sys,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
L=json.load(open(S+'left.json')); by=collections.defaultdict(list)
for w,t,n,d in L: by[w].append((t,n,d))
tab=collections.defaultdict(collections.Counter)
for w,rows in by.items():
    st=y.load_states(S+'logs/'+rank[w][1])
    for t,n,d in rows:
        c=[c for c in st[t]['cities'] if c.get('name')==n][0]; s=c.get('yield_sources') or {}
        for k in ('food','production','gold','science','culture','faith'):
            for q in s:
                if k.upper() in q.upper():
                    m=re.search(r'\+([\d.]+) from Incoming Trade Routes',str(s[q]))
                    if m: tab[(w,k)][(float(m[1]),round(d.get(k,0),1))]+=1
for k,v in sorted(tab.items()): print(k,sum(v.values()),v.most_common(9))
