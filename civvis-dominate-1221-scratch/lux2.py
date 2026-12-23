import json,collections
C=collections.Counter; D=json.load(open('lux.json'))
src=[k for k in D[2000]['cities'][0] if k.startswith('amenities_') and k not in('amenities_needed','amenities_luxuries')]
def alloc(base,reaches,tie):
    got=[0]*len(base)
    for r in reaches:
        o=sorted(range(len(base)),key=lambda i:(base[i]+got[i],tie(i)))
        for i in o[:r]: got[i]+=1
    return got
def run(name,basef,tie=lambda cs:lambda i:i,sel=lambda d:True):
    ok=n=sumok=0; miss=C(); cityok=cityn=0
    for d in D:
        cs=d['cities']; lux=d['lux'] or {}
        L=len([k for k,v in lux.items() if v>0]); r=6 if 'AZTEC' in str(d['civ']) else 4
        reaches=sorted([6 if k in('RESOURCE_CINNAMON','RESOURCE_CLOVES') else r for k,v in lux.items() if v>0],reverse=True)
        host=[c['amenities_luxuries'] for c in cs]
        if len(cs)<=r or not L or not sel(d): continue
        if sum(host)!=sum(min(x,len(cs)) for x in reaches): miss['supply differs']+=1; continue
        n+=1; got=alloc([basef(c) for c in cs],reaches,tie(cs)); ok+=got==host; cityok+=sum(a==b for a,b in zip(got,host)); cityn+=len(cs)
    print(f"{name:46} turns {ok}/{n} {100*ok/max(n,1):.1f}%  cities {100*cityok/max(cityn,1):.1f}%",dict(miss))
tot=lambda c:c['amenities']-c['amenities_luxuries']-c['amenities_needed']
run('all else minus needed',tot)
for s in src: run('  without '+s[10:],lambda c,s=s:tot(c)-(c.get(s) or 0)*(-1 if s in('amenities_war_weariness','amenities_bankruptcy') else 1))
run('needed only',lambda c:-c['amenities_needed'])
run('ties: later city first',tot,lambda cs:lambda i:-i)
run('ties: bigger city first',tot,lambda cs:lambda i:(-cs[i]['pop'],i))
run('ties: smaller city first',tot,lambda cs:lambda i:(cs[i]['pop'],i))
run('ties: capital first',tot,lambda cs:lambda i:(not cs[i]['cap'],i))
