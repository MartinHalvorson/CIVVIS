import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
b={r[0]:r for r in json.load(open(S+'rank-before.json'))}; a={r[0]:r for r in json.load(open(S+'rank-after.json'))}
tb=collections.Counter(); ta=collections.Counter(); worse=[]
for l in b:
    if l not in a or b[l][1]!=a[l][1] or isinstance(a[l][2],str) or isinstance(b[l][2],str): print('skip',l,a.get(l,[0,0,0])[1:]); continue
    for (t,n,x),(t2,_,y) in zip(b[l][2],a[l][2]):
        assert t==t2
        for k in sorted(set(x)|set(y)):
            p=x.get(k,(0,0))[1]; q=y.get(k,(0,0))[1]; tb[k]+=abs(p); ta[k]+=abs(q)
            if abs(q)>abs(p)+1: worse.append((l[7:],t,k,p,q))
            if abs(p)>abs(q)+4: print(l[7:],'t',t,k,'host',(x.get(k) or y.get(k))[0],'gap',p,'->',q)
print('total |gap|',{k:(tb[k],ta[k]) for k in tb}); print('worse',worse)
