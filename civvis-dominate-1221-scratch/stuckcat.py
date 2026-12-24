# fields constant inside one category (unit kind, district type, ...) although they vary overall
import json,glob,os,collections,re
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
D=collections.defaultdict(collections.Counter); A=collections.defaultdict(collections.Counter); G=collections.defaultdict(set)
def cat(v):
    for k in('kind','type','t','op','individual','class','leader','building'):
        if isinstance(v.get(k),str): return v[k]
def walk(p,v,g,c):
    if isinstance(v,dict):
        me=cat(v) or c
        for k,x in v.items():
            if re.match(r'^[A-Z][A-Z_0-9]+$',k): walk(p+'.<T>',x,g,k); continue
            if re.match(r'^-?\d+$',k): walk(p+'.#',x,g,me); continue
            q=p+'.'+k
            if isinstance(x,(dict,list)): walk(q,x,g,me); 
            if isinstance(x,(dict,list)) or x is None: 
                val='EMPTY' if x is not None and len(x)==0 else 'FULL' if x is not None else None
            elif isinstance(x,bool): val=x
            elif isinstance(x,(int,float)): val=0 if x==0 else 'nonzero'
            else: continue
            A[q][val]+=1
            if me: D[(q,me)][val]+=1; G[(q,me)].add(g)
    elif isinstance(v,list):
        for x in v[:80]:
            if isinstance(x,(dict,list)): walk(p+'[]',x,g,c)
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; g=os.path.basename(d)
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last or e['turn']%4: continue
        last=e['turn']; walk('',e,g,None)
out=collections.defaultdict(list)
for (q,c),v in D.items():
    a=A[q]; n=sum(v.values()); N=sum(a.values())
    if len(v)==1 and n>=120 and len(G[(q,c)])>=5:
        val=next(iter(v)); 
        if a[val]/N<=.85: out[(q,val)].append((n,c))
for (q,val),L in sorted(out.items(),key=lambda x:-len(x[1])): print(q,'always',val,'(overall %.0f%%)'%(100*A[q][val]/sum(A[q].values())),len(L),'categories:',', '.join('%s %d'%(c[:34],n) for n,c in sorted(L,reverse=True)[:9]))
