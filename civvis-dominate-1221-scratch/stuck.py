# every field of the state export: which never vary over all logged games? Sample every 5th turn.
import json,glob,os,collections,re
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
N=collections.Counter(); vals=collections.defaultdict(collections.Counter); empt=collections.Counter(); games=collections.defaultdict(set)
num=re.compile(r'^-?\d+$')
def key(k): return '#' if num.match(k) else k
UP=re.compile(r'^(BUILDING|DISTRICT|UNIT|TECH|CIVIC|PROJECT|IMPROVEMENT|POLICY|PROMOTION|GOVERNMENT|RESOURCE|GREAT_PERSON|BELIEF|RELIGION|LEADER|CIVILIZATION|GOVERNOR|TERRAIN|FEATURE|YIELD|GREATWORK|LOC|WC|COMMEMORATION|MOMENT|ERA|UNITOPERATION|UNITCOMMAND|HISTORIC)_')
def walk(p,v,g):
    if isinstance(v,dict):
        if not v: N[p]+=1; empt[p]+=1; return
        for k,x in v.items(): walk(p+'.'+('<T>' if UP.match(k) else key(k)),x,g)
    elif isinstance(v,list):
        N[p+'[]']+=1
        if not v: empt[p+'[]']+=1
        for x in v[:60]: walk(p+'[]',x,g) if isinstance(x,(dict,list)) else rec(p+'[]=',x,g)
    else: rec(p,v,g)
def rec(p,v,g):
    N[p]+=1; games[p].add(g); c=vals[p]
    if len(c)<40 or v in c: c[v if isinstance(v,(int,float,bool,str)) else str(v)]+=1
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; g=os.path.basename(d)
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        m=re.search(r'"turn":(\d+)',l)
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last or e['turn']%5: continue
        last=e['turn']; walk('',e,g)
print(len(N),'fields')
one=[(p,n) for p,n in N.items() if len(vals.get(p,{}))==1 and n>=200]
print('ALWAYS ONE VALUE'); 
for p,n in sorted(one,key=lambda x:-x[1]): print(n,len(games[p]),p,'=',str(list(vals[p])[0])[:60])
print('ALWAYS EMPTY'); 
for p,n in empt.most_common():
    if n==N[p] and n>=50: print(n,p)
print('ALMOST ONE VALUE (>=99.5%) booleans')
for p,c in vals.items():
    if N[p]>=300 and 1<len(c)<=3 and c.most_common(1)[0][1]/N[p]>=.995: print(N[p],p,dict(c))
