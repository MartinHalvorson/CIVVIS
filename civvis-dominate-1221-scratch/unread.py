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

import subprocess
src=subprocess.run("cd ~/CIVVIS && git grep -hoE '[a-z][a-z_0-9]+' origin/main -- src/mirror src/mirror.rs src/bin src/game.rs src/trade_decider* | sort -u",shell=True,capture_output=True,text=True).stdout.split(); src=set(src)
leaf={}
for p,n in N.items():
    k=re.sub(r'\[\]=?$','',p).split('.')[-1].replace('[]','')
    if k and k!='<T>' and k!='#' and k not in src: leaf.setdefault(k,[]).append((p,n))
for k,v in sorted(leaf.items()): print(k,v[:3],'values',list(vals.get(v[0][0],{}).items())[:4])
