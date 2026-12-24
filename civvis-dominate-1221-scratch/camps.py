import json,glob,statistics as st
def cube(x,y): q=x-(y-(y&1))//2; return q,y,-q-y
def dist(a,b): A=cube(*a);B=cube(*b); return max(abs(i-j) for i,j in zip(A,B))
allc=[]; near={}; pay=[]
for d in sorted(glob.glob('logs/*')):
    who=None; last=None; n=0; turns=[]; cities=[]; camps={}; first={}; prevg=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if who is None and '"kind": "seat"' in l: who=json.loads(l).get('leader','')[7:]
        if '"kind": "tiles' in l:
            e=json.loads(l); p=e.get('plots')
            if isinstance(p,list):
                for t in p:
                    k=(t['x'],t['y'])
                    if t.get('im')=='IMPROVEMENT_BARBARIAN_CAMP':
                        camps[k]=1
                        r=min((dist(k,c) for c in cities),default=99)
                        first.setdefault(k,[last,r]); first[k][1]=min(first[k][1],r)
                    elif k in camps: del camps[k]
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e.get('frame') or e['turn']==last: continue
            last=e['turn']; cities=[(c['x'],c['y']) for c in e['cities']]
            for k in camps: 
                r=min((dist(k,c) for c in cities),default=99); first[k][1]=min(first[k][1],r)
            m=sum(v[0] for k,v in (e.get('historic_moments') or {}).items() if 'BARBARIAN_CAMP_DESTROYED' in k)
            if m>n:
                turns+= [last]*(m-n)
                n=m
    f=[v for k,v in first.items() if v[0] is not None]
    allc.append(n); print(d[-16:],(who or '?')[:22].ljust(22),'cleared',n,turns[:9],'| seen',len(f),'within 6:',sum(v[1]<=6 for v in f),'within 10:',sum(v[1]<=10 for v in f),'by t60 within 10:',sum(v[1]<=10 and v[0]<=60 for v in f),'last turn',last)
print('mean cleared',st.mean(allc),'median',st.median(allc))
