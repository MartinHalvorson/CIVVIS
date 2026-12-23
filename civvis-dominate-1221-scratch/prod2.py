# implied multiplier per item type with a tight interval, per civ, v policies: which items run faster than plain production
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
rows=collections.defaultdict(list)
for f in glob.glob(S+'logs/*/events.jsonl'):
    civ=None; last=None
    for line in open(f,errors='replace'):
        if civ is None and ('"kind": "seat"' in line or '"kind":"seat"' in line):
            m=json.loads(line); civ=str(m.get('civ') or m.get('civilization'))[13:]
        if not('"kind": "state"' in line or '"kind":"state"' in line): continue
        e=json.loads(line)
        if e['turn']==last: continue
        last=e['turn']; pol=tuple(sorted(str(p.get('t') if isinstance(p,dict) else p) for p in e.get('policies') or []))
        for ci in e.get('cities') or []:
            P=(ci.get('yields') or {}).get('production')
            if not P: continue
            for b in ci.get('buildable') or []:
                left=b.get('c',0)-b.get('pr',0); p=b.get('p',0)
                if left<=0 or p<4: continue
                rows[civ,b['t']].append((left/(P*p),left/(P*(p-1)),e['turn'],pol,ci.get('capital'),P))
json.dump([[k[0],k[1],v] for k,v in rows.items()],open(S+'prod2.json','w'))
print(len(rows),sum(map(len,rows.values())))
def best(v):
    # multiplier on a 5% grid that satisfies most intervals
    r=[(sum(lo<=m+1e-9 and hi>m-1e-9 for lo,hi,*_ in v),-abs(m-1),m) for m in [i/20 for i in range(4,81)]]
    n,_,m=max(r); return m,n/len(v)
for civ in ('MONGOLIA','OTTOMAN','MACEDON','NUBIA','NORWAY','GEORGIA','GERMANY','JAPAN','HUNGARY','NETHERLANDS','ENGLAND','ROME'):
    out=[]
    for (c,t),v in rows.items():
        if c!=civ: continue
        v=[r for r in v if not r[3] or r[2]<60]
        if len(v)<12: continue
        m,fit=best(v)
        if abs(m-1)>.04 and fit>.6: out.append((t,m,round(fit,2),len(v)))
    print(civ,sorted(out,key=lambda x:-x[3])[:14])
