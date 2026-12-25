# where a live city's Gold comes from ("+x from Y" lines), per city, by turn. goldsrc.py YIELD RUN,RUN
import json,glob,os,re,sys,collections
Y=sys.argv[1]; T=(40,60,80,100); A=collections.defaultdict(collections.Counter); N=collections.Counter(); tot=collections.Counter(); mult=collections.defaultdict(list); ex=[]
for run in sys.argv[2].split(','):
    for f in sorted(glob.glob(run+'/*-p[1-5]/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        done=set()
        for l in open(f,errors='ignore'):
            if '"kind":"state"' not in l or not any('"turn":%d,'%t in l or '"turn":%d}'%t in l for t in T if t not in done): continue
            e=json.loads(l,strict=False); t=e['turn']
            if e.get('frame') or t not in T or t in done: continue
            done.add(t)
            for c in e['cities']:
                N[t]+=1; tot[t]+=c['yields'].get(Y,0); s=c.get('yield_sources',{}).get(Y,'')
                if len(ex)<3 and t==80: ex.append(s)
                for line in s.split('\n'):
                    sub=line.startswith(' '); m=re.match(r'\s*([+-]?[\d.]+)(%?) (?:from )?(.*)',line)
                    if m and not sub: A[m[3].strip()+m[2]][t]+=float(m[1])
                    elif m: A['      '+m[3].strip()+m[2]][t]+=float(m[1])
print('cities',dict(N),'per city',{t:round(tot[t]/N[t],1) for t in T if N[t]})
for k,v in sorted(A.items(),key=lambda z:-sum(z[1].values())):
    if not k.startswith(' '): print('%-46s'%k[:46],*['%7.2f'%(v[t]/max(1,N[t])) for t in T])
print('-- detail'); 
for k,v in sorted(A.items(),key=lambda z:-sum(z[1].values()))[:60]:
    if k.startswith(' '): print('%-46s'%k[:46],*['%7.2f'%(v[t]/max(1,N[t])) for t in T])
for x in ex: print(repr(x))
