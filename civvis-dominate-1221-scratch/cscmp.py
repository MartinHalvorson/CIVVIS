import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
A,B=(json.load(open(S+f)) for f in('pa_h.json','pa_cs.json'))
def rows(N): return [(r,e) for r,v in N.items() for e in v if 'compared' not in e]
for n,N in(('old',A),('new',B)):
    a=rows(N); c=[e for _,e in a if e.get('defender')=='city']; o=[e for _,e in a if e.get('defender')!='city']
    f=lambda x,i:sum(abs(e['model'][i]-e['host'][i])<.51 for e in x)
    d=lambda x,i:sum(abs(e['damage'][i]) for e in x)/max(1,len(x)) if x and 'damage' in x[0] else None
    print(n,'city',len(c),'def exact',f(c,1),'att exact',f(c,0),'| other',len(o),'att exact',f(o,0),'def exact',f(o,1))
print(json.dumps(rows(B)[0][1])[:900])
c=[(r,e) for r,e in rows(B) if e.get('defender')=='city']
bad=C(); ex={}
for r,e in c:
    for i in(0,1):
        d=round(e['model'][i]-e['host'][i])
        if d: k=(('att','def')[i],d,tuple(e['civs']),str(sorted((k,tuple(v)) for k,v in (e['attacker_text' if i==0 else 'defender_text'] or {}).items()))[:230]); bad[k]+=1
[print(n,k) for k,n in bad.most_common(16)]
