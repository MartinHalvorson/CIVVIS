import json,collections,statistics as st
import os; S=os.path.dirname(os.path.abspath(__file__))  # inputs: README.md beside this file
r=json.load(open(S+'/huts.json'))
r=[x for x in r if x['H']==46 and x['cap']]
# distance from nearest pole row in bands
def b(y): 
    d=min(y,45-y); return min(d//4,5)
lab=['0-3','4-7','8-11','12-15','16-19','20-22']
land=collections.Counter(); hut=collections.Counter(); cs=collections.Counter(); land40=collections.Counter(); hut40=collections.Counter(); capb=collections.Counter()
early=collections.Counter()
hs=collections.Counter()
for x in r:
    capb[b(x['cap'][1])]+=1
    for q,rr,t,dry,ter in x['seen']:
        if dry and t<=150:
            land[b(rr)]+=1
        if dry and t<=40: land40[b(rr)]+=1
    for q,rr,t,g in x['huts']:
        hut[b(rr)]+=1
        if t<=40: hut40[b(rr)]+=1
        if t>60: hs[b(rr)]+=1
    for q,rr,t in x['cs']:
        cs[b(rr)]+=1
        if t<=40: early[b(rr)]+=1
print('games',len(r))
print('rows from pole | capitals | land seen t150 | CS | CS/1000 land | CS seen by t40 | land seen t40 | huts seen by 40 /1000 land | huts first seen after t60')
for i in range(6):
    print(lab[i],capb[i],land[i]//len(r),cs[i],round(1000*cs[i]/max(1,land[i]),2),early[i],land40[i]//len(r),round(1000*hut40[i]/max(1,land40[i]),2),hs[i])
# moments: huts claimed
def cnt(x,t):
    v=0
    for k,m in x['moments'].items():
        if int(k)<=t: v=max(v,m[0] if isinstance(m,list) else m)
    return v
for t in (20,30,40,60,100): print('huts claimed by',t,round(st.mean(cnt(x,t) for x in r),2), 'dist',sorted(collections.Counter(cnt(x,t) for x in r).items()))
# city states
met=lambda x,t: sum(1 for f in x['firsts'].values() if f[0]<=t)
fm=lambda x,t: sum(1 for f in x['firsts'].values() if f[0]<=t and f[1].get('envoys',0)>=1)
for t in (20,40,60,100): print('CS met by',t,round(st.mean(met(x,t) for x in r),2),'with an envoy on first sight',round(st.mean(fm(x,t) for x in r),2))
print('CS seen city by t60/150', st.mean(sum(1 for c in x['cs'] if c[2]<=60) for x in r), st.mean(len(x['cs']) for x in r))
print('huts ever seen/game',st.mean(len(x['huts']) for x in r), 'seen by t40', st.mean(sum(1 for h in x['huts'] if h[2]<=40) for x in r))
sc=collections.Counter()
for x in r:
    for d,y,c in x['scouts']: sc[(d,b(y))]+=c
for d in range(7):
    tot=sum(sc[(d,i)] for i in range(6)) or 1
    print('scout turns t',d*10,'per game',round(tot/len(r),1),[round(100*sc[(d,i)]/tot) for i in range(6)])
