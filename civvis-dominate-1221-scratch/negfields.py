# which numeric fields does the host really send below zero (other than exactly -1)?
import json,glob,collections
D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
c=collections.Counter(); m1=collections.Counter(); ex={}; g=collections.defaultdict(set)
def walk(o,p):
    if isinstance(o,dict):
        for k,v in o.items(): walk(v,p+'.'+(k if not (k.isdigit() or '_' in k and k.isupper()) else '*'))
    elif isinstance(o,list):
        for v in o: walk(v,p+'[]')
    elif isinstance(o,(int,float)) and not isinstance(o,bool) and o<0:
        if o==-1: m1[p]+=1
        else: c[p]+=1; ex.setdefault(p,o); g[p].add(f)
for f in sorted(glob.glob(D+'*/events.jsonl')):
    for i,l in enumerate(x for x in open(f,errors='replace') if '"favor_sources"' in x):
        if i%6==0: walk(json.loads(l),'')
for p,n in c.most_common(60): print(n,'games',len(g[p]),p,'e.g.',ex[p],'| exactly -1:',m1[p])
