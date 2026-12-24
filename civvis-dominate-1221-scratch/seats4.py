import json,sys,os,collections
R=sys.argv[1]; b=os.path.basename(R.rstrip('/'))
seats={'us':R+'/events.jsonl'}
for p in ('p1','p2','p3','p4','p5'):
    f=f'{R}/{b}-{p}/events.jsonl'
    if os.path.exists(f): seats[p]=f
def states(f):
    seen=set()
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        try: e=json.loads(l)
        except ValueError: continue
        if e.get('frame') or e['turn'] in seen: continue
        seen.add(e['turn']); yield e
S={k:{e['turn']:e for e in states(f)} for k,f in seats.items()}
if __name__=='__main__':
    for k,s in S.items():
        last=s[max(s)]; print('==',k,'last',max(s)); 
        if k=='us': print(sorted(last)); print(sorted(last['cities'][0]))
        for t in (1,20,30,40,50,60,70,80,90,100,110,120,130,max(s)):
            e=s.get(t) or s.get(t+1)
            if not e: continue
            c=e['cities']; d=collections.Counter(); 
            for x in c:
                for y in x.get('districts') or []: d[str(y.get('type') if isinstance(y,dict) else y).replace('DISTRICT_','')[:9]]+=1
            print(t,'cities',len(c),'pop',sum(x.get('population') or x.get('pop') or 0 for x in c),'sci',round(e.get('science_per_turn') or e.get('science') or 0),'cul',round(e.get('culture_per_turn') or e.get('culture') or 0),'gold',round(e.get('gold') or 0),'techs',len(e.get('techs') or []),dict(d.most_common(7)))
